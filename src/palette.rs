//! The palette's state: what is listed, what is typed, what is selected, and what Enter runs.

use std::sync::Arc;

use rune::{AppHandle, Key, KeyEvent, TextEdit, Tx};

use crate::bars::Bars;
use crate::icons::AppIcons;
use crate::model::{APPLE_MENU, Action, Entry, Kind, system_entries};
use crate::search::{Hit, rank};

/// Rows listed at most (only the visible ones are built).
pub const MAX_ROWS: usize = 8000;
const PAGE: isize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Menus,
    Extras,
    System,
}

impl Scope {
    pub const ALL: [Scope; 4] = [Scope::All, Scope::Menus, Scope::Extras, Scope::System];

    pub fn label(self) -> &'static str {
        match self {
            Scope::All => "All",
            Scope::Menus => "Menus",
            Scope::Extras => "Extras",
            Scope::System => "System",
        }
    }

    fn admits(self, kind: Kind) -> bool {
        match self {
            Scope::All => true,
            Scope::Menus => kind == Kind::Menu,
            Scope::Extras => kind == Kind::Extra,
            Scope::System => kind == Kind::System,
        }
    }

    fn step(self, among: &[Scope], by: isize) -> Scope {
        let i = among.iter().position(|&s| s == self).unwrap_or(0) as isize;
        among[(i + by).rem_euclid(among.len() as isize) as usize]
    }
}

/// Where the front app's menus are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Loading,
    Ready,
    /// Accessibility isn't granted, so nothing can be read or pressed.
    NoAccess,
    /// No front app could be found (the desktop, or a process with no menu bar).
    NoApp,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Header { title: String },
    Item(Hit),
}

/// Runs an action once the panel is out of the way. The daemon passes one that touches the
/// system; previews and tests leave it unset and only record `last_run`.
pub type Exec = Arc<dyn Fn(Action) + Send + Sync>;

pub struct Palette {
    pub query: TextEdit,
    pub scope: Scope,
    pub app_name: String,
    pub load: Load,
    pub menus: Vec<Entry>,
    pub extras: Vec<Entry>,
    pub bars: Bars,
    pub entries: Vec<Entry>,
    pub rows: Vec<Row>,
    /// Row index of the selected item (never a header).
    pub sel: Option<usize>,
    pub icons: Arc<AppIcons>,
    pub me: Option<AppHandle<Palette>>,
    pub exec: Option<Exec>,
    pub last_run: Option<String>,
    /// Draw a desktop behind the panel, for headless snapshots.
    pub preview: bool,
    /// Bumped on every show, so a menu read that finishes late for an earlier app is dropped.
    pub generation: u64,
    pub manage_bars: bool,
    /// The user has moved the selection since the list last changed shape; data arriving
    /// later keeps their pick instead of snapping back to the top.
    moved: bool,
    /// Bumped whenever `rows` is rebuilt; the virtual list reuses its keys while it holds.
    pub rows_gen: u64,
    cache: Vec<(i32, Vec<Entry>)>,
    pid: Option<i32>,
}

impl Palette {
    pub fn new(icons: Arc<AppIcons>, me: Option<AppHandle<Palette>>, exec: Option<Exec>) -> Palette {
        let mut query = TextEdit::new("");
        query.focused = true;
        let mut p = Palette {
            query,
            scope: Scope::All,
            app_name: String::new(),
            load: Load::NoApp,
            menus: Vec::new(),
            extras: Vec::new(),
            bars: Bars { menu_hidden: false, dock_hidden: false },
            entries: Vec::new(),
            rows: Vec::new(),
            sel: None,
            icons,
            me,
            exec,
            last_run: None,
            preview: false,
            generation: 0,
            manage_bars: true,
            moved: false,
            rows_gen: 0,
            cache: Vec::new(),
            pid: None,
        };
        p.refresh_entries();
        p.rebuild();
        p
    }

    /// A fresh palette for the app now in front. Menus read last time for the same app show
    /// straight away; the new read replaces them when it lands.
    pub fn begin(&mut self, pid: Option<i32>, app_name: Option<String>, trusted: bool, bars: Bars) -> u64 {
        self.generation += 1;
        self.query.clear();
        self.query.focused = true;
        self.scope = Scope::All;
        self.bars = bars;
        self.pid = pid;
        self.app_name = app_name.unwrap_or_default();
        self.menus = pid
            .filter(|_| trusted)
            .and_then(|p| self.cache.iter().find(|(c, _)| *c == p))
            .map(|(_, m)| m.clone())
            .unwrap_or_default();
        if !trusted {
            self.extras.clear();
        }
        self.load = match (trusted, pid) {
            (false, _) => Load::NoAccess,
            (true, None) => Load::NoApp,
            (true, Some(_)) => Load::Loading,
        };
        self.refresh_entries();
        self.rebuild();
        self.generation
    }

