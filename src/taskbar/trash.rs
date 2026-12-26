//! The floating dock's Recycle Bin: shell full/empty icon, shell change
//! notification, Open/Empty menu actions, and non-destructive `IFileOperation`
//! recycling on file drop.

use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CSIDL_BITBUCKET, FOF_ALLOWUNDO, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IShellItem,
    SHCNE_CREATE, SHCNE_DELETE, SHCNE_RENAMEITEM, SHCNE_UPDATEITEM, SHCNF_IDLIST, SHChangeNotifyDeregister,
    SHChangeNotifyEntry, SHChangeNotifyRegister, SHCreateItemFromParsingName, SHEmptyRecycleBinW,
    SHGSI_ICON, SHGSI_LARGEICON, SHGetSpecialFolderLocation, SHGetStockIconInfo, SHQUERYRBINFO,
    SHQueryRecycleBinW, SHSTOCKICONINFO, SIID_RECYCLER, SIID_RECYCLERFULL, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, PostMessageW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use super::icons;
use crate::events::WM_APP_TRASH;
use crate::log;
use crate::render::device::RenderDevice;

/// RAII guard for a shell `ITEMIDLIST` allocated by `SHGetSpecialFolderLocation`.
struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
}

/// RAII guard for an `HICON` returned by `SHGetStockIconInfo`.
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

/// Shell change notification registration for the Recycle Bin; deregisters on Drop.
pub struct Watch(u32);

impl Watch {
    /// Registers `hwnd` to receive `WM_APP_TRASH` when the Recycle Bin changes.
    pub fn start(hwnd: HWND) -> Option<Self> {
        let mut raw_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        unsafe {
            if SHGetSpecialFolderLocation(None, CSIDL_BITBUCKET as i32, &mut raw_pidl).is_err() {
                return None;
            }
        }
        let pidl = Pidl(raw_pidl);
        let entry = SHChangeNotifyEntry { pidl: pidl.0, fRecursive: true.into() };
        let id = unsafe {
            SHChangeNotifyRegister(
                hwnd,
                SHCNF_IDLIST as i32,
                (SHCNE_CREATE | SHCNE_DELETE | SHCNE_RENAMEITEM | SHCNE_UPDATEITEM) as i32,
                WM_APP_TRASH,
                1,
                &entry,
            )
        };
        (id != 0).then_some(Self(id))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = SHChangeNotifyDeregister(self.0);
            }
        }
    }
}

/// Pure helper: whether the Recycle Bin has any items.
pub fn bin_is_full(num_items: i64) -> bool {
    num_items > 0
}

/// Operation flags used when recycling dropped files (never permanent delete).
pub fn recycle_flags() -> u32 {
    (FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE) as u32
}

/// Queries whether the Recycle Bin currently contains at least one item.
pub fn is_full() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info).is_ok() && bin_is_full(info.i64NumItems) }
}

/// Spawns a background query and posts `WM_APP_TRASH` with `wp = 1` and `lp = full as isize`.
pub fn refresh_async(hwnd: isize) {
    crate::net::spawn("trash-query", move || {
        let full = is_full();
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_TRASH, WPARAM(1), LPARAM(full as isize));
        }
    });
}

/// Loads the Windows stock Recycle Bin icon (full or empty) as a D2D bitmap.
pub fn icon_bitmap(dev: &RenderDevice, full: bool, px: i32) -> Option<ID2D1Bitmap1> {
    let id = if full { SIID_RECYCLERFULL } else { SIID_RECYCLER };
    let mut sii = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    unsafe {
        if SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut sii).is_err() {
            return None;
        }
    }
    let guard = OwnedIcon(sii.hIcon);
    icons::hicon_bitmap(dev, guard.0, px).ok()
}

/// Opens the Recycle Bin in File Explorer.
pub fn open() {
    crate::net::spawn("trash-open", || unsafe {
        let _ = ShellExecuteW(None, w!("open"), w!("shell:RecycleBinFolder"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    });
}

/// Empties the Recycle Bin off the UI thread using Windows' own confirmation dialog.
pub fn empty(hwnd: isize) {
    crate::net::spawn("trash-empty", move || {
        unsafe {
            let _ = SHEmptyRecycleBinW(Some(HWND(hwnd as *mut _)), PCWSTR::null(), 0);
        }
        refresh_async(hwnd);
    });
}

/// Moves `files` to the Recycle Bin off the UI thread using `IFileOperation` with `FOFX_RECYCLEONDELETE`.
pub fn recycle_files(hwnd: isize, files: Vec<String>) {
    if files.is_empty() {
        return;
    }
    crate::net::spawn("trash-recycle", move || {
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let res: windows::core::Result<()> = (|| {
                let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                op.SetOperationFlags(windows::Win32::UI::Shell::FILEOPERATION_FLAGS(recycle_flags()))?;
                for path in &files {
                    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_str()), None)?;
                    op.DeleteItem(&item, None)?;
                }
                op.PerformOperations()
            })();
            if let Err(e) = res {
                log::debug(&format!("taskbar: recycle failed: {e}"));
            }
            if com {
                CoUninitialize();
            }
        }
        refresh_async(hwnd);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_full_depends_on_item_count() {
        assert!(!bin_is_full(0));
        assert!(!bin_is_full(-1));
        assert!(bin_is_full(1));
    }

    #[test]
    fn recycle_always_uses_undo_and_recycle_flags() {
        let flags = recycle_flags();
        assert_ne!(flags & (FOF_ALLOWUNDO as u32), 0);
        assert_ne!(flags & (FOFX_RECYCLEONDELETE as u32), 0);
    }
}
