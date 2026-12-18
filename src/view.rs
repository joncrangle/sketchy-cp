//! The floating panel, drawn in Catppuccin Mocha to sit beside the bar's popups: crust panel,
//! mauve border, the bar's Nerd Font, app glyphs from sketchybar-app-font.

use rune::{Color, Cx, El, GrowthSpec, ScrollSpec, Span, SystemMaterial, Tx, col, el, row, spacer, text, text_input};

use crate::model::{APPLE_MENU, Action, Bar, Entry, Kind, Shortcut};
use crate::palette::{Load, Palette, Row, Scope};
use crate::theme::*;

pub const SIZE: (f32, f32) = (720.0, 470.0);
/// Margin around the panel in previews, where a stand-in desktop shows through.
pub const PREVIEW_PAD: f32 = 36.0;
const RADIUS: f32 = 12.0;
const ROW_H: f32 = 34.0;

const SEARCH: &str = "\u{f002}"; // nf-fa-search
const CHECK: &str = "\u{f00c}"; // nf-fa-check
const MENU_BAR: &str = "\u{f035c}"; // nf-md-menu
const DOCK: &str = "\u{f10a9}"; // nf-md-dock_bottom
const BOTH: &str = "\u{f0379}"; // nf-md-monitor
const LOCK: &str = "\u{f033e}"; // nf-md-lock
const APPLE: &str = "\u{f0035}"; // nf-md-apple

/// Window-wide fallback for keys nothing focused took, so the palette stays drivable if the
/// query field ever loses focus.
pub fn on_key(s: &mut Palette, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if matches!(ev.key, rune::Key::Enter) {
        s.run_selected();
        return true;
    }
    s.key(ev, tx)
}

pub fn view(s: &Palette, _: &mut Cx<Palette>) -> El {
    let panel = col()
        .key("panel")
        .w_full()
        .h_full()
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .system_material(SystemMaterial::Popover)
        .fill(ca(CRUST, 0.90))
        .border(1.5, ca(MAUVE, 0.85))
        .child(header(s))
        .child(el().h(1.0).w_full().fill(c(SURFACE0)))
        .child(body(s))
        .child(footer(s));
    if !s.preview {
        return panel;
    }
    // A stand-in desktop for headless snapshots: the real panel floats over whatever is on screen.
    col()
        .w_full()
        .h_full()
        .padding(PREVIEW_PAD)
        .fill(c(BASE))
        .child(panel.shadow(18.0, 48.0, Color::BLACK.alpha(0.55)))
}

fn header(s: &Palette) -> El {
    let glyph = if s.app_name.is_empty() || !s.icons.has(&s.app_name) {
        text(SEARCH).font(GLYPH).color(c(MAUVE))
    } else {
        text(s.icons.glyph(&s.app_name)).font(app_glyph(18.0)).color(c(MAUVE))
    };
    let placeholder = match (s.scope, s.app_name.is_empty()) {
        (Scope::Extras, _) => "Search menu bar extras".to_owned(),
        (Scope::System, _) => "Menu bar and Dock".to_owned(),
        (_, false) => format!("Search {} menus", s.app_name),
        (_, true) => "Search menus".to_owned(),
    };
    let field = text_input(&s.query, QUERY)
        .key("query")
        .label("Search")
        .single_line()
        .grow(1.0)
        .color(c(TEXT))
        .caret(c(ROSEWATER), ca(MAUVE, 0.30))
        .placeholder(placeholder, c(OVERLAY0))
        .on_edit(|s: &mut Palette| &mut s.query)
        .on_input_change(|s: &mut Palette, tx: &mut Tx| {
            s.rebuild();
            Palette::scroll_to_top(tx);
        })
        .on_input_key(|s: &mut Palette, ev, tx: &mut Tx| s.key(ev, tx))
        .on_submit(|s: &mut Palette, _: &mut Tx| s.run_selected());
    let mut scopes = row().gap(2.0).padding(3.0).radius(8.0).fill(ca(MANTLE, 0.9)).border(1.0, c(SURFACE0));
    for &scope in s.scopes() {
        let on = s.scope == scope;
        scopes = scopes.child(
            row()
                .key(format!("scope-{}", scope.label().to_lowercase()))
                .role("tab")
                .label(scope.label())
                .checked(on)
                .h(22.0)
                .px(9.0)
                .radius(6.0)
                .center_y()
                .fill(if on { ca(MAUVE, 0.18) } else { Color::TRANSPARENT })
                .hover(if on { ca(MAUVE, 0.22) } else { ca(SURFACE0, 0.8) })
                .child(text(scope.label()).font(if on { SMALL_BOLD } else { SMALL }).color(if on { c(MAUVE) } else { c(OVERLAY1) }))
                .on_press(move |s: &mut Palette, tx: &mut Tx| {
                    s.set_scope(scope);
                    Palette::scroll_to_top(tx);
                    tx.focus("query", false);
                }),
        );
    }
    row().key("header").h(56.0).px(18.0).gap(14.0).center_y().window_drag().child(glyph).child(field).child(scopes)
}

