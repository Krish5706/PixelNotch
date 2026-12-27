//! The floating dock's Launchpad applications panel: glass app grid opened
//! from the button after Start, with live search, keyboard navigation, lazy
//! visible-row icon loading, Pin and Hide, and zero state while closed.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW,
    HWND_TOPMOST, PostMessageW, RegisterClassExW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, WA_INACTIVE, WM_ACTIVATE, WM_CHAR,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::flyout::pop_origin;
use super::geometry::{self, Side};
use super::icons;
use crate::config::{Rgba, Theme};
use crate::events::WM_APP_LAUNCHPAD;
use crate::i18n::tr;
use crate::kept;
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::search::AppItem;
use crate::ui::painter::{Align, TextCache, TextStyle, draw_on};

pub const CLASS: PCWSTR = w!("PixelNotchLaunchpad");

const PANEL_W: f32 = 540.0;
const PANEL_H: f32 = 400.0;
const COLS: usize = 6;
const PAD: f32 = 16.0;
const SEARCH_H: f32 = 34.0;
const CELL_H: f32 = 78.0;
const RADIUS: f32 = 16.0;
const MAX_CACHED_ICONS: usize = 60;

/// How well an app name matches `q` (lower is better): starts-with (0), word
/// starts-with (1), initials like "vsc" (2), substring (3), or ordered typo span (4).
pub fn app_rank(name: &str, q: &str) -> Option<u8> {
    if q.is_empty() {
        return Some(0);
    }
    let n = name.to_ascii_lowercase();
    if n.starts_with(q) {
        return Some(0);
    }
    if n.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.starts_with(q)) {
        return Some(1);
    }
    if q.chars().count() >= 2 && app_initials(name).starts_with(q) {
        return Some(2);
    }
    if n.contains(q) {
        return Some(3);
    }
    if q.chars().count() >= 3 && ordered_span(&n, q).is_some_and(|s| s <= q.chars().count() * 2) {
        return Some(4);
    }
    None
}

fn app_initials(name: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in name.chars() {
        let start = match prev {
            None => c.is_ascii_alphanumeric(),
            Some(p) => {
                c.is_ascii_alphanumeric()
                    && (!p.is_ascii_alphanumeric()
                        || (c.is_ascii_uppercase() && p.is_ascii_lowercase())
                        || (c.is_ascii_digit() && !p.is_ascii_digit()))
            }
        };
        if start {
            out.push(c.to_ascii_lowercase());
        }
        prev = Some(c);
    }
    out
}

fn ordered_span(n: &str, q: &str) -> Option<usize> {
    let n: Vec<char> = n.chars().collect();
    let q: Vec<char> = q.chars().collect();
    let mut best: Option<usize> = None;
    for start in 0..n.len() {
        if n[start] != q[0] {
            continue;
        }
        let (mut i, mut j) = (start, 0);
        while i < n.len() && j < q.len() {
            if n[i] == q[j] {
                j += 1;
            }
            i += 1;
        }
        if j == q.len() {
            let span = i - start;
            best = Some(best.map_or(span, |b| b.min(span)));
        }
    }
    best
}

