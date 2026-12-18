//! What the palette lists: menu items, status-bar extras and the bar/Dock toggles.

use crate::mac::cf::Owned;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
    pub key: String,
}

impl Shortcut {
    /// The keycaps in the order macOS menus draw them: ⌃ ⌥ ⇧ ⌘ key.
    pub fn caps(&self) -> Vec<&str> {
        let mut caps = Vec::with_capacity(5);
        for (on, cap) in [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.cmd, "⌘")] {
            if on {
                caps.push(cap);
            }
        }
        caps.push(self.key.as_str());
        caps
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Menu,
    Extra,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)] // MenuBar reads better than Menu next to Dock
pub enum Bar {
    MenuBar,
    Dock,
    Both,
}

#[derive(Clone, Debug)]
pub enum Action {
    /// Press a menu item. `None` in fixtures and tests.
    Press(Option<Owned>),
    /// Click a status item, briefly revealing the menu bar so its popup has somewhere to hang.
    PressExtra(Option<Owned>),
    Toggle(Bar),
    /// Open Privacy & Security › Accessibility so the daemon can be allowed.
    OpenAccessibility,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    pub title: String,
    /// Where it lives: `File › Export` for a menu item, the owning app for a status item.
    pub context: String,
    /// The top-level menu (or section) it is grouped under when nothing is typed.
    pub group: String,
    pub shortcut: Option<Shortcut>,
    pub enabled: bool,
    pub checked: bool,
    pub action: Action,
    /// `title` then `context`, the text the matcher scores.
    pub hay: String,
}

pub const CRUMB: &str = " › ";
/// The group of the first top-level menu, the system-wide Apple menu.
pub const APPLE_MENU: &str = "Apple";

impl Entry {
    pub fn new(kind: Kind, title: impl Into<String>, context: impl Into<String>, group: impl Into<String>, action: Action) -> Entry {
        let (title, context) = (title.into(), context.into());
        let hay = if context.is_empty() { title.clone() } else { format!("{title}  {context}") };
        Entry { kind, title, context, group: group.into(), shortcut: None, enabled: true, checked: false, action, hay }
    }

    pub fn shortcut(mut self, s: Option<Shortcut>) -> Entry {
        self.shortcut = s;
        self
    }

    pub fn enabled(mut self, on: bool) -> Entry {
        self.enabled = on;
        self
    }

    pub fn checked(mut self, on: bool) -> Entry {
        self.checked = on;
        self
    }

    /// Byte offset in `hay` where `context` starts.
    pub fn context_start(&self) -> usize {
        self.title.len() + 2
    }

    pub fn menu(path: &[String], title: impl Into<String>, action: Action) -> Entry {
        let group = path.first().cloned().unwrap_or_default();
        Entry::new(Kind::Menu, title, path.join(CRUMB), group, action)
    }
}

/// The three bar commands, with the state they would leave behind spelled out.
pub fn system_entries(menu_hidden: bool, dock_hidden: bool) -> Vec<Entry> {
    let verb = |hidden: bool| if hidden { "Show" } else { "Hide" };
    let now = |hidden: bool| if hidden { "hidden now" } else { "shown now" };
    let both_hidden = menu_hidden && dock_hidden;
    let both_now = match (menu_hidden, dock_hidden) {
        (true, true) => "both hidden now",
        (false, false) => "both shown now",
        _ => "one shown now",
    };
    vec![
        Entry::new(Kind::System, format!("{} menu bar", verb(menu_hidden)), now(menu_hidden), "System", Action::Toggle(Bar::MenuBar)),
        Entry::new(Kind::System, format!("{} Dock", verb(dock_hidden)), now(dock_hidden), "System", Action::Toggle(Bar::Dock)),
        Entry::new(Kind::System, format!("{} menu bar and Dock", verb(both_hidden)), both_now, "System", Action::Toggle(Bar::Both)),
    ]
}
