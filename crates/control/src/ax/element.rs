//! Safe wrapper around `AXUIElement`. Every call may block until the messaging timeout.

use super::{
    Fault,
    moment::{Moment, Shows},
    tree::{Facts, Value},
    walk::Source,
};
use crate::{hand::Authority, sys};
use contract::{Point, Rect};
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFAttributedString, CFBoolean, CFDate, CFHash, CFNumber, CFRange, CFRetained,
    CFString, CFTimeZone, CFType, CFURL, CGPoint, CGRect, CGSize, Type,
};
use std::{ffi::c_void, ptr::NonNull, sync::OnceLock};

/// Longest string read from another app, in UTF-16 units, unless the whole of it is needed.
const MAX_STRING: isize = 20_000;
/// Text areas longer than this are read around what is visible instead of whole.
const LONG_TEXT: f64 = 4_000.0;

/// Seconds one request may wait. Setting 0 would restore the system default of several seconds.
const READ_TIMEOUT: f32 = 0.4;
const ACTION_TIMEOUT: f32 = 2.0;

/// Not `Send`. It stays on the worker thread that owns its app.
#[derive(Clone, Debug)]
pub(crate) struct Element(CFRetained<AXUIElement>);

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        let (a, b): (&CFType, &CFType) = (&self.0, &other.0);
        a == b
    }
}

fn check(code: AXError) -> Result<(), Fault> {
    Err(match code {
        AXError::Success => return Ok(()),
        AXError::APIDisabled => Fault::Denied,
        AXError::InvalidUIElement => Fault::Gone,
        AXError::CannotComplete => Fault::NoAnswer,
        AXError::AttributeUnsupported
        | AXError::ActionUnsupported
        | AXError::ParameterizedAttributeUnsupported
        | AXError::NoValue
        | AXError::NotImplemented => Fault::Unsupported,
        AXError(code) => Fault::Other(code),
    })
}

/// Take ownership of an object returned by a function that follows the "Copy" rule.
///
/// # Safety
/// `value` must be null or a +1 reference to an object of type `T`.
unsafe fn owned<T: Type>(code: AXError, value: *const T) -> Result<CFRetained<T>, Fault> {
    check(code)?;
    // SAFETY: the caller promises a +1 reference of the right type.
    NonNull::new(value.cast_mut())
        .map(|p| unsafe { CFRetained::from_raw(p) })
        .ok_or(Fault::Unsupported)
}

/// Unpaired surrogates become replacement characters. A strict conversion would lose the whole
/// window for one bad string.
fn lenient(s: &CFString, most: isize) -> String {
    let length = s.length().clamp(0, most);
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: `buffer` holds `length` units and the range lies inside the string.
    unsafe { s.characters(CFRange::new(0, length), buffer.as_mut_ptr()) };
    String::from_utf16_lossy(&buffer)
}

fn string(v: &CFType) -> Option<String> {
    string_up_to(v, MAX_STRING)
}

fn string_up_to(v: &CFType, most: isize) -> Option<String> {
    if let Some(s) = v.downcast_ref::<CFString>() {
        Some(lenient(s, most))
    } else if let Some(s) = v.downcast_ref::<CFAttributedString>() {
        s.string().map(|s| lenient(&s, most))
    } else {
        v.downcast_ref::<CFURL>()
            .map(|u| lenient(&u.string(), most))
    }
}

fn boolean(v: &CFType) -> Option<bool> {
    v.downcast_ref::<CFBoolean>()
        .map(CFBoolean::as_bool)
        .or_else(|| Some(v.downcast_ref::<CFNumber>()?.as_f64()? != 0.0))
}

/// How far this Mac is ahead of Greenwich at a moment, in seconds.
fn offset_at(seconds: f64) -> f64 {
    CFTimeZone::system().map_or(0.0, |zone| zone.seconds_from_gmt(seconds))
}

fn moment(v: &CFType) -> Option<Moment> {
    let seconds = v.downcast_ref::<CFDate>()?.absolute_time();
    Some(Moment::from_seconds(seconds, offset_at(seconds)))
}

