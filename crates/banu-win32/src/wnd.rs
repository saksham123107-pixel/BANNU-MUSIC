//! The Win32 window and message loop. No webview, no browser, no server: a
//! plain `CreateWindowExW` window, painted with GDI and driven by our own
//! timer. This is what makes BANU a real desktop app.

#![allow(non_snake_case, non_camel_case_types)]

use crate::app::{Action, App, View};
use crate::gdi::{Canvas, HDC, HWND};
use std::ffi::c_void;

type HINSTANCE = isize;
type HMENU = isize;
type HCURSOR = isize;
type HICON = isize;
type HBRUSH = isize;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const SW_SHOW: i32 = 5;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_GETMINMAXINFO: u32 = 0x0024;
const GWLP_USERDATA: i32 = -21;
const IDC_ARROW: isize = 32512;
const IDC_HAND: isize = 32649;
const COLOR_WINDOW: usize = 5;
const VK_SPACE: usize = 0x20;
const VK_ESCAPE: usize = 0x1B;
const VK_RETURN: usize = 0x0D;
const VK_LEFT: usize = 0x25;
const VK_RIGHT: usize = 0x27;
const VK_OEM_2: usize = 0xBF; // '/'

/// `WNDCLASSW` — the 72-byte struct `RegisterClassW` actually takes.
///
/// It is *not* `WNDCLASSEXW` (80 bytes: it has `cbSize` first and `hIconSm`
/// last). Passing that layout here shifted every field by 4 bytes, so Windows
/// read `lpfnWndProc` as the class-extra bytes and friends — the class was
/// rejected or registered with a garbage procedure, and the app exited the
/// moment it started. Field order must match wingdi/user32 exactly.
#[repr(C)]
pub(crate) struct WndClassW {
    pub(crate) style: u32,
    pub(crate) wnd_proc: usize,
    pub(crate) cls_extra: i32,
    pub(crate) wnd_extra: i32,
    pub(crate) instance: HINSTANCE,
    pub(crate) icon: HICON,
    pub(crate) cursor: HCURSOR,
    pub(crate) background: HBRUSH,
    pub(crate) menu_name: *const u16,
    pub(crate) class_name: *const u16,
}

#[repr(C)]
#[derive(Default)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
#[derive(Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    erase: i32,
    paint: RECT,
    restore: i32,
    inc_update: i32,
    reserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct MINMAXINFO {
    reserved: [i32; 2],
    max_size: [i32; 2],
    max_position: [i32; 2],
    min_track: [i32; 2],
    max_track: [i32; 2],
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc: usize) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> i32;
    fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    fn LoadCursorW(instance: HINSTANCE, name: isize) -> HCURSOR;
    fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn SetProcessDPIAware() -> i32;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}

const TIMER_ID: usize = 1;
const MB_ICONERROR: u32 = 0x0000_0010;
const MB_SETFOREGROUND: u32 = 0x0001_0000;

/// Any panic inside a window procedure aborts the process by default, which on
/// Windows looks exactly like "the app flashed open and closed". Keep it alive
/// and tell the user, so a bug is diagnosable instead of invisible.
fn keep_alive_on_panic() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let text = format!(
            "BANU MUSIC hit an internal error and kept running.\n\n{info}\n\n\
             This is a bug — please report it with the text above."
        );
        fatal(&text);
    }));
}

/// Show a message box. A double-clicked GUI app has no console, so this is the
/// only way a start-up failure can reach the person who ran it.
pub fn fatal(message: &str) {
    let mut text: Vec<u16> = message.encode_utf16().collect();
    text.push(0);
    let mut caption: Vec<u16> = "BANU MUSIC".encode_utf16().collect();
    caption.push(0);
    unsafe {
        MessageBoxW(0, text.as_ptr(), caption.as_ptr(), MB_ICONERROR | MB_SETFOREGROUND);
    }
}

pub fn run(data_root: std::path::PathBuf) -> Result<(), u32> {
    keep_alive_on_panic();
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "BanuMusicWindow\0".encode_utf16().collect();
        let title: Vec<u16> = "BANU MUSIC\0".encode_utf16().collect();

        let wc = WndClassW {
            style: CS_HREDRAW | CS_VREDRAW,
            wnd_proc: wnd_proc as *const () as usize,
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: 0,
            cursor: LoadCursorW(0, IDC_ARROW),
            background: (COLOR_WINDOW + 1) as HBRUSH,
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return Err(1);
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1180,
            820,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return Err(2);
        }

        // The app lives on the window: created once, freed on WM_DESTROY.
        let app = Box::new(App::new(data_root));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetTimer(hwnd, TIMER_ID, 30, 0); // ~33 fps: smooth bars, near-zero CPU

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

fn app_ptr(hwnd: HWND) -> Option<*mut App> {
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if raw == 0 {
        None
    } else {
        Some(raw as *mut App)
    }
}

/// Cursor policy: a hand over anything clickable. Loading the cursor once per
/// move is what `LoadCursorW` is designed for (it returns a shared handle).
fn set_cursor_shape(shape: u8) {
    let id = match shape {
        1 | 2 => IDC_HAND,
        _ => IDC_ARROW,
    };
    unsafe {
        SetCursor(LoadCursorW(0, id));
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                let w = (rect.right - rect.left).max(1);
                let h = (rect.bottom - rect.top).max(1);
                let mut canvas = Canvas::new(hdc, w, h);
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    app.paint(&mut canvas);
                    canvas.present();
                }
                EndPaint(hwnd, &ps);
                0
            }
            WM_ERASEBKGND => 1, // we paint everything: no flicker
            WM_SIZE => {
                let w = (lp & 0xFFFF) as i32;
                let h = ((lp >> 16) & 0xFFFF) as i32;
                let _ = (w, h);
                0
            }
            WM_MOUSEMOVE => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    if app.hover_at(x, y) {
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                    set_cursor_shape(app.cursor_at(x, y));
                }
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lp & 0xFFFF) as i16 as i32;
                let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    if let Some(action) = app.action_at(x, y) {
                        app.dispatch(action);
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
                0
            }
            WM_CHAR => {
                let code = wp as u32;
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    if code == 8 {
                        app.dispatch(Action::Backspace);
                    } else if code >= 32 {
                        app.dispatch(Action::Type(code));
                        if app.view != View::Search {
                            app.dispatch(Action::View(View::Search));
                        }
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_KEYDOWN => {
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    match wp {
                        VK_SPACE => app.dispatch(Action::TogglePlay),
                        VK_RIGHT => app.dispatch(Action::Next),
                        VK_LEFT => app.dispatch(Action::Previous),
                        VK_ESCAPE => app.dispatch(Action::ClearSearch),
                        VK_OEM_2 => app.dispatch(Action::View(View::Search)),
                        VK_RETURN => app.dispatch(Action::TogglePlay),
                        _ => {}
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_TIMER => {
                if let Some(ptr) = app_ptr(hwnd) {
                    let app = &mut *ptr;
                    app.tick();
                    let title = match app.now_playing() {
                        Some(t) => format!("BANU MUSIC — {} · {}", t.title, t.artist),
                        None => "BANU MUSIC".to_string(),
                    };
                    let mut utf16: Vec<u16> = title.encode_utf16().collect();
                    utf16.push(0);
                    SetWindowTextW(hwnd, utf16.as_ptr());
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lp as *mut MINMAXINFO);
                info.min_track = [880, 620];
                0
            }
            WM_CLOSE => {
                KillTimer(hwnd, TIMER_ID);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DESTROY => {
                let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
                if raw != 0 {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(raw as *mut App));
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
