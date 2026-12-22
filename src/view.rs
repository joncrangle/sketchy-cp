//! The floating panel in Catppuccin Mocha: Inter text, colored icon tiles and a floating action
//! pill. App glyphs come from sketchybar-app-font.

use rune::{Color, Cx, El, GrowthSpec, ScrollSpec, Span, Tx, col, el, row, spacer, text, text_input};

use crate::model::{APPLE_MENU, Action, Bar, Entry, Kind};
use crate::palette::{Load, Palette, Row, Scope};
use crate::theme::*;

pub const SIZE: (f32, f32) = (770.0, 480.0);
/// Margin around the panel in previews, where a stand-in desktop shows through.
pub const PREVIEW_PAD: f32 = 36.0;
pub const RADIUS: f32 = 26.0;
const ROW_H: f32 = 38.0;
const PILL_H: f32 = 34.0;
/// How far the bottom fade reaches, and the room left so rows stop clear of the pill.
const FOOT: f32 = 52.0;

const SEARCH: &str = "\u{f002}"; // nf-fa-search
const CHECK: &str = "\u{f00c}"; // nf-fa-check
const MENU_BAR: &str = "\u{f035c}"; // nf-md-menu
const DOCK: &str = "\u{f10a9}"; // nf-md-dock_bottom
const BOTH: &str = "\u{f0379}"; // nf-md-monitor
const LOCK: &str = "\u{f033e}"; // nf-md-lock
const APPLE: &str = "\u{f0035}"; // nf-md-apple

/// Window-wide fallback for keys nothing focused took. A click on an empty part of the panel
/// leaves nothing focused, so typing goes to the query field from here and focuses it again.
pub fn on_key(s: &mut Palette, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    if matches!(ev.key, Key::Enter) {
        s.run_selected();
        return true;
    }
    if s.key(ev, tx) {
        return true;
    }
    let types = matches!(ev.key, Key::Text(_) | Key::Backspace) && !ev.mods.cmd && !ev.mods.ctrl;
    if !types || tx.text_focused() {
        return false;
    }
    match &ev.key {
        Key::Text(t) => s.query.insert(t),
        _ => {
            s.query.key(ev, None);
        }
    }
    s.rebuild();
    Palette::scroll_to_top(tx);
    tx.focus("query", false);
    true
}

pub fn view(s: &Palette, _: &mut Cx<Palette>) -> El {
    let panel = col()
        .key("panel")
        .w_full()
        .h_full()
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .fill(c(BASE))
        .border(1.0, c(EDGE))
        .child(header(s))
        .child(body(s))
        .child(el().pin(Some(1.0), None, Some(1.0), Some(1.0)).h(FOOT + 8.0).gradient(ca(BASE, 0.0), c(BASE)))
        .child(app_badge(s))
        .child(actions(s));
    if !s.preview {
        return panel;
    }
    // A stand-in desktop for headless snapshots: the real panel floats over whatever is on screen.
    col()
        .w_full()
        .h_full()
        .padding(PREVIEW_PAD)
        .fill(c(CRUST))
        .child(panel.shadow(18.0, 48.0, Color::BLACK.alpha(0.55)))
}

fn header(s: &Palette) -> El {
    let placeholder = match (s.scope, s.app_name.is_empty()) {
        (Scope::Extras, _) => "Search menu bar extras...".to_owned(),
        (Scope::System, _) => "Menu bar and Dock...".to_owned(),
        (_, false) => format!("Search {} menus...", s.app_name),
        (_, true) => "Search menus...".to_owned(),
    };
    let field = text_input(&s.query, QUERY)
        .key("query")
        .label("Search")
        .single_line()
        .grow(1.0)
        .color(c(TEXT))
        .caret(c(TEXT), ca(BLUE, 0.30))
        .placeholder(placeholder, c(PLACEHOLDER))
        .on_edit(|s: &mut Palette| &mut s.query)
        .on_input_change(|s: &mut Palette, tx: &mut Tx| {
            s.rebuild();
            Palette::scroll_to_top(tx);
        })
        .on_input_key(|s: &mut Palette, ev, tx: &mut Tx| s.key(ev, tx))
        .on_submit(|s: &mut Palette, _: &mut Tx| s.run_selected());
    let mut scopes = row().gap(2.0);
    for &scope in s.scopes() {
        let on = s.scope == scope;
        scopes = scopes.child(
            row()
                .key(format!("scope-{}", scope.label().to_lowercase()))
                .role("tab")
                .label(scope.label())
                .checked(on)
                .h(26.0)
                .px(10.0)
                .radius(8.0)
                .center_y()
                .fill(if on { c(SELECTED) } else { Color::TRANSPARENT })
                .hover(if on { c(SELECTED) } else { c(HOVERED) })
                .child(text(scope.label()).font(SMALL_BOLD).color(if on { c(TEXT) } else { c(PLACEHOLDER) }))
                .on_press(move |s: &mut Palette, tx: &mut Tx| {
                    s.set_scope(scope);
                    Palette::scroll_to_top(tx);
                    tx.focus("query", false);
                }),
        );
    }
    row().key("header").h(60.0).pl(20.0).pr(16.0).gap(14.0).center_y().window_drag().child(field).child(scopes)
}

