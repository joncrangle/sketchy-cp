//! Headless checks of the palette: typing, ranking, keyboard movement, scopes and running.

use std::sync::{Arc, Mutex};

use rune::{Env, Key, KeyEvent, Mods, Runtime};

use crate::fixtures;
use crate::model::{Action, Bar};
use crate::palette::{Palette, Row, Scope};
use crate::view::{self, view};

fn runtime(p: Palette) -> Runtime<Palette> {
    let env = Env { system_dark: true, scale: 2.0 };
    let mut rt = Runtime::new(p, view, view::SIZE, env);
    rt.on_key = Some(view::on_key); // as the daemon wires it
    rt.frame(0.0);
    rt
}

fn settle(rt: &mut Runtime<Palette>) {
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

fn key(rt: &mut Runtime<Palette>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

fn press(rt: &mut Runtime<Palette>, k: Key) {
    key(rt, k, Mods::default());
}

fn typed(rt: &mut Runtime<Palette>, s: &str) {
    press(rt, Key::Text(s.into()));
}

fn selected_title(rt: &Runtime<Palette>) -> String {
    rt.state.selected().map(|e| e.title.clone()).unwrap_or_default()
}

/// A palette that records what it would run instead of touching the system.
fn recording() -> (Palette, Arc<Mutex<Vec<String>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut p = fixtures::palette();
    p.preview = false;
    let sink = log.clone();
    p.exec = Some(Arc::new(move |a: Action| {
        let label = match a {
            Action::Press(_) => "press".to_owned(),
            Action::PressExtra(_) => "extra".to_owned(),
            Action::Toggle(b) => format!("toggle {b:?}"),
            Action::OpenAccessibility => "settings".to_owned(),
        };
        sink.lock().unwrap().push(label);
    }));
    (p, log)
}

#[test]
fn typing_ranks_menu_items_and_enter_runs_the_top_one() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    typed(&mut rt, "go fold");
    assert_eq!(rt.state.query.text, "go fold", "keys reach the focused query field");
    assert_eq!(selected_title(&rt), "Go to Folder…");
    assert!(rt.state.rows.iter().all(|r| matches!(r, Row::Item(_))), "a query lists a flat ranking, no headings");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.last_run.as_deref(), Some("Go to Folder…"));
    assert_eq!(*log.lock().unwrap(), vec!["press"]);
}

#[test]
fn typos_are_forgiven_on_longer_words() {
    let (p, _) = recording();
    let mut rt = runtime(p);
    typed(&mut rt, "dupliate");
    assert_eq!(selected_title(&rt), "Duplicate");
}

#[test]
fn arrows_and_emacs_keys_move_over_headings() {
    let (p, _) = recording();
    let mut rt = runtime(p);
    assert_eq!(selected_title(&rt), "About Finder", "the app's own menu comes first");
    for _ in 0..4 {
        press(&mut rt, Key::Down);
    }
    // Four down from the first Finder item crosses the File heading.
    assert_eq!(selected_title(&rt), "New Finder Window");
    key(&mut rt, Key::Text("p".into()), Mods { ctrl: true, ..Mods::default() });
    assert_eq!(selected_title(&rt), "Hide Finder");
    assert_eq!(rt.state.query.text, "", "ctrl-p moved, it didn't type");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::PageUp);
    assert_eq!(selected_title(&rt), "About Finder", "clamped at the top");
}

#[test]
fn tab_cycles_scopes_and_system_toggles_the_bars() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    let scopes: Vec<Scope> = (0..4)
        .map(|_| {
            press(&mut rt, Key::Tab);
            rt.state.scope
        })
        .collect();
    assert_eq!(scopes, vec![Scope::Menus, Scope::Extras, Scope::System, Scope::All]);
    key(&mut rt, Key::Tab, Mods { shift: true, ..Mods::default() });
    assert_eq!(rt.state.scope, Scope::System);
    assert_eq!(selected_title(&rt), "Show menu bar");
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);
    assert_eq!(*log.lock().unwrap(), vec![format!("toggle {:?}", Bar::Dock)]);
}