/// Pure filter: smart-ranked match, excluding hidden IDs, sorted by rank then name.
pub fn filter_apps(apps: &[AppItem], query: &str, hidden: &[String]) -> Vec<AppItem> {
    let q = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, AppItem)> = apps
        .iter()
        .filter(|a| !hidden.iter().any(|h| h.eq_ignore_ascii_case(&a.id)))
        .filter_map(|a| app_rank(&a.name, &q).map(|r| (r, a.clone())))
        .collect();
    ranked.sort_by(|(ra, a), (rb, b)| {
        ra.cmp(rb).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    ranked.into_iter().map(|(_, a)| a).collect()
}

/// Pure keyboard grid navigation (`Left`, `Right`, `Up`, `Down`).
pub fn move_selection(cur: usize, total: usize, cols: usize, vk: u16) -> usize {
    if total == 0 || cols == 0 {
        return 0;
    }
    let cur = cur.min(total - 1);
    match vk {
        k if k == VK_LEFT.0 => cur.saturating_sub(1),
        k if k == VK_RIGHT.0 => (cur + 1).min(total - 1),
        k if k == VK_UP.0 => cur.saturating_sub(cols),
        k if k == VK_DOWN.0 => (cur + cols).min(total - 1),
        _ => cur,
    }
}

/// Pure grid scroll bounds `(total_rows, max_scroll)`.
pub fn grid_bounds(total: usize, cols: usize, view_h: f32) -> (usize, f32) {
    let rows = total.div_ceil(cols.max(1));
    let content_h = rows as f32 * CELL_H;
    (rows, (content_h - view_h).max(0.0))
}

fn hidden_file() -> PathBuf {
    crate::config::data_dir().join("launchpad-hidden.json")
}

pub fn load_hidden() -> Vec<String> {
    kept::load::<Vec<String>>(&hidden_file())
}

pub fn hide_app(id: &str) {
    let f = hidden_file();
    let mut list = kept::load::<Vec<String>>(&f);
    if !list.iter().any(|x| x.eq_ignore_ascii_case(id)) {
        list.push(id.to_string());
        let _ = kept::save(&f, &list);
    }
}

/// Fetches the Windows app list off the UI thread and posts `WM_APP_LAUNCHPAD` (`wp = 1`).
pub fn load_apps_async(parent_hwnd: isize) {
    crate::net::spawn("launchpad-apps", move || {
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let list = crate::search::shell::list_apps();
            if com {
                CoUninitialize();
            }
            let ptr = Box::into_raw(Box::new(list)) as isize;
            if PostMessageW(Some(HWND(parent_hwnd as *mut _)), WM_APP_LAUNCHPAD, WPARAM(1), LPARAM(ptr)).is_err() {
                drop(Box::from_raw(ptr as *mut Vec<AppItem>));
            }
        }
    });
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let target = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if target != 0 {
        match msg {
            WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => {
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as *mut _)), WM_APP_LAUNCHPAD, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_CHAR | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
                INPUT_QUEUE.with_borrow_mut(|q| q.push_back((msg, wp.0, lp.0)));
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as *mut _)), WM_APP_LAUNCHPAD, WPARAM(2), LPARAM(0));
                }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

thread_local! {
    static INPUT_QUEUE: RefCell<VecDeque<(u32, usize, isize)>> = const { RefCell::new(VecDeque::new()) };
}

pub fn take_input_msg() -> Option<(u32, usize, isize)> {
    INPUT_QUEUE.with_borrow_mut(|q| q.pop_front())
}

/// Live Launchpad glass panel; destroyed and freed on Drop.
pub struct Launchpad {
    pub hwnd: HWND,
    visual: IslandVisual,
    pub bar: usize,
    mon: MonitorInfo,
    all: Vec<AppItem>,
    filtered: Vec<AppItem>,
    hidden: Vec<String>,
    query: String,
    selected: usize,
    hover: Option<usize>,
    scroll: f32,
    icons: HashMap<String, ID2D1Bitmap1>,
    context_idx: Option<usize>,
}

