//! The part of an accessibility tree we read, and everything derived from it. No I/O.

use super::role::{self, Kind};
use crate::{coords, text};
use contract::{Rect, States};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(untagged))]
pub(crate) enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl Value {
    fn is_on(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Number(n) => Some(*n != 0.0),
            Value::Text(_) => None,
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => format!("{}", (n * 1000.0).round() / 1000.0),
            Value::Text(t) => text::value(t),
        }
    }
}

/// Everything about one element except its value and children, which cost a second request.
#[derive(Clone, Debug, Default)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(crate) struct Facts {
    pub role: String,
    pub subrole: String,
    pub title: String,
    pub description: String,
    pub placeholder: String,
    pub identifier: String,
    /// Text of the separate label that AppKit forms use.
    pub label: String,
    /// Where a link leads, or the address of a page. Empty for everything else.
    pub url: String,
    pub enabled: Option<bool>,
    pub focused: bool,
    pub selected: bool,
    pub expanded: Option<bool>,
    #[cfg_attr(test, serde(deserialize_with = "tests::frame"))]
    pub frame: Option<Rect>,
}

impl Facts {
    pub fn is_secure(&self) -> bool {
        role::is_secure(
            &self.role,
            &self.subrole,
            [
                &self.title,
                &self.description,
                &format!("{} {}", self.placeholder, self.label),
                &self.identifier,
            ],
        )
    }

    pub fn kind(&self) -> (&'static str, Kind) {
        role::classify(&self.role, &self.subrole)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub facts: Facts,
    pub value: Option<Value>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub depth: u16,
}

/// Parents always come before their children.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    pub nodes: Vec<Node>,
}

/// What makes an element itself. If any of this changes, a reference to it is stale, even when
/// the app hands us the same object. Lists reuse one object for different rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    role: String,
    subrole: String,
    identifier: String,
    name: String,
    /// Words of the row the element sits in. It tells one Delete button from the next.
    row: Option<String>,
    url: String,
}

impl Fingerprint {
    /// Stands for a page that draws itself, of which there is one behind an element.
    pub fn of_editor() -> Self {
        Self {
            role: "editor".into(),
            subrole: String::new(),
            identifier: String::new(),
            name: String::new(),
            row: None,
            url: String::new(),
        }
    }
}

/// An element as the planner sees it, before it gets a reference.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub index: usize,
    pub role: &'static str,
    pub name: String,
    pub identifier: Option<String>,
    pub value: Option<String>,
    pub states: States,
    pub frame: Option<Rect>,
    pub group: Option<String>,
    pub depth: u16,
    pub secure: bool,
    pub multiline: bool,
    pub url: Option<String>,
}

const MAX_DERIVED: usize = 120;

impl Tree {
    pub fn push(&mut self, parent: Option<usize>, facts: Facts, value: Option<Value>) -> usize {
        let index = self.nodes.len();
        let depth = parent.map_or(0, |p| self.nodes[p].depth.saturating_add(1));
        if let Some(p) = parent {
            self.nodes[p].children.push(index);
        }
        self.nodes.push(Node {
            facts,
            value,
            parent,
            children: vec![],
            depth,
        });
        index
    }

