//! The slice of CoreFoundation, ApplicationServices and CoreGraphics this tool calls, declared by
//! hand so the crate needs nothing beyond Rune and the matcher.

use std::ffi::{c_char, c_void};
use std::ptr;

pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFArrayRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type AXUIElementRef = *const c_void;
pub type AXError = i32;
pub type Pid = i32;

pub const AX_SUCCESS: AXError = 0;
const UTF8: u32 = 0x0800_0100;
const NUMBER_SINT64: CFIndex = 4;
const NUMBER_FLOAT64: CFIndex = 13;
pub const AX_VALUE_CGPOINT: u32 = 1;

#[repr(C)]
pub struct CFArrayCallBacks {
    _private: [u8; 0],
}
#[repr(C)]
pub struct CFDictionaryKeyCallBacks {
    _private: [u8; 0],
}
#[repr(C)]
pub struct CFDictionaryValueCallBacks {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct CGRect {
    origin: CGPoint,
    size: CGPoint,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFTypeArrayCallBacks: CFArrayCallBacks;
    pub static kCFCopyStringDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    pub static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
    pub static kCFBooleanTrue: CFTypeRef;

    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFArrayGetTypeID() -> CFTypeID;
    pub fn CFNumberGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetValue(b: CFTypeRef) -> bool;
    pub fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: CFIndex,
        encoding: u32,
        external: bool,
    ) -> CFStringRef;
    pub fn CFStringGetLength(s: CFStringRef) -> CFIndex;
    pub fn CFStringGetMaximumSizeForEncoding(len: CFIndex, encoding: u32) -> CFIndex;
    pub fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: CFIndex, encoding: u32) -> bool;
    pub fn CFArrayCreate(
        alloc: CFTypeRef,
        values: *const CFTypeRef,
        count: CFIndex,
        callbacks: *const CFArrayCallBacks,
    ) -> CFArrayRef;
    pub fn CFArrayGetCount(a: CFArrayRef) -> CFIndex;
    pub fn CFArrayGetValueAtIndex(a: CFArrayRef, i: CFIndex) -> CFTypeRef;
    pub fn CFDictionaryCreate(
        alloc: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: CFIndex,
        key_callbacks: *const CFDictionaryKeyCallBacks,
        value_callbacks: *const CFDictionaryValueCallBacks,
    ) -> CFDictionaryRef;
    pub fn CFDictionaryGetValue(d: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    pub fn CFNumberGetValue(n: CFNumberRef, kind: CFIndex, out: *mut c_void) -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;

    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    pub fn AXUIElementCreateApplication(pid: Pid) -> AXUIElementRef;
    pub fn AXUIElementCopyAttributeValue(el: AXUIElementRef, attr: CFStringRef, out: *mut CFTypeRef) -> AXError;
    pub fn AXUIElementCopyMultipleAttributeValues(
        el: AXUIElementRef,
        attrs: CFArrayRef,
        options: u32,
        out: *mut CFArrayRef,
    ) -> AXError;
    pub fn AXUIElementPerformAction(el: AXUIElementRef, action: CFStringRef) -> AXError;
    pub fn AXUIElementSetMessagingTimeout(el: AXUIElementRef, seconds: f32) -> AXError;
    pub fn AXValueGetTypeID() -> CFTypeID;
    pub fn AXValueGetValue(v: CFTypeRef, kind: u32, out: *mut c_void) -> bool;

    pub fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFArrayRef;
    fn CGEventCreate(source: CFTypeRef) -> CFTypeRef;
    fn CGEventGetLocation(event: CFTypeRef) -> CGPoint;
    fn CGGetDisplaysWithPoint(point: CGPoint, max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    pub static kCGWindowOwnerPID: CFStringRef;
    pub static kCGWindowOwnerName: CFStringRef;
    pub static kCGWindowLayer: CFStringRef;
}

#[link(name = "System")]
unsafe extern "C" {
    pub fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    pub fn getuid() -> u32;
    pub fn getpid() -> Pid;
    pub fn signal(sig: i32, handler: usize) -> usize;
    pub fn flock(fd: i32, op: i32) -> i32;
    pub fn confstr(name: i32, buf: *mut c_char, len: usize) -> usize;
}

/// Height in points of the display the pointer is on.
pub fn pointer_display_height() -> Option<f32> {
    // SAFETY: the event is released by Owned; out-pointers are valid locals.
    unsafe {
        let event = Owned::take(CGEventCreate(ptr::null()))?;
        let (mut id, mut count) = (0, 0);
        let err = CGGetDisplaysWithPoint(CGEventGetLocation(event.get()), 1, &raw mut id, &raw mut count);
        (err == 0 && count > 0).then(|| CGDisplayBounds(id).size.y as f32)
    }
}

/// An owned CoreFoundation object: released on drop, retained on clone. AX elements and CF
/// strings are safe to use from any thread, which is what lets menu rows carry them.
pub struct Owned(CFTypeRef);

// SAFETY: the objects held here (AXUIElement, CFString, CFArray) are immutable or internally
// synchronised CoreFoundation types documented as usable across threads.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

impl Owned {
    /// Takes ownership of a +1 reference (a Create/Copy result). Null gives `None`.
    pub fn take(cf: CFTypeRef) -> Option<Owned> {
        (!cf.is_null()).then_some(Owned(cf))
    }

    /// Retains a borrowed (+0) reference, such as an array element.
    pub fn retain(cf: CFTypeRef) -> Option<Owned> {
        if cf.is_null() {
            return None;
        }
        // SAFETY: cf is a live CF object borrowed from a container we still hold.
        unsafe { CFRetain(cf) };
        Some(Owned(cf))
    }

    pub fn get(&self) -> CFTypeRef {
        self.0
    }
}

impl Clone for Owned {
    fn clone(&self) -> Self {
        // SAFETY: self.0 is a live CF object we own a reference to.
        unsafe { CFRetain(self.0) };
        Owned(self.0)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: we own exactly one reference.
        unsafe { CFRelease(self.0) }
    }
}

impl std::fmt::Debug for Owned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CF({:p})", self.0)
    }
}