fn body(s: &Palette) -> El {
    if let Some(notice) = notice(s) {
        return notice;
    }
    // Only the rows on screen are built, so browsing a big app's whole menu tree stays cheap.
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows_version(s.rows_gen).virtual_rows(
        s.rows.len(),
        ROW_H,
        |_: &Palette, i| Palette::row_key(i).into(),
        |s: &Palette, i| match &s.rows[i] {
            Row::Header { title } => heading(i, title),
            Row::Item(hit) => item(s, i, &s.entries[hit.entry], &hit.title_marks, &hit.context_marks),
        },
    );
    col().key("results").w_full().grow(1.0).px(8.0).pt(4.0).pb(FOOT).scroll(ScrollSpec::default()).scroll_margin(FOOT).child(rows)
}

/// Full-panel messages: no permission, nothing found, still reading.
fn notice(s: &Palette) -> Option<El> {
    let message = |icon: &str, title: String, detail: &str, tint: u32| {
        col()
            .key("notice")
            .w_full()
            .grow(1.0)
            .center()
            .gap(10.0)
            .child(text(icon).font(glyph(28.0)).color(c(tint)))
            .child(text(title).font(ROW_BOLD).color(c(TEXT)))
            .child(text(detail).font(SMALL).color(c(MUTED)))
    };
    if s.asks_for_access() {
        let open = row()
            .key("grant")
            .role("button")
            .label("Open Accessibility settings")
            .focusable(true)
            .h(30.0)
            .px(14.0)
            .radius(8.0)
            .center_y()
            .fill(c(SELECTED))
            .hover(c(SURFACE0))
            .border(1.0, c(CAP_EDGE))
            .child(text("Open Privacy & Security").font(SMALL_BOLD).color(c(TEXT)))
            .on_press(|s: &mut Palette, _: &mut Tx| s.run_selected());
        let m = message(
            LOCK,
            "sketchy-cp can't read menus yet".to_owned(),
            if s.manage_bars {
                "Allow it under Accessibility, then open the palette again. Tab to System still works."
            } else {
                "Allow it under Accessibility, then open the palette again."
            },
            PEACH,
        );
        return Some(m.child(el().h(4.0)).child(open));
    }
    if s.item_count() > 0 {
        return None;
    }
    let q = s.query.text.trim();
    Some(if !q.is_empty() {
        message(SEARCH, format!("No matches for “{q}”"), "Tab changes the scope", OVERLAY0)
    } else if s.load == Load::Loading && matches!(s.scope, Scope::All | Scope::Menus) {
        message(MENU_BAR, format!("Reading {}’s menus…", s.app_name), "", BLUE)
    } else {
        message(SEARCH, "Nothing here".to_owned(), "", OVERLAY0)
    })
}

fn heading(i: usize, title: &str) -> El {
    row().key(Palette::row_key(i)).w_full().h(24.0).px(8.0).center_y().child(text(title).font(LABEL).color(c(MUTED)))
}

fn item(s: &Palette, i: usize, e: &Entry, title_marks: &[(usize, usize)], context_marks: &[(usize, usize)]) -> El {
    let on = s.sel == Some(i);
    let dim = !e.enabled;
    let title_color = if dim { c(OVERLAY0) } else { c(TEXT) };
    let mark = |(a, b): &(usize, usize), color: u32| Span::new(*a, *b).color(c(color));
    let title = text(e.title.as_str())
        .key(format!("title-{i}"))
        .font(ROW)
        .color(title_color)
        .single_line()
        .truncate()
        .shrink()
        .spans(title_marks.iter().map(|m| mark(m, BLUE)).collect::<Vec<_>>());
    // Under a heading the top-level menu is already said; show only the submenus below it.
    let (context, context_marks): (&str, &[(usize, usize)]) = if s.browsing() && e.kind == Kind::Menu {
        (e.context.strip_prefix(e.group.as_str()).map(|c| c.trim_start_matches(crate::model::CRUMB)).unwrap_or(&e.context), &[])
    } else {
        (e.context.as_str(), context_marks)
    };
    // An app's only status item is usually named after the app; say it once.
    let context = (!context.is_empty() && context != e.title).then(|| {
        text(context)
            .font(SMALL)
            .color(if dim { c(OVERLAY0) } else { c(MUTED) })
            .single_line()
            .truncate()
            .shrink()
            .spans(context_marks.iter().map(|m| mark(m, BLUE)).collect::<Vec<_>>())
    });
    let r = row()
        .key(Palette::row_key(i))
        .role("option")
        .label(e.title.as_str())
        .checked(on)
        .w_full()
        .h(ROW_H)
        .px(8.0)
        .gap(10.0)
        .radius(10.0)
        .center_y()
        .fill(if on { c(SELECTED) } else { Color::TRANSPARENT })
        .hover(if on { c(SELECTED) } else { c(HOVERED) })
        .on_press(move |s: &mut Palette, tx: &mut Tx| {
            s.run_row(i);
            tx.focus("query", false);
        });
    r.child(row().w(24.0).child(icon(s, e, dim)))
        .child(title)
        .children(context)
        .child(spacer())
        .children(e.checked.then(|| text(CHECK).font(glyph(12.0)).color(c(GREEN))))
        .children(e.shortcut.as_ref().map(|k| text(k.caps().concat()).font(SMALL).color(if dim { c(OVERLAY0) } else { c(MUTED) }).single_line()))
}

