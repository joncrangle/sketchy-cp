//! Accessibility: reading the front app's menu tree and the status-bar extras, and pressing them.

use std::collections::BTreeMap;
use std::ptr;
use std::sync::OnceLock;
use std::time::Duration;

use super::cf::{self, AX_SUCCESS, AXUIElementRef, CFTypeRef, Owned, Pid};
use crate::model::{APPLE_MENU, Shortcut};

/// Deepest submenu walked and most items kept, so a pathological app can't stall the palette.
const MAX_DEPTH: usize = 6;
const MAX_ITEMS: usize = 6000;
/// The window level status items live at (`kCGStatusWindowLevel`).
const STATUS_LAYER: i64 = 0x19;

pub struct RawMenuItem {
    pub path: Vec<String>,
    pub title: String,
    pub enabled: bool,
    pub checked: bool,
    pub shortcut: Option<Shortcut>,
    pub el: Owned,
}

pub struct RawExtra {
    pub owner: String,
    pub label: String,
    pub x: f64,
    pub el: Owned,
}

struct Attrs {
    title: Owned,
    enabled: Owned,
    children: Owned,
    menu_bar: Owned,
    extras_bar: Owned,
    description: Owned,
    position: Owned,
    press: Owned,
    cancel: Owned,
    item_batch: Owned,
}

// SAFETY: every field is an immutable CFString or CFArray.
unsafe impl Sync for Attrs {}

fn attrs() -> &'static Attrs {
    static A: OnceLock<Attrs> = OnceLock::new();
    A.get_or_init(|| {
        let names = [
            "AXTitle",
            "AXEnabled",
            "AXMenuItemCmdChar",
            "AXMenuItemCmdModifiers",
            "AXMenuItemCmdGlyph",
            "AXMenuItemMarkChar",
            "AXChildren",
        ]
        .map(cf::cfstr);
        let batch = cf::make_array(&names.iter().collect::<Vec<_>>());
        Attrs {
            title: cf::cfstr("AXTitle"),
            enabled: cf::cfstr("AXEnabled"),
            children: cf::cfstr("AXChildren"),
            menu_bar: cf::cfstr("AXMenuBar"),
            extras_bar: cf::cfstr("AXExtrasMenuBar"),
            description: cf::cfstr("AXDescription"),
            position: cf::cfstr("AXPosition"),
            press: cf::cfstr("AXPress"),
            cancel: cf::cfstr("AXCancel"),
            item_batch: batch,
        }
    })
}

fn copy_attr(el: AXUIElementRef, attr: &Owned) -> Option<Owned> {
    let mut out: CFTypeRef = ptr::null();
    // SAFETY: el is a live AX element, attr a CFString, out a valid out-pointer.
    let err = unsafe { cf::AXUIElementCopyAttributeValue(el, attr.get(), &raw mut out) };
    if err == AX_SUCCESS { Owned::take(out) } else { None }
}

fn string_attr(el: AXUIElementRef, attr: &Owned) -> Option<String> {
    copy_attr(el, attr).and_then(|v| cf::to_string(v.get())).filter(|s| !s.trim().is_empty())
}

pub fn is_trusted(prompt: bool) -> bool {
    if !prompt {
        // SAFETY: no arguments.
        return unsafe { cf::AXIsProcessTrusted() };
    }
    // SAFETY: a one-entry dictionary of CF constants, released after the call.
    unsafe {
        let keys = [cf::kAXTrustedCheckOptionPrompt];
        let values = [cf::kCFBooleanTrue];
        let dict = cf::CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const cf::kCFCopyStringDictionaryKeyCallBacks,
            &raw const cf::kCFTypeDictionaryValueCallBacks,
        );
        let Some(dict) = Owned::take(dict) else { return cf::AXIsProcessTrusted() };
        cf::AXIsProcessTrustedWithOptions(dict.get())
    }
}

fn app_element(pid: Pid) -> Option<Owned> {
    // SAFETY: creating an AX element for a pid never fails for a positive pid.
    let app = Owned::take(unsafe { cf::AXUIElementCreateApplication(pid) })?;
    // SAFETY: app is live. A hung app answers within a second or is skipped.
    unsafe { cf::AXUIElementSetMessagingTimeout(app.get(), 1.0) };
    Some(app)
}

