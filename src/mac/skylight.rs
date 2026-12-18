//! Private SkyLight calls, loaded at runtime: hiding the menu bar and finding the frontmost
//! process.

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use super::cf::{Pid, dlopen, dlsym};

type MainConnection = unsafe extern "C" fn() -> i32;
type SetMenuBarVisibility = unsafe extern "C" fn(i32, i32, bool);
type SetMenuBarInset = unsafe extern "C" fn(i32, f64, f64, f32);
type GetConnectionForPsn = unsafe extern "C" fn(i32, *mut Psn, *mut i32);
type ConnectionGetPid = unsafe extern "C" fn(i32, *mut Pid);
type GetFrontProcess = unsafe extern "C" fn(*mut Psn);

#[repr(C)]
#[derive(Default)]
struct Psn {
    high: u32,
    low: u32,
}

struct SkyLight {
    conn: MainConnection,
    vis: SetMenuBarVisibility,
    inset: SetMenuBarInset,
    cid_for_psn: Option<GetConnectionForPsn>,
    conn_pid: Option<ConnectionGetPid>,
    front: Option<GetFrontProcess>,
}

fn sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Option<T> {
    // SAFETY: handle came from dlopen; the symbol's C signature matches T.
    let p = unsafe { dlsym(handle, name.as_ptr()) };
    // SAFETY: T is a function pointer type the size of a pointer.
    (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
}

fn skylight() -> Option<&'static SkyLight> {
    static SL: OnceLock<Option<SkyLight>> = OnceLock::new();
    SL.get_or_init(|| {
        let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
        // SAFETY: a constant, NUL-terminated framework path. RTLD_LAZY = 1.
        let h = unsafe { dlopen(path.as_ptr(), 1) };
        if h.is_null() {
            eprintln!("sketchy-cp: SkyLight unavailable");
            return None;
        }
        Some(SkyLight {
            conn: sym(h, c"SLSMainConnectionID")?,
            vis: sym(h, c"SLSSetMenuBarVisibilityOverrideOnDisplay")?,
            inset: sym(h, c"SLSSetMenuBarInsetAndAlpha")?,
            cid_for_psn: sym(h, c"SLSGetConnectionIDForPSN"),
            conn_pid: sym(h, c"SLSConnectionGetPID"),
            front: sym(h, c"_SLPSGetFrontProcess"),
        })
    })
    .as_ref()
}

/// Hide or show the menu bar for this login session.
pub fn apply_menu_bar(hide: bool) {
    let Some(sl) = skylight() else { return };
    // SAFETY: symbols resolved from SkyLight with their known C signatures.
    unsafe {
        let cid = (sl.conn)();
        if hide {
            (sl.vis)(cid, 0, true);
            (sl.inset)(cid, -200.0, 1.0, 0.0);
        } else {
            (sl.vis)(cid, 0, false);
            (sl.inset)(cid, 0.0, 1.0, 1.0);
        }
    }
}

/// The frontmost application's pid, as the window server sees it.
pub fn front_pid() -> Option<Pid> {
    let sl = skylight()?;
    let (front, cid_for_psn, conn_pid) = (sl.front?, sl.cid_for_psn?, sl.conn_pid?);
    // SAFETY: out-pointers are valid locals; signatures match the SkyLight symbols.
    unsafe {
        let mut psn = Psn::default();
        front(&raw mut psn);
        let mut cid = 0;
        cid_for_psn((sl.conn)(), &raw mut psn, &raw mut cid);
        if cid <= 0 {
            return None;
        }
        let mut pid = 0;
        conn_pid(cid, &raw mut pid);
        (pid > 0).then_some(pid)
    }
}