/// An app's glyph, nudged right: the font's advance is wider than its ink, all of it on the right.
fn app_mark(s: &Palette, name: &str, size: f32, color: u32) -> El {
    row().pl(size * 0.46).child(text(s.icons.glyph(name)).font(app_glyph(size)).color(c(color)).single_line())
}

/// A colored tile with a dark glyph.
fn icon(s: &Palette, e: &Entry, dim: bool) -> El {
    let nerd = |g: &str| text(g).font(glyph(14.0)).color(c(CRUST));
    let app = |name: &str| app_mark(s, name, 14.0, CRUST);
    let (tile, mark) = match (&e.kind, &e.action) {
        (Kind::System, Action::Toggle(bar)) => {
            let g = match bar {
                Bar::MenuBar => MENU_BAR,
                Bar::Dock => DOCK,
                Bar::Both => BOTH,
            };
            (MAUVE, nerd(g))
        }
        (Kind::Extra, _) if s.icons.has(&e.context) => (PEACH, app(&e.context)),
        (Kind::Extra, _) => (PEACH, nerd(extra_glyph(&e.title))),
        (Kind::Menu, _) if e.group == APPLE_MENU => (SUBTEXT0, nerd(APPLE)),
        _ => (BLUE, app(&s.app_name)),
    };
    row().w(22.0).h(22.0).radius(6.0).center().fill(c(tile)).opacity(if dim { 0.4 } else { 1.0 }).child(mark)
}

/// Nerd Font stand-ins for the system's own status items, which sketchybar-app-font doesn't draw.
fn extra_glyph(label: &str) -> &'static str {
    let l = label.to_lowercase().replace(['\u{2011}', '-'], "");
    let table: [(&str, &str); 10] = [
        ("wifi", "\u{f05a9}"),
        ("bluetooth", "\u{f00af}"),
        ("battery", "\u{f0079}"),
        ("sound", "\u{f057e}"),
        ("volume", "\u{f057e}"),
        ("clock", "\u{f0954}"),
        ("focus", "\u{f0594}"),
        ("control center", "\u{f0493}"),
        ("display", "\u{f0379}"),
        ("keyboard", "\u{f030c}"),
    ];
    table.iter().find(|(k, _)| l.contains(k)).map_or("\u{f0a50}", |(_, g)| g)
}

/// The round badge at the bottom left: whose menus these are.
fn app_badge(s: &Palette) -> El {
    let mark = if s.app_name.is_empty() || !s.icons.has(&s.app_name) {
        text(SEARCH).font(glyph(13.0)).color(c(TEXT))
    } else {
        app_mark(s, &s.app_name, 16.0, TEXT)
    };
    row()
        .key("app")
        // A click here never lands on the row underneath.
        .on_press(|_: &mut Palette, tx: &mut Tx| tx.focus("query", false))
        .pin(Some(10.0), None, None, Some(8.0))
        .size(PILL_H, PILL_H)
        .radius(PILL_H / 2.0)
        .center()
        .fill(c(PILL))
        .border(1.0, c(PILL_EDGE))
        .child(mark)
}

/// The floating pill at the bottom right: what Enter and Tab do. Both halves can be clicked.
fn actions(s: &Palette) -> El {
    let cap = |key: &str| {
        row().h(18.0).min_w(20.0).px(4.0).radius(5.0).center().fill(c(CAP)).border(1.0, c(CAP_EDGE)).child(text(key).font(KEYCAP).color(c(TEXT)))
    };
    let half = |key: &str, what: &str, caps: &str| {
        row().key(key).role("button").label(what).h_full().gap(7.0).center_y().child(text(what).font(SMALL_BOLD).color(c(TEXT))).child(cap(caps))
    };
    let run = half("run", if s.asks_for_access() { "Open settings" } else { "Run" }, "↩").on_press(|s: &mut Palette, tx: &mut Tx| {
        s.run_selected();
        tx.focus("query", false);
    });
    let scope = half("next-scope", "Scope", "⇥").on_press(|s: &mut Palette, tx: &mut Tx| {
        s.step_scope(1);
        Palette::scroll_to_top(tx);
        tx.focus("query", false);
    });
    row()
        .key("footer")
        // A click here never lands on the row underneath.
        .on_press(|_: &mut Palette, tx: &mut Tx| tx.focus("query", false))
        .pin(None, None, Some(10.0), Some(8.0))
        .h(PILL_H)
        .px(12.0)
        .gap(8.0)
        .radius(PILL_H / 2.0)
        .center_y()
        .fill(c(PILL))
        .border(1.0, c(PILL_EDGE))
        .child(run)
        .child(el().w(1.0).h(12.0).fill(c(CAP_EDGE)))
        .child(scope)
}