    pub fn ancestors(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.nodes[index].parent, |i| self.nodes[*i].parent)
    }

    /// Reading order.
    fn walk(&self) -> impl Iterator<Item = usize> + '_ {
        let mut stack: Vec<usize> = (0..self.nodes.len())
            .rev()
            .filter(|i| self.nodes[*i].parent.is_none())
            .collect();
        std::iter::from_fn(move || {
            let next = stack.pop()?;
            stack.extend(self.nodes[next].children.iter().rev());
            Some(next)
        })
    }

    pub fn name(&self, index: usize) -> String {
        let Node { facts, value, .. } = &self.nodes[index];
        let (role, kind) = facts.kind();
        let given = [
            &facts.title,
            &facts.description,
            &facts.label,
            &facts.placeholder,
        ]
        .into_iter()
        .map(|s| text::line(s, text::MAX_NAME))
        .find(|s| !s.is_empty());
        let shown = || match value {
            Some(Value::Text(t)) => text::line(t, text::MAX_NAME),
            _ => String::new(),
        };
        match kind {
            Kind::Text if role != "progress" => Some(shown())
                .filter(|s| !s.is_empty())
                .or(given)
                .unwrap_or_default(),
            Kind::Control if !role::is_editable(role) => given
                .or_else(|| role::window_button(&facts.subrole).map(str::to_owned))
                .unwrap_or_else(|| self.words(index)),
            _ => given.unwrap_or_default(),
        }
    }

    /// Static words inside an element. What the person typed into fields is left out, so typing
    /// does not change what a row is.
    fn words(&self, index: usize) -> String {
        let mut out = String::new();
        let mut stack: Vec<usize> = self.nodes[index].children.iter().rev().copied().collect();
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            let (role, kind) = node.facts.kind();
            if kind == Kind::Text && role != "progress" || kind == Kind::Picture {
                let name = self.name(i);
                if !name.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&name);
                }
                if out.len() >= MAX_DERIVED {
                    break;
                }
            } else if !role::is_editable(role) {
                stack.extend(node.children.iter().rev());
            }
        }
        text::line(&out, MAX_DERIVED)
    }

    /// The nearest row around an element, whose words belong to its identity.
    pub fn row(&self, index: usize) -> Option<usize> {
        self.ancestors(index)
            .find(|i| self.nodes[*i].facts.role == "AXRow")
    }

    pub fn fingerprint(&self, index: usize) -> Fingerprint {
        let facts = &self.nodes[index].facts;
        Fingerprint {
            role: facts.role.clone(),
            subrole: facts.subrole.clone(),
            identifier: facts.identifier.clone(),
            name: self.name(index),
            row: self.row(index).map(|i| self.words(i)),
            url: facts.url.clone(),
        }
    }

    fn group(&self, index: usize) -> Option<String> {
        self.ancestors(index).find_map(|i| {
            let (role, kind) = self.nodes[i].facts.kind();
            // Naming the window itself would only repeat what the snapshot already says.
            if kind != Kind::Container || role == "group" && self.nodes[i].facts.role == "AXWindow"
            {
                return None;
            }
            let name = self.name(i);
            if !name.is_empty() && role != "cell" {
                return Some(format!("{role} \"{}\"", text::line(&name, 60)));
            }
            role::is_landmark(role).then(|| role.to_owned())
        })
    }

    fn states(&self, index: usize) -> States {
        let Node { facts, value, .. } = &self.nodes[index];
        let (role, _) = facts.kind();
        let on = value.as_ref().and_then(Value::is_on);
        States {
            disabled: facts.enabled == Some(false),
            focused: facts.focused,
            selected: facts.selected || (role == "tab" && on == Some(true)),
            checked: on.filter(|_| matches!(role, "checkbox" | "switch" | "radio")),
            expanded: facts.expanded.or(on.filter(|_| role == "disclosure")),
        }
    }

    pub fn item(&self, index: usize) -> Item {
        let node = &self.nodes[index];
        let (role, _) = node.facts.kind();
        let secure = node.facts.is_secure();
        let has_own_value = matches!(
            role,
            "field" | "combobox" | "slider" | "stepper" | "progress" | "popup" | "cell"
        );
        // A name is short. A paragraph keeps its full text as the value.
        let is_long = role == "text"
            && matches!(&node.value, Some(Value::Text(t)) if t.chars().count() > text::MAX_NAME);
        let value = node
            .value
            .as_ref()
            .filter(|_| !secure && (has_own_value || is_long));
        Item {
            index,
            role,
            name: self.name(index),
            identifier: Some(text::line(&node.facts.identifier, text::MAX_NAME))
                .filter(|s| !s.is_empty()),
            value: value.map(Value::shown).filter(|v| !v.is_empty()),
            states: self.states(index),
            frame: node.facts.frame,
            group: self.group(index),
            depth: node.depth,
            secure,
            multiline: node.facts.role == "AXTextArea",
            // Whole and unchanged, because it is judged and not only shown.
            url: Some(node.facts.url.clone()).filter(|u| !u.is_empty()),
        }
    }

    /// What the planner needs to see: every control in view, and the text that is not already
    /// part of a control's name. `clip` is the window. Menus are drawn outside it.
    pub fn prune(&self, clip: Rect) -> Vec<Item> {
        self.walk()
            .filter(|i| self.is_worth_showing(*i, clip))
            .map(|i| self.item(i))
            .collect()
    }

    fn is_worth_showing(&self, index: usize, clip: Rect) -> bool {
        let node = &self.nodes[index];
        let (role, kind) = node.facts.kind();
        let in_menu = self
            .ancestors(index)
            .any(|i| self.nodes[i].facts.role == "AXMenu");
        let in_view = node
            .facts
            .frame
            .is_none_or(|f| in_menu || coords::intersect(f, clip).is_some());
        // A menu separator is an item with neither a name nor a use.
        let useful = match kind {
            Kind::Control => role != "menuitem" || !self.name(index).is_empty(),
            Kind::Text | Kind::Picture => {
                !self.is_spoken_for(index)
                    && (!self.name(index).is_empty() || role == "progress" && node.value.is_some())
            }
            // Spreadsheets put the value on the cell itself.
            Kind::Container => {
                role == "cell"
                    && node.children.is_empty()
                    && matches!(&node.value, Some(Value::Text(t)) if !t.trim().is_empty())
            }
            Kind::Skip => false,
        };
        in_view && useful
    }

    /// A control or heading around this text already carries it in its name.
    fn is_spoken_for(&self, index: usize) -> bool {
        let Some(outer) = self
            .ancestors(index)
            .find(|i| matches!(self.nodes[*i].facts.kind().1, Kind::Control | Kind::Text))
        else {
            return false;
        };
        self.name(outer).contains(&self.name(index))
    }

    /// Every named element matching all words of `query`, best first, including hidden ones.
    pub fn search(&self, query: &str, max: usize) -> Vec<Item> {
        let query = text::fold(query);
        let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            return vec![];
        }
        let mut hits: Vec<(u8, Item)> = self
            .walk()
            .filter(|i| {
                matches!(
                    self.nodes[*i].facts.kind().1,
                    Kind::Control | Kind::Text | Kind::Picture
                )
            })
            .filter_map(|i| {
                let item = self.item(i);
                let name = text::fold(&item.name);
                let all = format!(
                    "{} {name} {} {}",
                    item.role,
                    text::fold(item.value.as_deref().unwrap_or("")),
                    item.identifier.as_deref().unwrap_or("").to_lowercase()
                );
                let duplicate =
                    self.nodes[i].facts.kind().1 != Kind::Control && self.is_spoken_for(i);
                let rank = if name == query {
                    0
                } else if name.starts_with(&query) {
                    1
                } else if name.contains(&query) {
                    2
                } else {
                    3
                };
                (!duplicate && words.iter().all(|w| all.contains(w))).then_some((rank, item))
            })
            .collect();
        hits.sort_by_key(|(rank, _)| *rank);
        hits.into_iter().take(max).map(|(_, item)| item).collect()
    }

    /// Changes when anything a person could notice changes.
    pub fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for i in self.walk() {
            let node = &self.nodes[i];
            let States {
                disabled,
                focused,
                selected,
                checked,
                expanded,
            } = self.states(i);
            (
                &node.facts.role,
                self.name(i),
                disabled,
                focused,
                selected,
                checked,
                expanded,
            )
                .hash(&mut h);
            if let Some(v) = &node.value {
                v.shown().hash(&mut h);
            }
        }
        h.finish()
    }
}