pub fn cfstr(s: &str) -> Owned {
    // SAFETY: bytes/len describe a valid UTF-8 buffer for the duration of the call.
    let cf = unsafe { CFStringCreateWithBytes(ptr::null(), s.as_ptr(), s.len() as CFIndex, UTF8, false) };
    Owned::take(cf).expect("CFStringCreateWithBytes")
}

fn type_is(cf: CFTypeRef, id: CFTypeID) -> bool {
    // SAFETY: cf is non-null and a live CF object.
    !cf.is_null() && unsafe { CFGetTypeID(cf) } == id
}

pub fn to_string(cf: CFTypeRef) -> Option<String> {
    // SAFETY: type checked before use; the buffer is sized from CoreFoundation's own bound.
    unsafe {
        if !type_is(cf, CFStringGetTypeID()) {
            return None;
        }
        let max = CFStringGetMaximumSizeForEncoding(CFStringGetLength(cf), UTF8) + 1;
        let mut buf = vec![0u8; max.max(1) as usize];
        if !CFStringGetCString(cf, buf.as_mut_ptr().cast(), max, UTF8) {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        buf.truncate(end);
        String::from_utf8(buf).ok()
    }
}

pub fn to_i64(cf: CFTypeRef) -> Option<i64> {
    // SAFETY: type checked; out is a valid i64.
    unsafe {
        if type_is(cf, CFNumberGetTypeID()) {
            let mut v = 0i64;
            return CFNumberGetValue(cf, NUMBER_SINT64, (&raw mut v).cast()).then_some(v);
        }
        if type_is(cf, CFBooleanGetTypeID()) {
            return Some(CFBooleanGetValue(cf) as i64);
        }
    }
    None
}

#[allow(dead_code)]
pub fn to_f64(cf: CFTypeRef) -> Option<f64> {
    // SAFETY: type checked; out is a valid f64.
    unsafe {
        if !type_is(cf, CFNumberGetTypeID()) {
            return None;
        }
        let mut v = 0f64;
        CFNumberGetValue(cf, NUMBER_FLOAT64, (&raw mut v).cast()).then_some(v)
    }
}

pub fn to_bool(cf: CFTypeRef) -> Option<bool> {
    to_i64(cf).map(|v| v != 0)
}

pub fn to_point(cf: CFTypeRef) -> Option<CGPoint> {
    // SAFETY: type checked; out is a valid CGPoint.
    unsafe {
        if !type_is(cf, AXValueGetTypeID()) {
            return None;
        }
        let mut p = CGPoint::default();
        AXValueGetValue(cf, AX_VALUE_CGPOINT, (&raw mut p).cast()).then_some(p)
    }
}

/// The elements of a CF array, each retained.
pub fn array_items(cf: CFTypeRef) -> Vec<Owned> {
    // SAFETY: type checked; indices are in bounds.
    unsafe {
        if !type_is(cf, CFArrayGetTypeID()) {
            return Vec::new();
        }
        (0..CFArrayGetCount(cf)).filter_map(|i| Owned::retain(CFArrayGetValueAtIndex(cf, i))).collect()
    }
}

/// Borrowed elements of a CF array, valid while the array lives.
pub fn array_borrow(cf: CFTypeRef) -> Vec<CFTypeRef> {
    // SAFETY: type checked; indices are in bounds.
    unsafe {
        if !type_is(cf, CFArrayGetTypeID()) {
            return Vec::new();
        }
        (0..CFArrayGetCount(cf)).map(|i| CFArrayGetValueAtIndex(cf, i)).collect()
    }
}

pub fn make_array(items: &[&Owned]) -> Owned {
    let raw: Vec<CFTypeRef> = items.iter().map(|o| o.get()).collect();
    // SAFETY: raw holds live CF objects; the array retains them.
    let arr = unsafe { CFArrayCreate(ptr::null(), raw.as_ptr(), raw.len() as CFIndex, &raw const kCFTypeArrayCallBacks) };
    Owned::take(arr).expect("CFArrayCreate")
}

pub fn dict_get(dict: CFDictionaryRef, key: CFStringRef) -> CFTypeRef {
    // SAFETY: dict and key are live CF objects.
    unsafe { CFDictionaryGetValue(dict, key) }
}