#[test]
fn clicking_a_scope_pill_and_a_row() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    let (x, y) = rt.find("scope-extras").expect("extras pill");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.scope, Scope::Extras);
    let (x, y) = rt.find(&Palette::row_key(3)).expect("third extra");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.last_run.as_deref(), Some("Wi‑Fi"));
    assert_eq!(*log.lock().unwrap(), vec!["extra"]);
}

#[test]
fn escape_clears_then_closes_and_disabled_items_do_nothing() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    typed(&mut rt, "cut");
    let first = match &rt.state.rows[0] {
        Row::Item(h) => rt.state.entries[h.entry].title.clone(),
        Row::Header { .. } => String::new(),
    };
    assert_eq!(first, "Cut", "the disabled exact match still ranks first");
    assert_ne!(selected_title(&rt), "Cut", "but the selection starts on something that runs");
    let (x, y) = rt.find(&Palette::row_key(0)).expect("Cut row");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(log.lock().unwrap().is_empty(), "clicking disabled Cut runs nothing");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.query.text, "");
    assert_eq!(selected_title(&rt), "About Finder");
}

#[test]
fn without_accessibility_enter_opens_settings() {
    let (mut p, log) = recording();
    let bars = p.bars;
    p.begin(Some(1), Some("Finder".into()), false, bars);
    assert!(p.menus.is_empty() && p.extras.is_empty(), "nothing readable is listed");
    let mut rt = runtime(p);
    assert!(rt.find("grant").is_some());
    press(&mut rt, Key::Enter);
    assert_eq!(*log.lock().unwrap(), vec!["settings"]);
}

#[test]
fn a_late_menu_read_for_another_app_is_dropped() {
    let (mut p, _) = recording();
    let bars = p.bars;
    let old = p.begin(Some(1), Some("Finder".into()), true, bars);
    p.begin(Some(2), Some("WezTerm".into()), true, bars);
    p.set_menus(old, 1, fixtures::finder_menus());
    assert!(p.menus.is_empty());
}

#[test]
fn a_big_menu_tree_scrolls_the_selection_into_view() {
    let (mut p, _) = recording();
    let menus: Vec<crate::model::Entry> = (0..2000)
        .map(|i| {
            let path = vec![format!("Menu {}", i / 40)];
            crate::model::Entry::menu(&path, format!("Item {i}"), Action::Press(None))
        })
        .collect();
    let bars = p.bars;
    let g = p.begin(Some(7), Some("Big".into()), true, bars);
    p.set_menus(g, 7, menus);
    let mut rt = runtime(p);
    assert!(rt.state.rows.len() > 2000, "every item is listed, with its headings");
    for _ in 0..120 {
        press(&mut rt, Key::Down);
    }
    assert_eq!(selected_title(&rt), "Item 120");
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let sel = rt.state.sel.unwrap();
    let (_, y) = rt.find(&Palette::row_key(sel)).expect("the selected row is built and on screen");
    assert!(y > 56.0 && y < view::SIZE.1 - 32.0, "inside the list viewport, got y = {y}");
}

fn big(n: usize) -> Palette {
    let (mut p, _) = recording();
    let menus: Vec<crate::model::Entry> = (0..n)
        .map(|i| crate::model::Entry::menu(&[format!("Menu {}", i / 40)], format!("Item {i}"), Action::Press(None)))
        .collect();
    let bars = p.bars;
    let g = p.begin(Some(7), Some("Big".into()), true, bars);
    p.set_menus(g, 7, menus);
    p
}

#[test]
fn typing_after_scrolling_brings_the_top_hit_back_into_view() {
    let mut rt = runtime(big(2000));
    for _ in 0..120 {
        press(&mut rt, Key::Down);
    }
    typed(&mut rt, "item 7");
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.sel, Some(0));
    assert!(rt.find(&Palette::row_key(0)).is_some(), "the selected top hit is on screen");
}

#[test]
fn a_late_extras_read_is_dropped() {
    let (mut p, _) = recording();
    let bars = p.bars;
    let old = p.begin(Some(1), Some("Finder".into()), true, bars);
    p.begin(Some(1), Some("Finder".into()), true, bars);
    p.extras.clear();
    p.set_extras(old, fixtures::extras());
    assert!(p.extras.is_empty());
}