/// Share of `clip` covered by named controls, on a 32 by 32 grid so that overlaps count once.
pub(crate) fn coverage(items: &[Item], clip: Rect) -> f32 {
    const N: usize = 32;
    if coords::area(clip) <= 0.0 {
        return 0.0;
    }
    let mut grid = [[false; N]; N];
    let cell =
        |offset: f64, size: f64| ((offset / size * N as f64).round().clamp(0.0, N as f64)) as usize;
    for item in items.iter().filter(|i| {
        !i.name.is_empty() && !matches!(i.role, "text" | "heading" | "image" | "progress")
    }) {
        let Some(f) = item.frame.and_then(|f| coords::intersect(f, clip)) else {
            continue;
        };
        for row in &mut grid[cell(f.y - clip.y, clip.h)..cell(f.y + f.h - clip.y, clip.h)] {
            row[cell(f.x - clip.x, clip.w)..cell(f.x + f.w - clip.x, clip.w)].fill(true);
        }
    }
    grid.iter().flatten().filter(|c| **c).count() as f32 / (N * N) as f32
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde::Deserialize;

    /// Fixture nodes, written by hand to match the shape real apps report.
    #[derive(Clone, Debug, Default, Deserialize)]
    #[serde(default)]
    pub(crate) struct Fixture {
        #[serde(flatten)]
        pub facts: Facts,
        pub value: Option<Value>,
        pub children: Vec<Fixture>,
    }

    pub(super) fn frame<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Rect>, D::Error> {
        Ok(Option::<[f64; 4]>::deserialize(d)?.map(|[x, y, w, h]| Rect { x, y, w, h }))
    }

    pub(crate) fn fixture(name: &str) -> Fixture {
        let path = format!("{}/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    pub(crate) fn tree(fixture: &Fixture) -> Tree {
        fn add(tree: &mut Tree, parent: Option<usize>, f: &Fixture) {
            let index = tree.push(parent, f.facts.clone(), f.value.clone());
            f.children.iter().for_each(|c| add(tree, Some(index), c));
        }
        let mut t = Tree::default();
        add(&mut t, None, fixture);
        t
    }

    fn pruned(name: &str) -> (Tree, Vec<Item>) {
        let t = tree(&fixture(name));
        let clip = t.nodes[0].facts.frame.unwrap();
        let items = t.prune(clip);
        (t, items)
    }

    fn lines(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .map(|i| {
                format!(
                    "{} \"{}\"{}",
                    i.role,
                    i.name,
                    i.group
                        .as_ref()
                        .map(|g| format!(" in {g}"))
                        .unwrap_or_default()
                )
            })
            .collect()
    }

    fn position(t: &Tree, identifier: &str) -> usize {
        t.nodes
            .iter()
            .position(|n| n.facts.identifier == identifier)
            .unwrap()
    }

    #[test]
    fn mail_window_keeps_controls_and_folds_row_text() {
        let (_, items) = pruned("mail");
        assert_eq!(
            lines(&items),
            [
                "button \"New Message\" in toolbar",
                "button \"Delete\" in toolbar",
                "field \"Search\" in toolbar",
                "row \"Inbox 3\" in outline \"Mailboxes\"",
                "row \"Sent\" in outline \"Mailboxes\"",
                "row \"Dana Levi Lunch on Friday? 09:41\" in table \"Messages\"",
                "button \"Flag\" in table \"Messages\"",
                "row \"Build bot Nightly passed 08:00\" in table \"Messages\"",
                "button \"Flag\" in table \"Messages\"",
                "text \"Are you free at one?\"",
            ]
        );
        assert!(items[1].states.disabled);
        assert!(items[3].states.selected);
        assert_eq!(items[2].value, None);
    }

    #[test]
    fn web_form_never_exposes_a_password_and_labels_fields() {
        let (_, items) = pruned("web_form");
        let email = items.iter().find(|i| i.name == "Email").unwrap();
        assert_eq!(
            (email.role, email.value.as_deref(), email.secure),
            ("field", Some("me@example.com"), false)
        );
        let secrets: Vec<_> = items.iter().filter(|i| i.secure).collect();
        assert_eq!(
            secrets.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["Password", "Repeat password"]
        );
        assert!(secrets.iter().all(|i| i.value.is_none()));
        assert_eq!(
            items
                .iter()
                .find(|i| i.role == "checkbox")
                .unwrap()
                .states
                .checked,
            Some(true)
        );
        assert!(
            !items.iter().any(|i| i.name == "Below the fold"),
            "out of view"
        );
        assert_eq!(email.group.as_deref(), Some("page \"Sign up\""));
    }

    #[test]
    fn search_reaches_what_pruning_hid() {
        let (t, _) = pruned("web_form");
        assert_eq!(t.search("below fold", 5)[0].name, "Below the fold");
        assert_eq!(t.search("create account", 5)[0].role, "button");
        assert!(t.search("  ", 5).is_empty());
        assert!(
            t.search("hunter2", 5).is_empty(),
            "a password must not be searchable"
        );
    }

    #[test]
    fn a_reused_row_object_gets_a_different_fingerprint() {
        let (mut t, _) = pruned("mail");
        let flag = position(&t, "flag-1");
        let before = t.fingerprint(flag);
        assert_ne!(
            before,
            t.fingerprint(position(&t, "flag-2")),
            "same button in another row"
        );
        assert_eq!(before, t.fingerprint(flag));
        // The table scrolls and the app reuses the same objects for another message.
        let subject = position(&t, "subject-1");
        t.nodes[subject].value = Some(Value::Text("Invoice overdue".into()));
        assert_ne!(before, t.fingerprint(flag));
    }

    #[test]
    fn typing_does_not_change_what_a_field_is() {
        let (mut t, _) = pruned("web_form");
        let email = position(&t, "email");
        let before = t.fingerprint(email);
        t.nodes[email].value = Some(Value::Text("other@example.com".into()));
        assert_eq!(before, t.fingerprint(email));
        t.nodes[email].facts.label = "Card number".into();
        assert_ne!(before, t.fingerprint(email));
    }

    #[test]
    fn digest_sees_state_changes_and_ignores_movement() {
        let (mut t, _) = pruned("web_form");
        let before = t.digest();
        let box_ = t
            .nodes
            .iter()
            .position(|n| n.facts.role == "AXCheckBox")
            .unwrap();
        t.nodes[box_].facts.frame = None;
        assert_eq!(before, t.digest());
        t.nodes[box_].value = Some(Value::Number(0.0));
        assert_ne!(before, t.digest());
    }

    #[test]
    fn open_menu_is_listed_although_it_is_outside_the_window() {
        let (_, items) = pruned("open_menu");
        assert_eq!(
            lines(&items),
            [
                "popup \"Format\"",
                "menuitem \"Plain Text\" in menu",
                "menuitem \"Rich Text\" in menu"
            ]
        );
    }

    #[test]
    fn links_say_where_they_lead_and_become_stale_when_that_changes() {
        let mut t = Tree::default();
        let long = format!("https://example.com/?q={}", "x".repeat(900));
        let facts = |role: &str, url: &str| Facts {
            role: role.into(),
            title: "Read on".into(),
            url: url.into(),
            ..Facts::default()
        };
        t.push(None, facts("AXLink", &long), None);
        assert_eq!(t.item(0).url.as_deref(), Some(long.as_str()), "never cut");
        let before = t.fingerprint(0);
        t.nodes[0].facts.url = "https://other.example".into();
        assert_ne!(before, t.fingerprint(0));
        t.push(None, facts("AXButton", ""), None);
        assert_eq!(t.item(1).url, None);
    }

    #[test]
    fn only_text_areas_hold_several_lines() {
        let mut t = Tree::default();
        for role in ["AXTextArea", "AXTextField", "AXSearchField"] {
            let facts = Facts {
                role: role.into(),
                ..Facts::default()
            };
            t.push(None, facts, None);
        }
        let several: Vec<bool> = (0..3).map(|i| t.item(i).multiline).collect();
        assert_eq!(several, [true, false, false]);
    }

    #[test]
    fn a_form_names_the_group_of_what_is_in_it() {
        let mut t = Tree::default();
        let form = t.push(
            None,
            Facts {
                role: "AXGroup".into(),
                subrole: "AXLandmarkForm".into(),
                ..Facts::default()
            },
            None,
        );
        let button = Facts {
            role: "AXButton".into(),
            title: "Go".into(),
            ..Facts::default()
        };
        let button = t.push(Some(form), button, None);
        assert_eq!(t.item(button).group.as_deref(), Some("form"));
        t.nodes[form].facts.description = "Sign up".into();
        assert_eq!(t.item(button).group.as_deref(), Some("form \"Sign up\""));
    }

    #[test]
    fn paragraphs_are_not_cut_down_to_a_name() {
        let mut t = Tree::default();
        let text = "word ".repeat(100);
        t.push(
            None,
            Facts {
                role: "AXStaticText".into(),
                ..Facts::default()
            },
            Some(Value::Text(text.clone())),
        );
        let item = t.item(0);
        assert!(item.name.chars().count() <= text::MAX_NAME);
        assert_eq!(item.value, Some(text));
    }

    #[test]
    fn coverage_counts_overlaps_once_and_ignores_unnamed_controls() {
        let clip = Rect {
            x: 0.0,
            y: 0.0,
            w: 320.0,
            h: 320.0,
        };
        let item = |name: &str, role, w| Item {
            index: 0,
            role,
            name: name.into(),
            identifier: None,
            value: None,
            states: States::default(),
            frame: Some(Rect {
                x: 0.0,
                y: 0.0,
                w,
                h: 320.0,
            }),
            group: None,
            depth: 0,
            secure: false,
            multiline: false,
            url: None,
        };
        assert_eq!(
            coverage(&[item("a", "button", 160.0), item("b", "row", 80.0)], clip),
            0.5
        );
        assert_eq!(
            coverage(&[item("", "button", 160.0), item("t", "text", 160.0)], clip),
            0.0
        );
        assert_eq!(
            coverage(&[item("a", "button", 160.0)], Rect::default()),
            0.0
        );
    }
}
