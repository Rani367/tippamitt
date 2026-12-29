//! Symbols looked up at run time, so the binary still loads where they do not exist.

use objc2_core_foundation::CFString;
use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
};

/// Address of an already loaded symbol, or `None` on systems without it.
pub(crate) fn symbol(name: &CStr) -> Option<NonNull<c_void>> {
    // SAFETY: `name` is a valid C string and `RTLD_DEFAULT` searches loaded images only.
    NonNull::new(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) })
}

/// Same, after loading the private SkyLight framework.
pub(crate) fn skylight_symbol(name: &CStr) -> Option<NonNull<c_void>> {
    static LOAD: std::sync::Once = std::sync::Once::new();
    LOAD.call_once(|| {
        let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
        // SAFETY: a system framework that AppKit has normally loaded already. Failure is fine,
        // because the lookup below then finds nothing.
        unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_GLOBAL) };
    });
    symbol(name)
}

/// Value of an exported `CFStringRef const`.
pub(crate) fn string_constant(name: &CStr) -> Option<&'static CFString> {
    let address = symbol(name)?.cast::<*const CFString>();
    // SAFETY: callers pass names that the SDK declares as `CFStringRef const`. The variable is
    // initialised at load time and the string lives as long as the process.
    unsafe { (*address.as_ptr()).as_ref() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_symbols_are_none_and_not_a_crash() {
        assert!(symbol(c"definitely_not_a_symbol_4711").is_none());
        assert!(string_constant(c"kAXNoSuchConstant").is_none());
        assert!(skylight_symbol(c"SLNoSuchFunction").is_none());
    }
}