/// Unpack a geometry value. `None` also covers the error values that batched reads return in
/// place of attributes an element does not have.
fn unpack<T: Default>(v: &CFType, kind: AXValueType) -> Option<T> {
    let v = v.downcast_ref::<AXValue>()?;
    let mut out = T::default();
    // SAFETY: private callers pair each `kind` with the C struct the header names for it, and
    // `AXValueGetValue` writes nothing unless the stored type matches.
    unsafe { v.r#type() == kind && v.value(kind, NonNull::from(&mut out).cast::<c_void>()) }
        .then_some(out)
}

fn elements(v: &CFType, max: usize) -> Vec<Element> {
    let Some(array) = v.downcast_ref::<CFArray>() else {
        return vec![];
    };
    // SAFETY: accessibility arrays hold CoreFoundation objects, and each is type-checked below.
    let array = unsafe { &*(array as *const CFArray).cast::<CFArray<CFType>>() };
    array
        .iter()
        .take(max)
        .filter_map(|v| v.downcast::<AXUIElement>().ok())
        .map(Element)
        .collect()
}

impl Element {
    pub fn app(pid: i32) -> Self {
        // SAFETY: makes a local token. No message is sent.
        Self(unsafe { AXUIElement::new_application(pid) })
    }

    /// Whatever is on top at a place on the screen, in any app.
    pub fn at(p: Point) -> Result<Self, Fault> {
        // SAFETY: makes a local token. No message is sent.
        Self(unsafe { AXUIElement::new_system_wide() }).hit_test(p)
    }

    /// For an element that macOS hands to a callback.
    pub fn of(element: &AXUIElement) -> Self {
        Self(element.retain())
    }

    pub fn as_ax(&self) -> &AXUIElement {
        &self.0
    }

    /// Sets the default for every request this process makes.
    pub fn set_global_timeout() {
        // SAFETY: local tokens and a local setting. No message is sent to any app.
        unsafe { AXUIElement::new_system_wide().set_messaging_timeout(READ_TIMEOUT) };
    }

    /// Equal elements have equal hashes.
    pub fn key(&self) -> usize {
        CFHash(Some(&self.0))
    }

    /// Process that draws this element. It differs from the app for web content and extensions.
    pub fn pid(&self) -> Option<i32> {
        let mut pid = 0;
        // SAFETY: `pid` is a valid out pointer.
        check(unsafe { self.0.pid(NonNull::from(&mut pid)) })
            .ok()
            .map(|()| pid)
    }

    fn copy(&self, attribute: &str) -> Result<CFRetained<CFType>, Fault> {
        let mut value: *const CFType = std::ptr::null();
        // SAFETY: `value` is a valid out pointer that receives a +1 reference on success.
        unsafe {
            let code = self
                .0
                .copy_attribute_value(&CFString::from_str(attribute), NonNull::from(&mut value));
            owned(code, value)
        }
    }

    pub fn text(&self, attribute: &str) -> Option<String> {
        string(&*self.copy(attribute).ok()?)
    }

    /// Not cut, however long it is, for places in a text and for comparing it with what it was.
    pub fn whole_text(&self, attribute: &str) -> Option<String> {
        string_up_to(&*self.copy(attribute).ok()?, isize::MAX)
    }

    pub fn flag(&self, attribute: &str) -> Option<bool> {
        boolean(&*self.copy(attribute).ok()?)
    }

    pub fn number(&self, attribute: &str) -> Option<f64> {
        self.copy(attribute)
            .ok()?
            .downcast_ref::<CFNumber>()?
            .as_f64()
    }

    /// What a date or time field holds. `None` for fields that hold a text.
    pub fn moment(&self, attribute: &str) -> Option<Moment> {
        moment(&*self.copy(attribute).ok()?)
    }

    pub fn element(&self, attribute: &str) -> Result<Element, Fault> {
        self.copy(attribute)?
            .downcast::<AXUIElement>()
            .map(Element)
            .map_err(|_| Fault::Unsupported)
    }

    pub fn range(&self, attribute: &str) -> Option<(usize, usize)> {
        let r: Span = unpack(&*self.copy(attribute).ok()?, AXValueType::CFRange)?;
        Some((
            usize::try_from(r.location).ok()?,
            usize::try_from(r.length).ok()?,
        ))
    }

    /// At most `max` elements of an array attribute, without transferring the rest.
    pub fn list(&self, attribute: &str, max: usize) -> Result<Vec<Element>, Fault> {
        let mut values: *const CFArray = std::ptr::null();
        // SAFETY: `values` is a valid out pointer that receives a +1 reference on success.
        let array = unsafe {
            let code = self.0.copy_attribute_values(
                &CFString::from_str(attribute),
                0,
                max as isize,
                NonNull::from(&mut values),
            );
            owned(code, values)
        };
        match array {
            Ok(array) => Ok(elements(&array, max)),
            // Apps answer "no value" or "illegal argument" when the list is empty.
            Err(Fault::Unsupported | Fault::Other(_)) => Ok(vec![]),
            Err(fault) => Err(fault),
        }
    }

    pub fn frame(&self) -> Option<Rect> {
        let origin: CGPoint = unpack(&*self.copy("AXPosition").ok()?, AXValueType::CGPoint)?;
        let size: CGSize = unpack(&*self.copy("AXSize").ok()?, AXValueType::CGSize)?;
        Some(crate::coords::from_cg(CGRect::new(origin, size)))
    }

    pub fn is_settable(&self, attribute: &str) -> bool {
        let mut settable = 0u8;
        // SAFETY: `settable` is a valid out pointer.
        check(unsafe {
            self.0
                .is_attribute_settable(&CFString::from_str(attribute), NonNull::from(&mut settable))
        })
        .is_ok()
            && settable != 0
    }

    pub fn actions(&self) -> Vec<String> {
        let mut names: *const CFArray = std::ptr::null();
        // SAFETY: `names` is a valid out pointer that receives a +1 reference on success.
        let Ok(names) = (unsafe {
            let code = self.0.copy_action_names(NonNull::from(&mut names));
            owned(code, names)
        }) else {
            return vec![];
        };
        // SAFETY: the array holds CoreFoundation objects, and each is type-checked by `string`.
        let names = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(names) };
        names.iter().filter_map(|n| string(&n)).collect()
    }

    /// The app's own answer to "what is here?". Call it on an app element. The
    /// element for the whole system answers for all apps.
    pub fn hit_test(&self, p: Point) -> Result<Element, Fault> {
        let mut hit: *const AXUIElement = std::ptr::null();
        // SAFETY: `hit` is a valid out pointer that receives a +1 reference on success.
        unsafe {
            let code =
                self.0
                    .copy_element_at_position(p.x as f32, p.y as f32, NonNull::from(&mut hit));
            owned(code, hit).map(Element)
        }
    }

    /// Window server id of a window element. Private call, so it may be missing.
    pub fn window_id(&self) -> Option<u32> {
        type GetWindow = unsafe extern "C" fn(NonNull<AXUIElement>, *mut u32) -> AXError;
        static GET: OnceLock<Option<GetWindow>> = OnceLock::new();
        let get = (*GET.get_or_init(|| {
            // SAFETY: the signature that window managers have relied on since 10.9.
            sys::symbol(c"_AXUIElementGetWindow")
                .map(|p| unsafe { std::mem::transmute::<NonNull<c_void>, GetWindow>(p) })
        }))?;
        let mut id = 0;
        // SAFETY: the element is alive and `id` is a valid out pointer.
        check(unsafe { get(CFRetained::as_ptr(&self.0), &mut id) })
            .ok()
            .filter(|()| id != 0)
            .map(|()| id)
    }

    fn substring(&self, location: usize, length: usize) -> Option<String> {
        string(&*self.about_range("AXStringForRange", location, length)?)
    }

    /// Where these characters are on the screen.
    pub fn bounds_of(&self, location: usize, length: usize) -> Option<Rect> {
        let bounds = self.about_range("AXBoundsForRange", location, length)?;
        unpack::<CGRect>(&bounds, AXValueType::CGRect).map(crate::coords::from_cg)
    }

    /// The numbers of a list, such as the places where a slider can stand.
    pub fn numbers(&self, attribute: &str) -> Vec<f64> {
        let Ok(list) = self.copy(attribute) else {
            return vec![];
        };
        let Some(list) = list.downcast_ref::<CFArray>() else {
            return vec![];
        };
        // SAFETY: accessibility arrays hold CoreFoundation objects, and each is type-checked below.
        let list = unsafe { &*(list as *const CFArray).cast::<CFArray<CFType>>() };
        list.iter()
            .filter_map(|v| v.downcast_ref::<CFNumber>()?.as_f64())
            .collect()
    }

    fn about_range(
        &self,
        question: &'static str,
        location: usize,
        length: usize,
    ) -> Option<CFRetained<CFType>> {
        let range = Span {
            location: location as isize,
            length: length as isize,
        };
        let mut value: *const CFType = std::ptr::null();
        // SAFETY: `range` outlives the call that copies it, and `value` is a valid out pointer that
        // receives a +1 reference on success.
        let result = unsafe {
            let range = AXValue::new(AXValueType::CFRange, NonNull::from(&range).cast())?;
            let code = self.0.copy_parameterized_attribute_value(
                &CFString::from_static_str(question),
                &range,
                NonNull::from(&mut value),
            );
            owned(code, value)
        };
        result.ok()
    }

    /// Ask Chromium and Electron apps to build their accessibility tree. It changes what they
    /// report and nothing the person sees.
    pub fn enable_web_accessibility(&self) -> Result<(), Fault> {
        match self.write("AXManualAccessibility", CFBoolean::new(true)) {
            Err(Fault::Unsupported) => self.write("AXEnhancedUserInterface", CFBoolean::new(true)),
            other => other,
        }
    }

    fn write(&self, attribute: &str, value: &CFType) -> Result<(), Fault> {
        // SAFETY: both arguments are live objects for the duration of the call.
        check(unsafe {
            self.0
                .set_attribute_value(&CFString::from_str(attribute), value)
        })
    }

    // Everything below changes the app, so it takes the authority that only a permit gives.

    pub fn perform(&self, _: &Authority, action: &str) -> Result<(), Fault> {
        // SAFETY: local settings on a live element around a message with live arguments.
        unsafe {
            self.0.set_messaging_timeout(ACTION_TIMEOUT);
            let result = check(self.0.perform_action(&CFString::from_str(action)));
            self.0.set_messaging_timeout(READ_TIMEOUT);
            result
        }
    }

    pub fn set_flag(&self, _: &Authority, attribute: &str, value: bool) -> Result<(), Fault> {
        self.write(attribute, CFBoolean::new(value))
    }

    pub fn set_number(&self, _: &Authority, attribute: &str, value: f64) -> Result<(), Fault> {
        self.write(attribute, &CFNumber::new_f64(value))
    }

    pub fn set_moment(&self, _: &Authority, attribute: &str, value: Moment) -> Result<(), Fault> {
        // Around a change of the clocks the first guess can be an hour off.
        let guess = value.to_seconds(offset_at(value.to_seconds(0.0)));
        let date =
            CFDate::new(None, value.to_seconds(offset_at(guess))).ok_or(Fault::Unsupported)?;
        self.write(attribute, &date)
    }

    pub fn set_text(&self, _: &Authority, attribute: &str, value: &str) -> Result<(), Fault> {
        self.write(attribute, &CFString::from_str(value))
    }

    pub fn set_range(
        &self,
        _: &Authority,
        attribute: &str,
        location: usize,
        length: usize,
    ) -> Result<(), Fault> {
        let range = Span {
            location: location as isize,
            length: length as isize,
        };
        // SAFETY: `range` outlives the call that copies it.
        let value = unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&range).cast()) }
            .ok_or(Fault::Unsupported)?;
        self.write(attribute, &value)
    }
}