impl Launchpad {
    pub fn open(
        dev: &RenderDevice,
        text: &TextCache,
        theme: &Theme,
        bar: usize,
        anchor: RectI,
        mon: &MonitorInfo,
        side: Side,
        parent_hwnd: HWND,
    ) -> Result<Self> {
        register_class();
        let hinst = unsafe { GetModuleHandleW(None) }?;
        let w = (PANEL_W * mon.scale).round() as i32;
        let h = (PANEL_H * mon.scale).round() as i32;
        let gap = (8.0 * mon.scale).round() as i32;
        let r = geometry::flyout_rect(anchor, w, h, mon.rect, gap, side);
        let (x, y) = (r.left, r.top);
        let origin = pop_origin(r, anchor);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("PixelNotchLaunchpad"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinst.into()),
                None,
            )?
        };
        unsafe {
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&on as *const BOOL).cast(),
                size_of::<BOOL>() as u32,
            );
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, parent_hwnd.0 as isize);
        }
        let mut visual = IslandVisual::new(dev, hwnd)?;
        visual.set_pace(super::pace());
        visual.set_theme(theme)?;
        visual.resize_content(dev, w as f32, h as f32)?;
        visual.set_shape(
            Vector2 { x: w as f32, y: h as f32 },
            Vector2 { x: 0.0, y: 0.0 },
            RADIUS * mon.scale,
            None,
            0.0,
            false,
        )?;
        let hidden = load_hidden();
        let mut lp = Self {
            hwnd,
            visual,
            bar,
            mon: mon.clone(),
            all: Vec::new(),
            filtered: Vec::new(),
            hidden,
            query: String::new(),
            selected: 0,
            hover: None,
            scroll: 0.0,
            icons: HashMap::new(),
            context_idx: None,
        };
        lp.redraw(dev, text, theme);
        let _ = lp.visual.pop(Vector2 { x: origin.0, y: origin.1 }, true);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
        load_apps_async(parent_hwnd.0 as isize);
        Ok(lp)
    }

    pub fn set_apps(&mut self, all: Vec<AppItem>, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        self.all = all;
        self.refilter();
        self.redraw(dev, text, theme);
    }

    fn refilter(&mut self) {
        self.filtered = filter_apps(&self.all, &self.query, &self.hidden);
        if self.selected >= self.filtered.len() {
            self.selected = self.filtered.len().saturating_sub(1);
        }
        let view_h = PANEL_H - PAD * 3.0 - SEARCH_H;
        let (_, max_s) = grid_bounds(self.filtered.len(), COLS, view_h);
        self.scroll = self.scroll.clamp(0.0, max_s);
    }

    /// Handles a forwarded input message; returns `Some(Action)` when Launchpad should close or pin.
    pub fn handle_input(&mut self, msg: u32, wp: usize, lp: isize, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> LaunchpadEvent {
        let view_h = PANEL_H - PAD * 3.0 - SEARCH_H;
        match msg {
            WM_KEYDOWN => {
                let vk = wp as u16;
                if vk == VK_ESCAPE.0 {
                    return LaunchpadEvent::Close;
                }
                if vk == VK_RETURN.0 {
                    if let Some(app) = self.filtered.get(self.selected) {
                        return LaunchpadEvent::Launch(app.id.clone());
                    }
                    return LaunchpadEvent::Close;
                }
                let next = move_selection(self.selected, self.filtered.len(), COLS, vk);
                if next != self.selected {
                    self.selected = next;
                    let row = next / COLS;
                    let top = row as f32 * CELL_H;
                    if top < self.scroll {
                        self.scroll = top;
                    } else if top + CELL_H > self.scroll + view_h {
                        self.scroll = top + CELL_H - view_h;
                    }
                    self.redraw(dev, text, theme);
                }
            }
            WM_CHAR => {
                let ch = char::from_u32(wp as u32).unwrap_or('\0');
                if wp as u16 == VK_BACK.0 {
                    self.query.pop();
                    self.selected = 0;
                    self.scroll = 0.0;
                    self.refilter();
                    self.redraw(dev, text, theme);
                } else if !ch.is_control() {
                    self.query.push(ch);
                    self.selected = 0;
                    self.scroll = 0.0;
                    self.refilter();
                    self.redraw(dev, text, theme);
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (wp >> 16) as u16 as i16;
                let (_, max_s) = grid_bounds(self.filtered.len(), COLS, view_h);
                self.scroll = (self.scroll - (delta as f32 / 120.0) * 44.0).clamp(0.0, max_s);
                self.redraw(dev, text, theme);
            }
            WM_MOUSEMOVE => {
                let px = (lp & 0xFFFF) as i16 as f32 / self.mon.scale;
                let py = ((lp >> 16) & 0xFFFF) as i16 as f32 / self.mon.scale;
                let grid_y = PAD * 2.0 + SEARCH_H;
                let next = if py >= grid_y && px >= PAD && px <= PANEL_W - PAD {
                    let col_w = (PANEL_W - PAD * 2.0) / COLS as f32;
                    let col = ((px - PAD) / col_w).floor() as usize;
                    let row = ((py - grid_y + self.scroll) / CELL_H).floor() as usize;
                    let idx = row * COLS + col;
                    (idx < self.filtered.len()).then_some(idx)
                } else {
                    None
                };
                if next != self.hover {
                    self.hover = next;
                    self.redraw(dev, text, theme);
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let px = (lp & 0xFFFF) as i16 as f32 / self.mon.scale;
                let py = ((lp >> 16) & 0xFFFF) as i16 as f32 / self.mon.scale;
                if let Some(ci) = self.context_idx {
                    let bar_y = PANEL_H - 36.0;
                    if py >= bar_y {
                        if let Some(app) = self.filtered.get(ci).cloned() {
                            if px < PANEL_W * 0.5 {
                                self.context_idx = None;
                                return LaunchpadEvent::Pin(app.id);
                            } else {
                                hide_app(&app.id);
                                self.hidden.push(app.id);
                                self.context_idx = None;
                                self.refilter();
                                self.redraw(dev, text, theme);
                                return LaunchpadEvent::None;
                            }
                        }
                    }
                    self.context_idx = None;
                }
                let grid_y = PAD * 2.0 + SEARCH_H;
                if py >= grid_y && px >= PAD && px <= PANEL_W - PAD {
                    let col_w = (PANEL_W - PAD * 2.0) / COLS as f32;
                    let col = ((px - PAD) / col_w).floor() as usize;
                    let row = ((py - grid_y + self.scroll) / CELL_H).floor() as usize;
                    let idx = row * COLS + col;
                    if let Some(app) = self.filtered.get(idx) {
                        if msg == WM_RBUTTONUP {
                            self.context_idx = Some(idx);
                            self.selected = idx;
                            self.redraw(dev, text, theme);
                        } else {
                            return LaunchpadEvent::Launch(app.id.clone());
                        }
                    }
                }
            }
            _ => {}
        }
        LaunchpadEvent::None
    }

    pub fn redraw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let s = self.mon.scale;
        let view_y = PAD * 2.0 + SEARCH_H;
        let view_h = PANEL_H - view_y - PAD;
        let first_row = (self.scroll / CELL_H).floor().max(0.0) as usize;
        let last_row = ((self.scroll + view_h) / CELL_H).ceil().max(0.0) as usize;
        let start_i = first_row * COLS;
        let end_i = ((last_row + 1) * COLS).min(self.filtered.len());
        let icon_px = icons::native_icon_px(36.0, s);
        if self.icons.len() > MAX_CACHED_ICONS {
            self.icons.clear();
        }
        for app in &self.filtered[start_i..end_i] {
            if !self.icons.contains_key(&app.id) {
                let src = format!("shell:AppsFolder\\{}", app.id);
                if let Ok(bmp) = icons::shell_icon(dev, &src, icon_px) {
                    self.icons.insert(app.id.clone(), bmp);
                }
            }
        }
        let col_w = (PANEL_W - PAD * 2.0) / COLS as f32;
        let _ = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, s, |p| {
            let body = RectF { x: 0.0, y: 0.0, w: PANEL_W, h: PANEL_H };
            p.sheen(body, RADIUS, theme.text, 0x16);
            p.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: PANEL_W - 1.0, h: PANEL_H - 1.0 }, RADIUS, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x30));

            let sr = RectF { x: PAD, y: PAD, w: PANEL_W - PAD * 2.0, h: SEARCH_H };
            p.round_rect(sr, SEARCH_H * 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
            p.round_rect_stroke(sr, SEARCH_H * 0.5, 1.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x24));
            p.icon('\u{E721}', RectF { x: sr.x + 12.0, y: sr.y, w: 16.0, h: sr.h }, 13.0, theme.subtext);
            let placeholder = if self.query.is_empty() { tr("Search apps...") } else { &self.query };
            let scol = if self.query.is_empty() { theme.subtext } else { theme.text };
            p.text(placeholder, RectF { x: sr.x + 34.0, w: sr.w - 46.0, ..sr }, &TextStyle { size: 12.5, color: scol, ..TextStyle::default() });

            let clip_r = RectF { x: PAD, y: view_y, w: PANEL_W - PAD * 2.0, h: view_h };
            p.push_clip(clip_r);
            if self.all.is_empty() {
                p.text(tr("Loading..."), clip_r, &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
            } else if self.filtered.is_empty() {
                p.text(tr("No matching apps"), clip_r, &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
            } else {
                for idx in start_i..end_i {
                    let app = &self.filtered[idx];
                    let col = idx % COLS;
                    let row = idx / COLS;
                    let cell = RectF {
                        x: PAD + col as f32 * col_w,
                        y: view_y + row as f32 * CELL_H - self.scroll,
                        w: col_w,
                        h: CELL_H,
                    };
                    let tile = RectF { x: cell.x + 3.0, y: cell.y + 2.0, w: cell.w - 6.0, h: cell.h - 4.0 };
                    if idx == self.selected {
                        p.round_rect(tile, 10.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x26));
                        p.round_rect_stroke(tile, 10.0, 1.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x60));
                    } else if self.hover == Some(idx) {
                        p.round_rect(tile, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
                    }
                    let ir = RectF { x: cell.x + (cell.w - 36.0) * 0.5, y: cell.y + 8.0, w: 36.0, h: 36.0 };
                    if let Some(bmp) = self.icons.get(&app.id) {
                        p.crisp_image(bmp, ir);
                    } else {
                        p.icon('\u{E71D}', ir, 26.0, theme.text);
                    }
                    let lr = RectF { x: cell.x + 4.0, y: cell.y + 47.0, w: cell.w - 8.0, h: 26.0 };
                    p.text(&app.name, lr, &TextStyle { size: 10.5, color: theme.text, align: Align::Center, ellipsis: true, ..TextStyle::default() });
                }
            }
            p.pop_clip();

            if let Some(ci) = self.context_idx
                && let Some(app) = self.filtered.get(ci)
            {
                let bar = RectF { x: PAD, y: PANEL_H - 36.0, w: PANEL_W - PAD * 2.0, h: 28.0 };
                p.round_rect(bar, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x22));
                let left = RectF { w: bar.w * 0.5, ..bar };
                let right = RectF { x: bar.x + bar.w * 0.5, w: bar.w * 0.5, ..bar };
                p.text(&format!("{}: {}", tr("Pin"), app.name), left, &TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ellipsis: true, ..TextStyle::default() });
                p.text(tr("Hide"), right, &TextStyle { size: 11.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
            }
        });
    }
}