fn body(s: &Palette) -> El {
    if let Some(notice) = notice(s) {
        return notice;
    }
    // Only the rows on screen are built, so browsing a big app's whole menu tree stays cheap.
    let rows = col().key("rows").w_full().gap(1.0).growth(GrowthSpec::default()).virtual_rows_version(s.rows_gen).virtual_rows(
        s.rows.len(),
        ROW_H,
        |_: &Palette, i| Palette::row_key(i).into(),
        |s: &Palette, i| match &s.rows[i] {
            Row::Header { title, count } => heading(i, title, *count),
            Row::Item(hit) => item(s, i, &s.entries[hit.entry], &hit.title_marks, &hit.context_marks),
        },
    );
    col().key("results").w_full().grow(1.0).px(8.0).py(6.0).scroll(ScrollSpec::default()).scroll_edge_fade(20.0).scroll_margin(6.0).child(rows)
}

/// Full-panel messages: no permission, nothing found, still reading.
fn notice(s: &Palette) -> Option<El> {
    let message = |glyph: &str, title: String, detail: &str, tint: u32| {
        col()
            .key("notice")
            .w_full()
            .grow(1.0)
            .center()
            .gap(10.0)
            .child(text(glyph).font(style(28.0, 400.0)).color(c(tint)))
            .child(text(title).font(ROW_BOLD).color(c(TEXT)))
            .child(text(detail).font(SMALL).color(c(OVERLAY1)))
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
            .fill(ca(MAUVE, 0.18))
            .hover(ca(MAUVE, 0.28))
            .border(1.0, ca(MAUVE, 0.6))
            .child(text("Open Privacy & Security").font(SMALL_BOLD).color(c(MAUVE)))
            .on_press(|s: &mut Palette, _: &mut Tx| s.run_selected());
        let m = message(
            LOCK,
            "sketchy-cp can't read menus yet".to_owned(),
            "Allow it under Accessibility, then open the palette again. Tab to System still works.",
            PEACH,
        );
        return Some(m.child(el().h(4.0)).child(open));
    }
    if s.item_count() > 0 {
        return None;
    }
    let q = s.query.text.trim();
    Some(if !q.is_empty() {
        message(SEARCH, format!("No matches for “{q}”"), "Tab changes scope: All, Menus, Extras, System", OVERLAY0)
    } else if s.load == Load::Loading && s.scope == Scope::Menus {
        message(MENU_BAR, format!("Reading {}’s menus…", s.app_name), "", BLUE)
    } else {
        message(SEARCH, "Nothing here".to_owned(), "", OVERLAY0)
    })
}

fn heading(i: usize, title: &str, count: usize) -> El {
    row()
        .key(Palette::row_key(i))
        .w_full()
        .h(26.0)
        .px(10.0)
        .pt(6.0)
        .center_y()
        .gap(8.0)
        .child(text(title.to_uppercase()).font(LABEL).color(c(OVERLAY1)))
        .child(el().h(1.0).grow(1.0).fill(ca(SURFACE0, 0.8)))
        .child(text(count.to_string()).font(LABEL).color(c(SURFACE2)))
}

fn item(s: &Palette, i: usize, e: &Entry, title_marks: &[(usize, usize)], context_marks: &[(usize, usize)]) -> El {
    let on = s.sel == Some(i);
    let dim = !e.enabled;
    let title_color = if dim { c(OVERLAY0) } else { c(TEXT) };
    let mark = |(a, b): &(usize, usize), color: u32| Span::new(*a, *b).color(c(color)).bold();
    let title = text(e.title.as_str())
        .key(format!("title-{i}"))
        .font(ROW)
        .color(title_color)
        .single_line()
        .truncate()
        .shrink()
        .spans(title_marks.iter().map(|m| mark(m, MAUVE)).collect::<Vec<_>>());
    // Under a heading the top-level menu is already said; show only the submenus below it.
    let (context, context_marks): (&str, &[(usize, usize)]) = if s.browsing() && e.kind == Kind::Menu {
        (e.context.strip_prefix(e.group.as_str()).map(|c| c.trim_start_matches(crate::model::CRUMB)).unwrap_or(&e.context), &[])
    } else {
        (e.context.as_str(), context_marks)
    };
    let context = (!context.is_empty()).then(|| {
        text(context)
            .font(SMALL)
            .color(if on { c(SUBTEXT0) } else { c(OVERLAY1) })
            .single_line()
            .truncate()
            .shrink()
            .spans(context_marks.iter().map(|m| mark(m, LAVENDER)).collect::<Vec<_>>())
    });
    let r = row()
        .key(Palette::row_key(i))
        .role("option")
        .label(e.title.as_str())
        .checked(on)
        .w_full()
        .h(ROW_H)
        .pl(10.0)
        .pr(8.0)
        .gap(10.0)
        .radius(8.0)
        .center_y()
        .fill(if on { ca(SURFACE0, 0.85) } else { Color::TRANSPARENT })
        .hover(if on { ca(SURFACE0, 0.95) } else { ca(SURFACE0, 0.45) })
        .on_press(move |s: &mut Palette, tx: &mut Tx| {
            s.run_row(i);
            tx.focus("query", false);
        });
    // The accent bar is always there (clear when not selected), so moving the selection changes
    // colors only and no row's children shift.
    r.child(el().pin(Some(0.0), Some(8.0), None, Some(8.0)).w(3.0).radius(1.5).fill(if on { c(MAUVE) } else { Color::TRANSPARENT }))
        .child(icon(s, e, on))
        .child(title)
        .children(context)
        .child(spacer())
        .children(e.checked.then(|| text(CHECK).font(SMALL).color(c(GREEN))))
        .children(e.shortcut.as_ref().map(|k| keycaps(k, on, dim)))
        .children(dim.then(|| text("disabled").font(SMALL).color(c(SURFACE2))))
}

