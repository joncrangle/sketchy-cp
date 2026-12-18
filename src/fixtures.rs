//! Canned Finder menus and status items for headless snapshots and tests.

use std::sync::Arc;

use crate::bars::Bars;
use crate::icons::AppIcons;
use crate::model::{Action, Entry, Kind, Shortcut};
use crate::palette::{Palette, Scope};

fn k(spec: &str) -> Option<Shortcut> {
    let mut s = Shortcut::default();
    let mut key = String::new();
    for ch in spec.chars() {
        match ch {
            '⌃' => s.ctrl = true,
            '⌥' => s.alt = true,
            '⇧' => s.shift = true,
            '⌘' => s.cmd = true,
            _ => key.push(ch),
        }
    }
    s.key = key;
    Some(s)
}

const FINDER: &[(&str, &str, &str)] = &[
    ("Apple", "About This Mac", ""),
    ("Apple", "System Settings…", ""),
    ("Apple", "Sleep", ""),
    ("Apple", "Restart…", ""),
    ("Apple", "Lock Screen", "⌃⌘Q"),
    ("Apple", "Log Out User…", "⇧⌘Q"),
    ("Finder", "About Finder", ""),
    ("Finder", "Settings…", "⌘,"),
    ("Finder", "Empty Trash…", "⇧⌘⌫"),
    ("Finder", "Hide Finder", "⌘H"),
    ("File", "New Finder Window", "⌘N"),
    ("File", "New Folder", "⇧⌘N"),
    ("File", "New Tab", "⌘T"),
    ("File", "Open", "⌘O"),
    ("File", "Close Window", "⌘W"),
    ("File", "Get Info", "⌘I"),
    ("File", "Duplicate", "⌘D"),
    ("File", "Make Alias", "⌃⌘A"),
    ("File", "Quick Look", "⌘Y"),
    ("File", "Find", "⌘F"),
    ("Edit", "Undo", "⌘Z"),
    ("Edit", "Redo", "⇧⌘Z"),
    ("Edit", "Cut", "⌘X"),
    ("Edit", "Copy", "⌘C"),
    ("Edit", "Paste", "⌘V"),
    ("Edit", "Select All", "⌘A"),
    ("Edit", "Show Clipboard", ""),
    ("View", "as Icons", "⌘1"),
    ("View", "as List", "⌘2"),
    ("View", "as Columns", "⌘3"),
    ("View", "as Gallery", "⌘4"),
    ("View", "Use Stacks", "⌃⌘0"),
    ("View/Sort By", "Name", "⌃⌥⌘1"),
    ("View/Sort By", "Kind", "⌃⌥⌘2"),
    ("View/Sort By", "Date Modified", "⌃⌥⌘4"),
    ("View", "Show Path Bar", "⌥⌘P"),
    ("View", "Show Status Bar", "⌘/"),
    ("View", "Hide Sidebar", "⌃⌘S"),
    ("View", "Show Preview", "⇧⌘P"),
    ("View", "Enter Full Screen", "⌃⌘F"),
    ("Go", "Back", "⌘["),
    ("Go", "Forward", "⌘]"),
    ("Go", "Enclosing Folder", "⌘↑"),
    ("Go", "Recents", "⇧⌘F"),
    ("Go", "Documents", "⇧⌘O"),
    ("Go", "Desktop", "⇧⌘D"),
    ("Go", "Downloads", "⌥⌘L"),
    ("Go", "Home", "⇧⌘H"),
    ("Go", "Applications", "⇧⌘A"),
    ("Go", "Utilities", "⇧⌘U"),
    ("Go", "Go to Folder…", "⇧⌘G"),
    ("Go", "Connect to Server…", "⌘K"),
    ("Window", "Minimize", "⌘M"),
    ("Window", "Zoom", ""),
    ("Window", "Move Window to Left Side of Screen", ""),
    ("Window", "Cycle Through Windows", "⌘`"),
    ("Window", "Bring All to Front", ""),
    ("Help", "Finder Help", ""),
    ("Help", "Tips for Your Mac", ""),
];

pub fn finder_menus() -> Vec<Entry> {
    FINDER
        .iter()
        .map(|&(path, title, keys)| {
            let path: Vec<String> = path.split('/').map(str::to_owned).collect();
            Entry::menu(&path, title, Action::Press(None))
                .shortcut(if keys.is_empty() { None } else { k(keys) })
                .enabled(title != "Cut")
                .checked(matches!(title, "as Columns" | "Name"))
        })
        .collect()
}

pub fn extras() -> Vec<Entry> {
    [
        ("Tailscale", "Tailscale"),
        ("1Password", "1Password"),
        ("Control Center", "Wi‑Fi"),
        ("Control Center", "Bluetooth"),
        ("Control Center", "Sound"),
        ("Control Center", "Battery"),
        ("Control Center", "Focus"),
        ("Control Center", "Control Center"),
        ("Control Center", "Clock"),
    ]
    .into_iter()
    .map(|(owner, label)| Entry::new(Kind::Extra, label, owner, "Menu bar extras", Action::PressExtra(None)))
    .collect()
}

pub const APP_ICONS: &str = "[ [[Finder]] ] = ':finder:',\n[ [[Tailscale]] ] = ':tailscale:',\n[ [[1Password]] ] = ':one_password:',\n";

/// A palette over Finder with both bars hidden, as the daemon shows it.
pub fn palette() -> Palette {
    let icons = Arc::new(AppIcons::parse(APP_ICONS));
    let mut p = Palette::new(icons, None, None);
    let bars = Bars { menu_hidden: true, dock_hidden: true };
    let g = p.begin(Some(1), Some("Finder".into()), true, bars);
    p.set_menus(g, 1, finder_menus());
    p.set_extras(g, extras());
    p.preview = true;
    p
}

pub fn type_query(p: &mut Palette, q: &str) {
    p.query = rune::TextEdit::new(q);
    p.query.focused = true;
    p.rebuild();
}

type Scene = (&'static str, fn(&mut Palette));

pub const SCENES: &[Scene] = &[
    ("browse", |_| {}),
    ("search", |p| type_query(p, "go fold")),
    ("typo", |p| type_query(p, "dupliate")),
    ("down", |p| {
        let items: Vec<usize> = (0..p.rows.len()).filter(|&i| matches!(p.rows[i], crate::palette::Row::Item(_))).collect();
        p.sel = items.get(3).copied();
    }),
    ("extras", |p| p.set_scope(Scope::Extras)),
    ("system", |p| p.set_scope(Scope::System)),
    ("bars-shown", |p| {
        p.set_bars(Bars { menu_hidden: false, dock_hidden: true });
        p.set_scope(Scope::System);
    }),
    ("empty", |p| type_query(p, "zzqx")),
    ("loading", |p| {
        let bars = p.bars;
        p.begin(Some(2), Some("WezTerm".into()), true, bars);
        p.set_scope(Scope::Menus);
    }),
    ("no-access", |p| {
        let bars = p.bars;
        p.begin(Some(1), Some("Finder".into()), false, bars);
    }),
];
