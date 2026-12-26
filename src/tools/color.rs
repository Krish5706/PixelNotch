//! Screen color picker: click any pixel across mixed-DPI monitors to copy `#RRGGBB`.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    IDC_CROSS, LWA_ALPHA, LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetLayeredWindowAttributes, TranslateMessage, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

use super::News;
use crate::events::{AppEvent, EventSender};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Converts a Win32 `COLORREF` (`0x00BBGGRR`) to `#RRGGBB`.
pub fn format_rgb(colorref: u32) -> String {
    let r = colorref & 0xFF;
    let g = (colorref >> 8) & 0xFF;
    let b = (colorref >> 16) & 0xFF;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Converts a Win32 `COLORREF` (`0x00BBGGRR`) to `#RRGGBB`, returning `None`
/// for `CLR_INVALID` (`0xFFFF_FFFF`).
pub fn extract_color(colorref: u32) -> Option<String> {
    (colorref != 0xFFFF_FFFF).then(|| format_rgb(colorref))
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                ) as *mut EventSender;
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
                // Capture after DestroyWindow so the 1/255 layered overlay does not tint the pixel.
                let hdc = GetDC(None);
                let px = if !hdc.is_invalid() {
                    let c = GetPixel(hdc, pt.x, pt.y);
                    let _ = ReleaseDC(None, hdc);
                    c
                } else {
                    COLORREF(0xFFFF_FFFF)
                };
                if let Some(hex) = extract_color(px.0)
                    && !ptr.is_null()
                {
                    (*ptr).send(AppEvent::Tool(News::ColorPicked(hex)));
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            unsafe {
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
            unsafe {
                let _ = ReleaseCapture();
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Starts the full-virtual-screen crosshair picker on a dedicated thread.
pub fn pick(tx: EventSender) {
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("color-picker".into()).spawn(move || {
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class = w!("PixelNotchColorPicker");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let tx_box = Box::into_raw(Box::new(tx));
            if let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class,
                w!(""),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinst.into()),
                None,
            ) {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    tx_box as isize,
                );
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
                let _ = SetCapture(hwnd);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            drop(Box::from_raw(tx_box));
        }
        ACTIVE.store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_win32_colorref_as_hex_rrggbb() {
        assert_eq!(format_rgb(0x0011_2233), "#332211");
        assert_eq!(format_rgb(0x00FF_8000), "#0080FF");
        assert_eq!(extract_color(0xFFFF_FFFF), None);
        assert_eq!(extract_color(0x0011_2233).as_deref(), Some("#332211"));
    }
}
