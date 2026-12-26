//! Folder stacks for pinned directories on the floating dock: off-thread
//! newest-first enumeration (capped), Fan/Grid/List layout with automatic
//! side-dock / overflow fallback, and per-folder view persistence.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use crate::events::WM_APP_STACK;
use crate::kept;

/// Maximum items shown in a folder stack.
pub const MAX_ITEMS: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackView {
    #[default]
    Fan,
    Grid,
    List,
}

impl StackView {
    pub fn label(self) -> &'static str {
        match self {
            StackView::Fan => "Fan",
            StackView::Grid => "Grid",
            StackView::List => "List",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub modified_secs: u64,
}

/// Returns the effective view: `Fan` falls back to `Grid` on side docks or when
/// the fan height would exceed `max_fan_h`.
pub fn effective_view(preferred: StackView, vertical: bool, count: usize, max_fan_h: f32) -> StackView {
    if preferred == StackView::Fan && (vertical || fan_height(count) > max_fan_h) {
        StackView::Grid
    } else {
        preferred
    }
}

/// Height (DIPs) needed for a Fan of `count` items.
pub fn fan_height(count: usize) -> f32 {
    count.min(MAX_ITEMS) as f32 * 44.0 + 48.0
}

/// Grid `(cols, rows)` for `count` items (at most 5 columns).
pub fn grid_dims(count: usize) -> (usize, usize) {
    if count == 0 {
        return (1, 1);
    }
    let cols = count.min(5).max(1);
    let rows = count.div_ceil(cols);
    (cols, rows)
}

/// Sorts entries newest-first (tie-breaking by name) and caps at `MAX_ITEMS`.
pub fn sort_and_cap(mut items: Vec<StackItem>) -> Vec<StackItem> {
    items.sort_by(|a, b| b.modified_secs.cmp(&a.modified_secs).then_with(|| a.name.cmp(&b.name)));
    items.truncate(MAX_ITEMS);
    items
}

fn views_file() -> PathBuf {
    crate::config::data_dir().join("stack-views.json")
}

/// Loads the saved view for `folder` (`StackView::Fan` by default).
pub fn load_view(folder: &str) -> StackView {
    let map = kept::load::<BTreeMap<String, StackView>>(&views_file());
    map.get(&folder.to_ascii_lowercase()).copied().unwrap_or_default()
}

/// Saves the preferred view for `folder`.
pub fn save_view(folder: &str, view: StackView) {
    let file = views_file();
    let mut map = kept::load::<BTreeMap<String, StackView>>(&file);
    map.insert(folder.to_ascii_lowercase(), view);
    let _ = kept::save(&file, &map);
}

/// Enumerates `folder` off the UI thread and posts `WM_APP_STACK` to `hwnd`.
pub fn read_async(hwnd: isize, folder: String, seq: usize) {
    crate::net::spawn("stack-read", move || {
        let mut items = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&folder) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let meta = entry.metadata().ok();
                let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
                let modified_secs = meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                items.push(StackItem {
                    name,
                    path: entry.path().to_string_lossy().into_owned(),
                    is_dir,
                    modified_secs,
                });
            }
        }
        let capped = sort_and_cap(items);
        let boxed = Box::new((folder, capped));
        let ptr = Box::into_raw(boxed) as isize;
        unsafe {
            if PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_STACK, WPARAM(seq), LPARAM(ptr)).is_err() {
                drop(Box::from_raw(ptr as *mut (String, Vec<StackItem>)));
            }
        }
    });
}

/// Opens a folder or file in Windows Explorer / default shell handler.
pub fn open_path(path: &str) {
    let p = path.to_string();
    crate::net::spawn("stack-open", move || unsafe {
        let wide = HSTRING::from(p.as_str());
        let _ = ShellExecuteW(None, w!("open"), &wide, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    });
}

/// Whether `path` is a directory on disk.
pub fn is_folder(path: &str) -> bool {
    Path::new(path).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_falls_back_to_grid_on_side_dock_or_when_too_tall() {
        assert_eq!(effective_view(StackView::Fan, false, 4, 600.0), StackView::Fan);
        assert_eq!(effective_view(StackView::Fan, true, 4, 600.0), StackView::Grid);
        assert_eq!(effective_view(StackView::Fan, false, 20, 400.0), StackView::Grid);
        assert_eq!(effective_view(StackView::List, true, 20, 400.0), StackView::List);
    }

    #[test]
    fn sort_and_cap_orders_newest_first_and_limits_count() {
        let items: Vec<StackItem> = (0..30)
            .map(|i| StackItem {
                name: format!("f{i:02}"),
                path: format!(r"C:\tmp\f{i:02}"),
                is_dir: false,
                modified_secs: i as u64,
            })
            .collect();
        let out = sort_and_cap(items);
        assert_eq!(out.len(), MAX_ITEMS);
        assert_eq!(out[0].modified_secs, 29);
        assert_eq!(out[MAX_ITEMS - 1].modified_secs, 30 - MAX_ITEMS as u64);
    }

    #[test]
    fn grid_dims_caps_columns_at_five() {
        assert_eq!(grid_dims(0), (1, 1));
        assert_eq!(grid_dims(3), (3, 1));
        assert_eq!(grid_dims(12), (5, 3));
    }
}
