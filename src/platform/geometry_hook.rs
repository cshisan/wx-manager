// Built separately: cross-process subclassing must run on the target UI thread.
#![deny(unsafe_op_in_unsafe_fn)]

mod geometry_protocol;
use geometry_protocol::*;
use std::ffi::c_void;

type Handle = *mut c_void;
type Subclass = unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize;

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct WindowPos {
    window: Handle,
    after: Handle,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    flags: u32,
}

#[repr(C)]
struct CallWindow {
    lp: isize,
    wp: usize,
    message: u32,
    window: Handle,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetPropW(window: Handle, name: *const u16) -> Handle;
    fn SetPropW(window: Handle, name: *const u16, value: Handle) -> i32;
    fn RemovePropW(window: Handle, name: *const u16) -> Handle;
    fn GetParent(window: Handle) -> Handle;
    fn GetClientRect(window: Handle, rect: *mut Rect) -> i32;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn CallNextHookEx(hook: Handle, code: i32, wp: usize, lp: isize) -> isize;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(window: Handle, proc: Subclass, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(window: Handle, proc: Subclass, id: usize) -> i32;
    fn DefSubclassProc(window: Handle, message: u32, wp: usize, lp: isize) -> isize;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut Handle) -> i32;
}

unsafe fn carrier_for(window: Handle) -> Option<Handle> {
    // SAFETY: Properties carry scalar identities; HWND queries tolerate a destroyed carrier.
    unsafe {
        let carrier = GetPropW(window, CARRIER.as_ptr());
        let cookie = GetPropW(window, COOKIE.as_ptr());
        let mut owner = 0;
        if !carrier.is_null()
            && !cookie.is_null()
            && GetParent(window) == carrier
            && GetPropW(carrier, COOKIE.as_ptr()) == cookie
            && GetWindowThreadProcessId(carrier, &mut owner) != 0
            && GetPropW(window, OWNER.as_ptr()) as usize == owner as usize
        {
            Some(carrier)
        } else {
            None
        }
    }
}

unsafe extern "system" fn subclass(
    window: Handle,
    message: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    // SAFETY: Installed on this window's own thread; payloads live for this dispatch.
    unsafe {
        let carrier = carrier_for(window);
        if message == 0x82 // WM_NCDESTROY
            || message == RegisterWindowMessageW(RELEASE.as_ptr())
            || carrier.is_none()
        {
            if RemoveWindowSubclass(window, subclass, id) != 0 {
                RemovePropW(window, READY.as_ptr());
            }
            return DefSubclassProc(window, message, wp, lp);
        }
        if message == 0x112 && matches!(wp & 0xfff0, 0xf000 | 0xf010 | 0xf020 | 0xf030 | 0xf120) {
            return 0; // The carrier owns move, size, minimize, maximize and restore.
        }
        if matches!(message, 0xa1 | 0xa3) && (wp == 2 || wp == 4 || (10..=17).contains(&wp)) {
            return 0; // Some frameworks start native drags by sending non-client presses directly.
        }
        let result = DefSubclassProc(window, message, wp, lp);
        if message == 0x84 && (result == 2 || result == 4 || (10..=17).contains(&result)) {
            return 1; // Custom chrome becomes ordinary client input while embedded.
        }
        if message == 0x46
            && lp != 0
            && let Some(carrier) = carrier_for(window)
        {
            let mut rect = Rect::default();
            if GetClientRect(carrier, &mut rect) != 0 {
                let top = GetPropW(window, TOP.as_ptr()) as usize as i32;
                let edge = GetPropW(window, EDGE.as_ptr()) as usize as i32;
                let pos = &mut *(lp as *mut WindowPos);
                pos.x = -edge;
                pos.y = -top;
                pos.cx = rect.right + 2 * edge;
                pos.cy = rect.bottom + top + edge;
                pos.flags &= !3; // Apply both dimensions before Windows commits the change.
            }
        }
        result
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn geometry_hook(code: i32, wp: usize, lp: isize) -> isize {
    // SAFETY: WH_CALLWNDPROC supplies CWPSTRUCT; installation runs on the target thread.
    unsafe {
        if code >= 0 && lp != 0 {
            let call = &*(lp as *const CallWindow);
            if call.message == RegisterWindowMessageW(INSTALL.as_ptr())
                && carrier_for(call.window).is_some()
            {
                let mut module = std::ptr::null_mut();
                // A timed-out detach must never unload code underneath a live subclass.
                if GetModuleHandleExW(5, subclass as *const () as *const u16, &mut module) != 0
                    && SetWindowSubclass(call.window, subclass, subclass as *const () as usize, 0)
                        != 0
                    && SetPropW(
                        call.window,
                        READY.as_ptr(),
                        GetPropW(call.window, COOKIE.as_ptr()),
                    ) == 0
                {
                    RemoveWindowSubclass(call.window, subclass, subclass as *const () as usize);
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
    }
}