#[test]
fn keep_bars_hides_the_system_scope() {
    let (mut p, _) = recording();
    p.set_manage_bars(false);
    let mut rt = runtime(p);
    assert!(rt.state.entries.iter().all(|e| e.kind != crate::model::Kind::System));
    assert!(rt.find("scope-system").is_none());
    let scopes: Vec<Scope> = (0..3)
        .map(|_| {
            press(&mut rt, Key::Tab);
            rt.state.scope
        })
        .collect();
    assert_eq!(scopes, vec![Scope::Menus, Scope::Extras, Scope::All]);
}

#[test]
fn moving_the_selection_doesnt_shift_row_text() {
    let (p, _) = recording();
    let mut rt = runtime(p);
    // Finder's four items and the first two under File (row 5 is its heading), all with
    // shortcuts but one and all on screen without scrolling.
    let rows = [1, 2, 3, 4, 6, 7];
    let rest: Vec<_> = rows.iter().map(|i| rt.find(&format!("title-{i}")).unwrap()).collect();
    for k in std::iter::repeat_n(Key::Down, 5).chain(std::iter::repeat_n(Key::Up, 5)) {
        rt.key(KeyEvent { key: k.clone(), mods: Mods::default() });
        for f in 0..20 {
            rt.frame(1.0 / 120.0);
            let now: Vec<_> = rows.iter().map(|i| rt.find(&format!("title-{i}")).unwrap()).collect();
            assert_eq!(now, rest, "after {k:?}, frame {f}");
        }
    }
}

#[test]
fn a_late_read_keeps_the_picked_one_of_two_same_named_windows() {
    let (mut p, _) = recording();
    let bars = p.bars;
    let windows = || (0..3).map(|_| crate::model::Entry::menu(&["Window".to_owned()], "Untitled", Action::Press(None))).collect::<Vec<_>>();
    let g = p.begin(Some(7), Some("Editor".into()), true, bars);
    p.set_menus(g, 7, windows());
    let mut rt = runtime(p);
    press(&mut rt, Key::Down);
    let picked = rt.state.sel;
    rt.state.set_menus(g, 7, windows());
    assert_eq!(rt.state.sel, picked);
}

#[test]
fn the_pill_steps_the_scope_and_runs_the_selection() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    for key in ["next-scope", "run"] {
        let (x, y) = rt.find(key).expect(key);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
    }
    assert_eq!(rt.state.scope, Scope::Menus);
    assert_eq!(*log.lock().unwrap(), vec!["press"], "the click reached the pill, not the row under it");
}

#[test]
fn the_last_row_stops_clear_of_the_pill() {
    let mut rt = runtime(big(200));
    for _ in 0..30 {
        press(&mut rt, Key::PageDown);
    }
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    let last = rt.state.sel.unwrap();
    assert_eq!(last, rt.state.rows.len() - 1);
    let (_, y) = rt.find(&Palette::row_key(last)).expect("last row on screen");
    assert!(y < view::SIZE.1 - 42.0, "got y = {y}");
}

#[test]
fn clicking_the_badge_doesnt_run_the_row_under_it() {
    let (p, log) = recording();
    let mut rt = runtime(p);
    let (x, y) = rt.find("app").expect("badge");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(log.lock().unwrap().is_empty());
}

#[test]
fn tab_and_typing_work_wherever_was_clicked() {
    let spots = [("badge", 27.0, 455.0), ("pill edge", 763.0 - 6.0, 455.0), ("heading", 300.0, 76.0), ("header gap", 400.0, 5.0)];
    for (name, x, y) in spots {
        let mut rt = runtime(recording().0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        press(&mut rt, Key::Tab);
        assert_eq!(rt.state.scope, Scope::Menus, "tab after clicking the {name}");
        press(&mut rt, Key::Tab);
        assert_eq!(rt.state.scope, Scope::Extras, "one step per tab");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        for ch in ["w", "i", "x"] {
            typed(&mut rt, ch);
        }
        press(&mut rt, Key::Backspace);
        assert_eq!(rt.state.query.text, "wi", "typing after clicking the {name}");
        assert_eq!(selected_title(&rt), "Wi‑Fi");
    }
}