    pub fn set_menus(&mut self, generation: u64, pid: i32, menus: Vec<Entry>) {
        if generation != self.generation || self.pid != Some(pid) {
            return;
        }
        self.cache.retain(|(p, _)| *p != pid);
        self.cache.insert(0, (pid, menus.clone()));
        self.cache.truncate(6);
        self.menus = menus;
        self.load = Load::Ready;
        self.refresh_entries();
        self.rebuild_keep_selection();
    }

    /// Status items read for the show numbered `generation`; a read for an earlier show is
    /// dropped, as is any read while Accessibility is missing.
    pub fn set_extras(&mut self, generation: u64, extras: Vec<Entry>) {
        if generation != self.generation || self.load == Load::NoAccess {
            return;
        }
        self.extras = extras;
        self.refresh_entries();
        self.rebuild_keep_selection();
    }

    pub fn set_bars(&mut self, bars: Bars) {
        self.bars = bars;
        self.refresh_entries();
        self.rebuild_keep_selection();
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
        self.rebuild();
    }

    pub fn step_scope(&mut self, by: isize) {
        self.set_scope(self.scope.step(self.scopes(), by));
    }

    /// Whether this daemon hides the menu bar and Dock (not with `--keep-bars`). Without it the
    /// System scope would only show toggles that do nothing.
    pub fn set_manage_bars(&mut self, on: bool) {
        self.manage_bars = on;
        if !self.scopes().contains(&self.scope) {
            self.scope = Scope::All;
        }
        self.refresh_entries();
        self.rebuild();
    }