pub enum LaunchpadEvent {
    None,
    Close,
    Launch(String),
    Pin(String),
}

impl Drop for Launchpad {
    fn drop(&mut self) {
        self.icons.clear();
        self.all.clear();
        self.filtered.clear();
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, id: &str) -> AppItem {
        AppItem { name: name.into(), id: id.into() }
    }

    #[test]
    fn filter_apps_searches_sorts_and_excludes_hidden() {
        let all = vec![
            item("Zulu", "z"),
            item("Alpha", "a"),
            item("Calc", "c"),
        ];
        let hidden = vec!["z".to_string()];
        let out = filter_apps(&all, "", &hidden);
        assert_eq!(out.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Alpha", "Calc"]);
        assert_eq!(filter_apps(&all, "alp", &hidden).len(), 1);
    }

    #[test]
    fn smart_rank_prefers_starts_with_then_initials_then_substring() {
        let all = vec![
            item("Visual Studio Code", "vsc"),
            item("VSCodium", "codium"),
            item("My App", "my"),
        ];
        let vsc = filter_apps(&all, "vsc", &[]);
        assert_eq!(vsc[0].name, "VSCodium");
        assert_eq!(vsc[1].name, "Visual Studio Code");
    }

    #[test]
    fn move_selection_navigates_grid_safely() {
        assert_eq!(move_selection(0, 12, 5, VK_RIGHT.0), 1);
        assert_eq!(move_selection(1, 12, 5, VK_DOWN.0), 6);
        assert_eq!(move_selection(6, 12, 5, VK_UP.0), 1);
        assert_eq!(move_selection(0, 12, 5, VK_LEFT.0), 0);
        assert_eq!(move_selection(11, 12, 5, VK_DOWN.0), 11);
    }
}