/// The application's display name (its AXTitle).
pub fn app_name(pid: Pid) -> Option<String> {
    let app = app_element(pid)?;
    string_attr(app.get(), &attrs().title)
}

/// Every actionable item in the app's menu bar, depth first, with the menus that lead to it.
pub fn menu_items(pid: Pid) -> Vec<RawMenuItem> {
    let a = attrs();
    let mut out = Vec::new();
    let Some(app) = app_element(pid) else { return out };
    let Some(bar) = copy_attr(app.get(), &a.menu_bar) else { return out };
    let Some(tops) = copy_attr(bar.get(), &a.children) else { return out };
    for (i, top) in cf::array_items(tops.get()).into_iter().enumerate() {
        let title = if i == 0 { APPLE_MENU.into() } else { string_attr(top.get(), &a.title).unwrap_or_default() };
        if title.is_empty() {
            continue;
        }
        let Some(kids) = copy_attr(top.get(), &a.children) else { continue };
        for menu in cf::array_items(kids.get()) {
            walk_menu(menu.get(), &mut vec![title.clone()], &mut out);
        }
        if out.len() >= MAX_ITEMS {
            break;
        }
    }
    out
}

fn walk_menu(menu: AXUIElementRef, path: &mut Vec<String>, out: &mut Vec<RawMenuItem>) {
    let a = attrs();
    if path.len() > MAX_DEPTH || out.len() >= MAX_ITEMS {
        return;
    }
    let Some(items) = copy_attr(menu, &a.children) else { return };
    for item in cf::array_items(items.get()) {
        let mut values: CFTypeRef = ptr::null();
        // SAFETY: item is live, the batch is a CFArray of CFStrings, values a valid out-pointer.
        let err = unsafe { cf::AXUIElementCopyMultipleAttributeValues(item.get(), a.item_batch.get(), 0, &raw mut values) };
        let Some(values) = (err == AX_SUCCESS).then(|| Owned::take(values)).flatten() else { continue };
        let v = cf::array_borrow(values.get());
        if v.len() < 7 {
            continue;
        }
        let Some(title) = cf::to_string(v[0]).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) else { continue };
        let submenus = cf::array_items(v[6]);
        if !submenus.is_empty() {
            path.push(title);
            for sub in submenus {
                walk_menu(sub.get(), path, out);
            }
            path.pop();
            continue;
        }
        // A glyph overrides the character, which for keys like ⌫ is an unprintable control code.
        let key = cf::to_i64(v[4]).and_then(glyph_key).or_else(|| {
            cf::to_string(v[2]).filter(|k| !k.trim().is_empty() && !k.chars().any(char::is_control)).map(|k| k.to_uppercase())
        });
        let shortcut = key.map(|key| {
            let mods = cf::to_i64(v[3]).unwrap_or(0);
            Shortcut { shift: mods & 1 != 0, alt: mods & 2 != 0, ctrl: mods & 4 != 0, cmd: mods & 8 == 0, key }
        });
        let checked = cf::to_string(v[5]).is_some_and(|m| !m.trim().is_empty());
        out.push(RawMenuItem {
            path: path.clone(),
            title,
            enabled: cf::to_bool(v[1]).unwrap_or(true),
            checked,
            shortcut,
            el: item,
        });
        if out.len() >= MAX_ITEMS {
            return;
        }
    }
}

/// The key a menu shows for a non-character shortcut (Carbon's `kMenu*Glyph` codes).
fn glyph_key(code: i64) -> Option<String> {
    let s = match code {
        0x02 => "⇥",
        0x03 => "⇤",
        0x04 => "⌤",
        0x09 => "Space",
        0x0A => "⌦",
        0x0B | 0x0D => "↩",
        0x17 => "⌫",
        0x1B => "⎋",
        0x1C => "⌧",
        0x62 => "⇞",
        0x63 => "⇪",
        0x64 => "←",
        0x65 => "→",
        0x66 => "↖",
        0x68 => "↑",
        0x69 => "↘",
        0x6A => "↓",
        0x6B => "⇟",
        0x6F..=0x7A => return Some(format!("F{}", code - 0x6F + 1)),
        0x87..=0x89 => return Some(format!("F{}", code - 0x87 + 13)),
        0x8F..=0x92 => return Some(format!("F{}", code - 0x8F + 16)),
        _ => return None,
    };
    Some(s.to_owned())
}