    pub fn scopes(&self) -> &'static [Scope] {
        if self.manage_bars { &Scope::ALL } else { &Scope::ALL[..3] }
    }

    /// Back to the top of the list after it changed shape, so the first row (now selected) shows.
    pub fn scroll_to_top(tx: &mut Tx) {
        tx.scroll_to_instant("results", 0.0, 0.0);
    }

    fn rebuild_keep_selection(&mut self) {
        if !self.moved {
            self.rebuild();
            return;
        }
        // Two windows can share a title, so remember which of the look-alikes was picked.
        let same = |p: &Palette, i: usize, title: &str, context: &str| {
            matches!(&p.rows[i], Row::Item(h) if p.entries[h.entry].title == title && p.entries[h.entry].context == context)
        };
        let keep = self.selected().map(|e| (e.title.clone(), e.context.clone())).zip(self.sel).map(|((title, context), sel)| {
            let nth = (0..sel).filter(|&i| same(self, i, &title, &context)).count();
            (title, context, nth)
        });
        self.rebuild();
        if let Some((title, context, nth)) = keep
            && let Some(i) = (0..self.rows.len()).filter(|&i| same(self, i, &title, &context)).nth(nth)
        {
            self.sel = Some(i);
            self.moved = true;
        }
    }

    /// Gather menus, extras and the bar toggles into the one list the matcher ranks. Runs when
    /// the data changes, not on every keystroke.
    fn refresh_entries(&mut self) {
        self.entries.clear();
        // The app's own menus first; the Apple menu is the same in every app, so it goes last.
        let (apple, app): (Vec<_>, Vec<_>) = self.menus.iter().cloned().partition(|e| e.group == APPLE_MENU);
        self.entries.extend(app);
        self.entries.extend(apple);
        self.entries.extend(self.extras.iter().cloned());
        if self.manage_bars {
            self.entries.extend(system_entries(self.bars.menu_hidden, self.bars.dock_hidden));
        }
    }

    /// Recompute the listed rows from the entries, scope and query.
    pub fn rebuild(&mut self) {
        self.rows_gen += 1;
        let candidates: Vec<usize> = (0..self.entries.len()).filter(|&i| self.scope.admits(self.entries[i].kind)).collect();
        let query = self.query.text.trim().to_owned();
        let hits = rank(&self.entries, &candidates, &query);
        self.rows.clear();
        if query.is_empty() {
            // Browsing: one heading per top-level menu, then the extras, then the bar toggles.
            let mut i = 0;
            while i < hits.len() && self.rows.len() < MAX_ROWS {
                let group = self.entries[hits[i].entry].group.clone();
                let end = hits[i..].iter().position(|h| self.entries[h.entry].group != group).map_or(hits.len(), |n| i + n);
                let title = match self.entries[hits[i].entry].kind {
                    Kind::Extra => "Menu bar extras".to_owned(),
                    _ => group,
                };
                self.rows.push(Row::Header { title });
                self.rows.extend(hits[i..end].iter().cloned().map(Row::Item));
                i = end;
            }
        } else {
            self.rows.extend(hits.into_iter().take(MAX_ROWS).map(Row::Item));
        }
        // Start on the first item that can run; a disabled exact match stays visible above it.
        let item = |r: &Row, enabled_only: bool| matches!(r, Row::Item(h) if !enabled_only || self.entries[h.entry].enabled);
        self.sel = self.rows.iter().position(|r| item(r, true)).or_else(|| self.rows.iter().position(|r| item(r, false)));
        self.moved = false;
    }

    pub fn selected(&self) -> Option<&Entry> {
        match self.rows.get(self.sel?)? {
            Row::Item(h) => self.entries.get(h.entry),
            Row::Header { .. } => None,
        }
    }

    pub fn item_count(&self) -> usize {
        self.rows.iter().filter(|r| matches!(r, Row::Item(_))).count()
    }

    /// Whether the list is browsing (grouped under headings) rather than ranking a query.
    pub fn browsing(&self) -> bool {
        self.query.text.trim().is_empty()
    }

    pub fn row_key(i: usize) -> String {
        format!("row-{i}")
    }

    /// Move the selection by `by` items, skipping headings, clamped at the ends.
    pub fn move_by(&mut self, by: isize, tx: &mut Tx) {
        let items: Vec<usize> = (0..self.rows.len()).filter(|&i| matches!(self.rows[i], Row::Item(_))).collect();
        if items.is_empty() {
            return;
        }
        let at = self.sel.and_then(|s| items.iter().position(|&i| i == s)).unwrap_or(0) as isize;
        let next = (at + by).clamp(0, items.len() as isize - 1) as usize;
        self.sel = Some(items[next]);
        self.moved = true;
        // Reveal the heading above the first item too.
        let reveal = if next == 0 { 0 } else { items[next] };
        tx.scroll_into_view_in("results", Palette::row_key(reveal));
    }

    /// Keys the query field doesn't use itself. Returns whether the key was handled.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let m = ev.mods;
        if m.cmd && let Some(scope) = self.scope_digit(&ev.key) {
            self.set_scope(scope);
            Self::scroll_to_top(tx);
            return true;
        }
        let text = match &ev.key {
            Key::Text(t) => Some(t.as_str()),
            _ => None,
        };
        match (&ev.key, text) {
            (Key::Down, _) => self.move_by(1, tx),
            (Key::Up, _) => self.move_by(-1, tx),
            (Key::PageDown, _) => self.move_by(PAGE, tx),
            (Key::PageUp, _) => self.move_by(-PAGE, tx),
            (_, Some("n" | "j")) if m.ctrl => self.move_by(1, tx),
            (_, Some("p" | "k")) if m.ctrl => self.move_by(-1, tx),
            (_, Some("d")) if m.ctrl => self.move_by(PAGE, tx),
            (_, Some("u")) if m.ctrl => self.move_by(-PAGE, tx),
            (Key::Tab, _) => {
                self.step_scope(if m.shift { -1 } else { 1 });
                Self::scroll_to_top(tx);
            }
            (Key::Escape, _) => {
                if self.query.text.is_empty() {
                    self.dismiss();
                } else {
                    self.query.clear();
                    self.rebuild();
                    Self::scroll_to_top(tx);
                }
            }
            _ => return false,
        }
        true
    }

    fn scope_digit(&self, key: &Key) -> Option<Scope> {
        let c = match key {
            Key::Command(c) => *c,
            Key::Text(t) => t.chars().next()?,
            _ => return None,
        };
        let d = c.to_digit(10)? as usize;
        let scopes = self.scopes();
        (1..=scopes.len()).contains(&d).then(|| scopes[d - 1])
    }

    /// The panel is asking for Accessibility instead of listing anything.
    pub fn asks_for_access(&self) -> bool {
        self.load == Load::NoAccess && self.browsing() && self.scope != Scope::System
    }

    pub fn run_selected(&mut self) {
        if self.asks_for_access() {
            self.dismiss();
            if let Some(exec) = &self.exec {
                exec(Action::OpenAccessibility);
            }
            return;
        }
        if let Some(i) = self.sel {
            self.run_row(i);
        }
    }

    pub fn run_row(&mut self, row: usize) {
        let Some(Row::Item(hit)) = self.rows.get(row) else { return };
        let Some(entry) = self.entries.get(hit.entry) else { return };
        if !entry.enabled {
            return;
        }
        self.sel = Some(row);
        self.last_run = Some(entry.title.clone());
        let action = entry.action.clone();
        self.dismiss();
        if let Some(exec) = &self.exec {
            exec(action);
        }
    }

    pub fn dismiss(&mut self) {
        if let Some(me) = &self.me {
            me.hide();
        }
    }
}