fn icon(s: &Palette, e: &Entry, on: bool) -> El {
    let slot = row().w(22.0).h(22.0).center();
    let tint = if on { c(MAUVE) } else { c(OVERLAY2) };
    match (&e.kind, &e.action) {
        (Kind::System, Action::Toggle(bar)) => {
            let g = match bar {
                Bar::MenuBar => MENU_BAR,
                Bar::Dock => DOCK,
                Bar::Both => BOTH,
            };
            slot.child(text(g).font(GLYPH).color(if on { c(MAUVE) } else { c(BLUE) }))
        }
        (Kind::Extra, _) => {
            let tint = if on { c(MAUVE) } else { c(PEACH) };
            if s.icons.has(&e.context) {
                slot.child(text(s.icons.glyph(&e.context)).font(app_glyph(15.0)).color(tint))
            } else {
                slot.child(text(extra_glyph(&e.title)).font(GLYPH).color(tint))
            }
        }
        (Kind::Menu, _) if e.group == APPLE_MENU => slot.child(text(APPLE).font(GLYPH).color(tint).opacity(if on { 1.0 } else { 0.5 })),
        _ => slot.child(text(s.icons.glyph(&s.app_name)).font(app_glyph(15.0)).color(tint).opacity(if on { 1.0 } else { 0.5 })),
    }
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

fn keycaps(k: &Shortcut, on: bool, dim: bool) -> El {
    let mut caps = row().gap(3.0).opacity(if dim { 0.5 } else { 1.0 });
    for cap in k.caps() {
        caps = caps.child(
            row()
                .h(20.0)
                .min_w(20.0)
                .px(5.0)
                .radius(5.0)
                .center()
                .fill(if on { c(SURFACE1) } else { ca(SURFACE0, 0.9) })
                .border(1.0, if on { c(SURFACE2) } else { c(SURFACE1) })
                .child(text(cap).font(KEYCAP).color(c(SUBTEXT1))),
        );
    }
    caps
}

fn footer(s: &Palette) -> El {
    let state = |label: &str, hidden: bool| {
        row()
            .gap(6.0)
            .center_y()
            .child(el().size(7.0, 7.0).radius(3.5).fill(if hidden { c(SURFACE2) } else { c(GREEN) }))
            .child(text(format!("{label} {}", if hidden { "hidden" } else { "shown" })).font(SMALL).color(c(OVERLAY1)))
    };
    let hint = |key: &str, what: &str| {
        row().gap(5.0).center_y().child(text(key).font(SMALL_BOLD).color(c(SUBTEXT0))).child(text(what).font(SMALL).color(c(OVERLAY0)))
    };
    let count = match s.item_count() {
        0 => String::new(),
        1 => "1 result".to_owned(),
        n => format!("{n} results"),
    };
    row()
        .key("footer")
        .w_full()
        .h(32.0)
        .px(16.0)
        .gap(16.0)
        .center_y()
        .fill(ca(MANTLE, 0.85))
        .border_sides([1.0, 0.0, 0.0, 0.0], c(SURFACE0))
        .children(s.manage_bars.then(|| state("menu bar", s.bars.menu_hidden)))
        .children(s.manage_bars.then(|| state("dock", s.bars.dock_hidden)))
        .child(text(count).font(SMALL).color(c(SURFACE2)))
        .child(spacer())
        .child(hint("↑↓", "select"))
        .child(hint("↩", "run"))
        .child(hint("tab", "scope"))
        .child(hint("esc", "close"))
}