/// Processes that own a status-item window, by pid. Needs no permission.
pub fn status_item_owners() -> BTreeMap<Pid, String> {
    let mut owners: BTreeMap<Pid, String> = BTreeMap::new();
    // SAFETY: kCGWindowListOptionAll (0) over every window; the array is released by Owned.
    let Some(list) = Owned::take(unsafe { cf::CGWindowListCopyWindowInfo(0, 0) }) else { return owners };
    for info in cf::array_borrow(list.get()) {
        // SAFETY: CGWindowList keys are framework constants.
        let (layer_key, pid_key, owner_key) = unsafe { (cf::kCGWindowLayer, cf::kCGWindowOwnerPID, cf::kCGWindowOwnerName) };
        if cf::to_i64(cf::dict_get(info, layer_key)) != Some(STATUS_LAYER) {
            continue;
        }
        let Some(pid) = cf::to_i64(cf::dict_get(info, pid_key)).filter(|&p| p > 0 && p <= i32::MAX as i64) else { continue };
        let owner = cf::to_string(cf::dict_get(info, owner_key)).unwrap_or_default();
        owners.entry(pid as Pid).or_insert(owner);
    }
    owners
}

/// Every status item in the menu bar's right side, ordered as the bar shows them.
pub fn extras() -> Vec<RawExtra> {
    let a = attrs();
    let owners = status_item_owners();
    // SAFETY: no arguments.
    let me = unsafe { cf::getpid() };
    let mut out = Vec::new();
    for (pid, owner) in owners {
        if pid == me {
            continue;
        }
        let Some(app) = app_element(pid) else { continue };
        let Some(bar) = copy_attr(app.get(), &a.extras_bar) else { continue };
        let Some(kids) = copy_attr(bar.get(), &a.children) else { continue };
        for item in cf::array_items(kids.get()) {
            let label = string_attr(item.get(), &a.title)
                .or_else(|| string_attr(item.get(), &a.description))
                .unwrap_or_else(|| owner.clone());
            let x = copy_attr(item.get(), &a.position).and_then(|p| cf::to_point(p.get())).map_or(f64::MAX, |p| p.x);
            out.push(RawExtra { owner: owner.clone(), label, x, el: item });
        }
    }
    out.sort_by(|l, r| l.x.total_cmp(&r.x));
    out
}

/// Whether the element still reports itself enabled (menus change while the palette is open).
pub fn is_enabled(el: &Owned) -> bool {
    copy_attr(el.get(), &attrs().enabled).and_then(|v| cf::to_bool(v.get())).unwrap_or(true)
}

/// The app was asked and didn't answer in time; for a press that usually means the action ran
/// and is now holding the app's main thread (a menu it opened, a modal dialog).
const AX_CANNOT_COMPLETE: i32 = -25204;

/// Press a menu item: AXPress runs it without opening the menu. The wait is kept short because
/// a press that opens a modal or a menu doesn't return until that closes.
pub fn press(el: &Owned) -> bool {
    // SAFETY: el is a live AX element; the timeout applies to calls on this element only.
    let err = unsafe {
        cf::AXUIElementSetMessagingTimeout(el.get(), 0.5);
        cf::AXUIElementPerformAction(el.get(), attrs().press.get())
    };
    err == AX_SUCCESS || err == AX_CANNOT_COMPLETE
}

/// Press a status item: cancel any open popup first (some ignore a press otherwise), then press.
pub fn press_extra(el: &Owned) -> bool {
    // SAFETY: el is a live AX element; the timeout applies to calls on this element only.
    unsafe {
        cf::AXUIElementSetMessagingTimeout(el.get(), 0.5);
        cf::AXUIElementPerformAction(el.get(), attrs().cancel.get());
    }
    std::thread::sleep(Duration::from_millis(150));
    press(el)
}