/// `CFRange` with a default, so that it can be unpacked like the other geometry types.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Span {
    location: isize,
    length: isize,
}

const FACTS: [&str; 15] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXPlaceholderValue",
    "AXIdentifier",
    "AXEnabled",
    "AXFocused",
    "AXSelected",
    "AXExpanded",
    "AXPosition",
    "AXSize",
    "AXTitleUIElement",
    "AXHelp",
    "AXURL",
];

/// Reads live elements with one batched request per element, plus one for a value and one for
/// children where those exist. The value is separate because the first answer is what tells us
/// whether the field is secret.
pub(crate) struct Live {
    facts: CFRetained<CFArray<CFString>>,
}

impl Live {
    pub fn new() -> Self {
        Self {
            facts: CFArray::from_retained_objects(&FACTS.map(CFString::from_static_str)),
        }
    }
}

impl Source for Live {
    type Handle = Element;

    fn facts(&self, h: &Element) -> Result<Facts, Fault> {
        let mut values: *const CFArray = std::ptr::null();
        let attributes: &CFArray = (*self.facts).as_ref();
        // SAFETY: `values` is a valid out pointer that receives a +1 reference on success. Every
        // slot then holds a CoreFoundation object, including `CFNull` and error values.
        let values = unsafe {
            let code = h.0.copy_multiple_attribute_values(
                attributes,
                AXCopyMultipleAttributeOptions::empty(),
                NonNull::from(&mut values),
            );
            CFRetained::cast_unchecked::<CFArray<CFType>>(owned(code, values)?)
        };
        let at = |i: usize| values.get(i);
        let text = |i| at(i).and_then(|v| string(&v)).unwrap_or_default();
        let flag = |i| at(i).and_then(|v| boolean(&v));
        let origin: Option<CGPoint> = at(10).and_then(|v| unpack(&v, AXValueType::CGPoint));
        let size: Option<CGSize> = at(11).and_then(|v| unpack(&v, AXValueType::CGSize));
        let mut facts = Facts {
            role: text(0),
            subrole: text(1),
            title: text(2),
            description: text(3),
            placeholder: text(4),
            identifier: text(5),
            label: String::new(),
            url: String::new(),
            enabled: flag(6),
            focused: flag(7).unwrap_or(false),
            selected: flag(8).unwrap_or(false),
            expanded: flag(9),
            frame: origin
                .zip(size)
                .map(|(o, s)| crate::coords::from_cg(CGRect::new(o, s))),
        };
        if matches!(facts.role.as_str(), "AXLink" | "AXWebArea") {
            facts.url = text(14);
        }
        if [&facts.title, &facts.description]
            .iter()
            .all(|s| s.trim().is_empty())
        {
            let label = at(12)
                .and_then(|v| v.downcast::<AXUIElement>().ok())
                .map(Element);
            facts.label = label
                .and_then(|l| l.text("AXValue").or_else(|| l.text("AXTitle")))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| text(13));
        }
        Ok(facts)
    }

    fn value(&self, h: &Element, facts: &Facts) -> Option<Value> {
        if facts.role == "AXTextArea"
            && h.number("AXNumberOfCharacters")
                .is_some_and(|n| n > LONG_TEXT)
        {
            let (start, length) = h
                .range("AXVisibleCharacterRange")
                .unwrap_or((0, LONG_TEXT as usize));
            return h
                .substring(start, length.min(LONG_TEXT as usize))
                .map(Value::Text);
        }
        let v = h.copy("AXValue").ok()?;
        if let Some(b) = v.downcast_ref::<CFBoolean>() {
            return Some(Value::Bool(b.as_bool()));
        }
        v.downcast_ref::<CFNumber>()
            .and_then(CFNumber::as_f64)
            .map(Value::Number)
            .or_else(|| string(&v).map(Value::Text))
            .or_else(|| {
                let shows = Shows::of(&facts.role).unwrap_or(Shows::Both);
                moment(&v).map(|m| Value::Text(m.shown(shows)))
            })
    }

    fn children(&self, h: &Element, facts: &Facts, max: usize) -> Result<Vec<Element>, Fault> {
        if matches!(facts.role.as_str(), "AXTable" | "AXOutline") {
            // A table can hold thousands of rows. Only the ones on screen matter.
            let mut rows = h.list("AXVisibleRows", max)?;
            if !rows.is_empty() {
                rows.extend(h.element("AXHeader"));
                return Ok(rows);
            }
        }
        h.list("AXChildren", max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpaired_surrogates_do_not_lose_the_string() {
        let broken = [0x48u16, 0xD800, 0x69];
        // SAFETY: the pointer and length describe `broken`, which is copied.
        let s = unsafe { CFString::with_characters(None, broken.as_ptr(), 3) }.unwrap();
        assert_eq!(lenient(&s, MAX_STRING), "H\u{FFFD}i");
        assert_eq!(string(&s).as_deref(), Some("H\u{FFFD}i"));
    }

    #[test]
    fn a_long_text_is_cut_unless_the_whole_of_it_is_needed() {
        let long = CFString::from_str(&"é".repeat(30_000));
        let units = |s: Option<String>| s.map(|s| s.encode_utf16().count());
        assert_eq!(units(string(&long)), Some(MAX_STRING as usize));
        assert_eq!(units(string_up_to(&long, isize::MAX)), Some(30_000));
    }

    #[test]
    fn error_placeholders_and_wrong_types_read_as_missing() {
        let error = -25212i32;
        // SAFETY: an `AXError` value wraps one 32-bit integer.
        let v =
            unsafe { AXValue::new(AXValueType::AXError, NonNull::from(&error).cast()) }.unwrap();
        assert!(unpack::<CGPoint>(&v, AXValueType::CGPoint).is_none());
        assert!(string(&v).is_none() && boolean(&v).is_none());
        let point = CGPoint::new(-3.0, 4.0);
        // SAFETY: `point` is the struct that the type constant names.
        let v =
            unsafe { AXValue::new(AXValueType::CGPoint, NonNull::from(&point).cast()) }.unwrap();
        assert_eq!(unpack::<CGPoint>(&v, AXValueType::CGPoint), Some(point));
        assert!(unpack::<CGSize>(&v, AXValueType::CGSize).is_none());
    }

    #[test]
    fn a_date_is_read_as_the_moment_it_was_made_from() {
        let noon = Moment {
            year: 2027,
            month: 7,
            day: 1,
            minutes: 12 * 60,
        };
        let seconds = noon.to_seconds(offset_at(noon.to_seconds(0.0)));
        let date = CFDate::new(None, seconds).unwrap();
        assert_eq!(moment(&date), Some(noon));
        assert_eq!(moment(&CFString::from_static_str("2027-07-01")), None);
    }

    #[test]
    fn faults_map_to_what_the_person_can_do() {
        use contract::{AppInfo, ControlError::*, PermissionKind};
        let app = |bundle_id: &str| AppInfo {
            bundle_id: bundle_id.into(),
            name: "Notes".into(),
            pid: 1,
        };
        assert_eq!(check(AXError(-25211)), Err(Fault::Denied));
        let denied = |bundle_id: Option<&str>| PermissionDenied {
            kind: PermissionKind::Control,
            bundle_id: bundle_id.map(Into::into),
            name: "Notes".into(),
        };
        assert_eq!(
            Fault::Denied.into_error(&app("com.apple.Notes")),
            denied(Some("com.apple.Notes"))
        );
        assert_eq!(
            Fault::Denied.into_error(&app("")),
            denied(None),
            "a helper without an id cannot be asked for by id"
        );
        assert!(matches!(
            Fault::NoAnswer.into_error(&app("com.apple.Notes")),
            AppHung { .. }
        ));
    }

    #[test]
    fn elements_compare_by_identity_without_messaging_anyone() {
        let me = std::process::id() as i32;
        assert_eq!(Element::app(me), Element::app(me));
        assert_eq!(Element::app(me).key(), Element::app(me).key());
        assert_ne!(Element::app(me), Element::app(1));
        assert_eq!(Element::app(me).pid(), Some(me));
    }
}
