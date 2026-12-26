//! Minimised-window thumbnail cells on the floating dock using `DwmRegisterThumbnail`,
//! with automatic fallback to the app icon when DWM returns a blank source size.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::peek::Thumb;
use crate::layout::RectF;

/// Maximum number of minimised window thumbnails shown on the dock.
pub const MAX_THUMBS: usize = 4;

/// Caps `hwnds` at `MAX_THUMBS.min(max_fit)`.
pub fn cap_thumbs(hwnds: &[isize], max_fit: usize) -> Vec<isize> {
    hwnds.iter().copied().take(MAX_THUMBS.min(max_fit)).collect()
}

/// Computes the physical-pixel `RECT` inside `cell` (DIPs) preserving `src` aspect ratio.
pub fn thumb_dest_rect(cell: RectF, src: (f32, f32), scale: f32) -> RECT {
    let pad = 4.0;
    let avail_w = (cell.w - pad * 2.0).max(4.0);
    let avail_h = (cell.h - pad * 2.0).max(4.0);
    let (sw, sh) = (src.0.max(1.0), src.1.max(1.0));
    let k = (avail_w / sw).min(avail_h / sh);
    let (w, h) = (sw * k, sh * k);
    let x = cell.x + (cell.w - w) * 0.5;
    let y = cell.y + (cell.h - h) * 0.5;
    RECT {
        left: (x * scale).round() as i32,
        top: (y * scale).round() as i32,
        right: ((x + w) * scale).round() as i32,
        bottom: ((y + h) * scale).round() as i32,
    }
}

/// Live `DwmRegisterThumbnail` handles for one dock bar; unregistered on Drop.
#[derive(Default)]
pub struct LiveThumbs {
    items: Vec<(isize, Thumb)>,
}

impl LiveThumbs {
    /// Synchronises live DWM thumbnails on `dest` with `targets` (`(hwnd, cell_dip)`).
    /// Returns the `hwnd`s that have a non-blank DWM thumbnail; any missing `hwnd`
    /// should fall back to drawing its app icon.
    pub fn sync(&mut self, dest: HWND, targets: &[(isize, RectF)], scale: f32) -> Vec<isize> {
        if targets.is_empty() {
            self.items.clear();
            return Vec::new();
        }
        // Drop thumbnails no longer in `targets` first.
        self.items.retain(|(h, _)| targets.iter().any(|(th, _)| th == h));
        let mut live = Vec::with_capacity(targets.len());
        for &(hwnd, cell) in targets {
            let pos = if let Some(p) = self.items.iter().position(|(h, _)| *h == hwnd) {
                p
            } else if let Some(t) = Thumb::new(dest, HWND(hwnd as *mut _)) {
                self.items.push((hwnd, t));
                self.items.len() - 1
            } else {
                continue;
            };
            if let Some(src) = self.items[pos].1.source_size() {
                let rc = thumb_dest_rect(cell, src, scale);
                if self.items[pos].1.place(rc).is_ok() {
                    live.push(hwnd);
                    continue;
                }
            }
            // Blank or failed: unregister so the app icon fallback shows cleanly.
            self.items.remove(pos);
        }
        live
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_thumbs_respects_max_and_fit_limit() {
        let ids = [1, 2, 3, 4, 5, 6];
        assert_eq!(cap_thumbs(&ids, 2), vec![1, 2]);
        assert_eq!(cap_thumbs(&ids, 10), vec![1, 2, 3, 4]);
    }

    #[test]
    fn thumb_dest_rect_preserves_aspect_inside_cell() {
        let cell = RectF { x: 100.0, y: 0.0, w: 36.0, h: 48.0 };
        let rc = thumb_dest_rect(cell, (1920.0, 1080.0), 1.5);
        assert!(rc.left >= (104.0 * 1.5) as i32);
        assert!(rc.right <= (132.0 * 1.5) as i32);
        assert!(rc.bottom - rc.top > 0);
    }
}
