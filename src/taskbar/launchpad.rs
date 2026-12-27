//! The floating dock's Launchpad (Applications) panel: monitor-centred glass
//! window with an "Applications" search pill, category chips, 7-column app grid,
//! lazy visible-row icon loading, hover `+` pin-to-dock button, keyboard nav,
//! instant reopen from a name-only cache, and zero bitmaps held while closed.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, Once};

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
use super::geometry::Side;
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
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};

pub const CLASS: PCWSTR = w!("PixelNotchLaunchpad");

const TARGET_W: f32 = 1040.0;
const TARGET_H: f32 = 680.0;
const COLS: usize = 7;
const PAD: f32 = 20.0;
const SEARCH_H: f32 = 44.0;
const CHIP_H: f32 = 28.0;
const CELL_H: f32 = 96.0;
const ICON_DIP: f32 = 44.0;
const RADIUS: f32 = 20.0;
const MAX_CACHED_ICONS: usize = 96;

/// Name-only app cache so reopening Launchpad is instant without holding bitmaps.
static APP_CACHE: Mutex<Vec<AppItem>> = Mutex::new(Vec::new());

/// Launchpad filter categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppCategory {
    All,
    Productivity,
    Utilities,
    Developer,
    Creativity,
    Games,
}

impl AppCategory {
    pub const ALL: [AppCategory; 6] = [
        AppCategory::All,
        AppCategory::Productivity,
        AppCategory::Utilities,
        AppCategory::Developer,
        AppCategory::Creativity,
        AppCategory::Games,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AppCategory::All => "All",
            AppCategory::Productivity => "Productivity",
            AppCategory::Utilities => "Utilities",
            AppCategory::Developer => "Developer",
            AppCategory::Creativity => "Creativity",
            AppCategory::Games => "Games",
        }
    }
}

/// Classifies an app into a Launchpad category from its name.
pub fn app_category(name: &str) -> AppCategory {
    let n = name.to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
    if has(&["code", "visual studio", "terminal", "powershell", "git", "python", "docker", "rust", "wsl", "ubuntu", "cursor", "intellij", "android studio"]) {
        return AppCategory::Developer;
    }
    if has(&["steam", "xbox", "game", "minecraft", "epic", "riot", "solitaire", "roblox", "valorant"]) {
        return AppCategory::Games;
    }
    if has(&["photoshop", "premiere", "blender", "figma", "canva", "davinci", "paint", "photos", "clipchamp", "obs", "audacity", "camera", "gimp"]) {
        return AppCategory::Creativity;
    }
    if has(&["word", "excel", "powerpoint", "outlook", "onenote", "notion", "obsidian", "chrome", "edge", "firefox", "brave", "claude", "chatgpt", "copilot", "whatsapp", "telegram", "discord", "teams", "zoom", "slack"]) {
        return AppCategory::Productivity;
    }
    AppCategory::Utilities
}

/// Computes `(panel_w, panel_h)` in DIPs scaled down to fit smaller screens.
pub fn panel_dip(mon_rect: RectI, scale: f32) -> (f32, f32) {
    let mw = (mon_rect.width() as f32 / scale.max(1.0) - 48.0).max(460.0);
    let mh = (mon_rect.height() as f32 / scale.max(1.0) - 140.0).max(380.0);
    (TARGET_W.min(mw), TARGET_H.min(mh))
}

/// Computes category chip rectangles along `y` inside `panel_w`.
pub fn category_chips(panel_w: f32, y: f32) -> Vec<(AppCategory, RectF)> {
    let gap = 8.0;
    let total_w = (panel_w - PAD * 2.0).max(100.0);
    let chip_w = ((total_w - gap * (AppCategory::ALL.len() as f32 - 1.0)) / AppCategory::ALL.len() as f32).min(132.0);
    let row_w = AppCategory::ALL.len() as f32 * chip_w + (AppCategory::ALL.len() as f32 - 1.0) * gap;
    let mut x = ((panel_w - row_w) * 0.5).max(PAD);
    let mut out = Vec::with_capacity(AppCategory::ALL.len());
    for cat in AppCategory::ALL {
        out.push((cat, RectF { x, y, w: chip_w, h: CHIP_H }));
        x += chip_w + gap;
    }
    out
}

/// Top-right `+` pin button rect inside an app tile.
pub fn pin_button_rect(tile: RectF) -> RectF {
    RectF { x: tile.x + tile.w - 24.0, y: tile.y + 4.0, w: 20.0, h: 20.0 }
}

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

/// Pure filter: category + smart-ranked match, excluding hidden IDs, sorted by rank then name.
pub fn filter_apps_in(apps: &[AppItem], query: &str, category: AppCategory, hidden: &[String]) -> Vec<AppItem> {
    let q = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, AppItem)> = apps
        .iter()
        .filter(|a| !hidden.iter().any(|h| h.eq_ignore_ascii_case(&a.id)))
        .filter(|a| category == AppCategory::All || app_category(&a.name) == category)
        .filter_map(|a| app_rank(&a.name, &q).map(|r| (r, a.clone())))
        .collect();
    ranked.sort_by(|(ra, a), (rb, b)| {
        ra.cmp(rb).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    ranked.into_iter().map(|(_, a)| a).collect()
}

/// Pure filter over `AppCategory::All`.
pub fn filter_apps(apps: &[AppItem], query: &str, hidden: &[String]) -> Vec<AppItem> {
    filter_apps_in(apps, query, AppCategory::All, hidden)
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
            if let Ok(mut cache) = APP_CACHE.lock() {
                *cache = list.clone();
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
    panel_w: f32,
    panel_h: f32,
    all: Vec<AppItem>,
    filtered: Vec<AppItem>,
    hidden: Vec<String>,
    category: AppCategory,
    query: String,
    selected: usize,
    kb_active: bool,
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
        _side: Side,
        parent_hwnd: HWND,
    ) -> Result<Self> {
        register_class();
        let hinst = unsafe { GetModuleHandleW(None) }?;
        let (panel_w, panel_h) = panel_dip(mon.rect, mon.scale);
        let w = (panel_w * mon.scale).round() as i32;
        let h = (panel_h * mon.scale).round() as i32;
        let margin = (12.0 * mon.scale).round() as i32;
        let x = (mon.rect.left + (mon.rect.width() - w) / 2).clamp(mon.rect.left + margin, (mon.rect.right - w - margin).max(mon.rect.left));
        let y = (mon.rect.top + (mon.rect.height() - h) / 2 - (24.0 * mon.scale).round() as i32)
            .clamp(mon.rect.top + margin, (mon.rect.bottom - h - margin).max(mon.rect.top));
        let r = RectI { left: x, top: y, right: x + w, bottom: y + h };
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
        let cached = APP_CACHE.lock().map(|g| g.clone()).unwrap_or_default();
        let hidden = load_hidden();
        let mut lp = Self {
            hwnd,
            visual,
            bar,
            mon: mon.clone(),
            panel_w,
            panel_h,
            all: cached,
            filtered: Vec::new(),
            hidden,
            category: AppCategory::All,
            query: String::new(),
            selected: 0,
            kb_active: false,
            hover: None,
            scroll: 0.0,
            icons: HashMap::new(),
            context_idx: None,
        };
        lp.refilter();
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

    fn view_top() -> f32 {
        PAD + SEARCH_H + 12.0 + CHIP_H + 14.0
    }

    fn view_height(&self) -> f32 {
        (self.panel_h - Self::view_top() - PAD).max(CELL_H)
    }

    fn refilter(&mut self) {
        self.filtered = filter_apps_in(&self.all, &self.query, self.category, &self.hidden);
        if self.selected >= self.filtered.len() {
            self.selected = self.filtered.len().saturating_sub(1);
        }
        let (_, max_s) = grid_bounds(self.filtered.len(), COLS, self.view_height());
        self.scroll = self.scroll.clamp(0.0, max_s);
    }

    fn tile_rect(&self, idx: usize) -> RectF {
        let col_w = (self.panel_w - PAD * 2.0) / COLS as f32;
        let col = idx % COLS;
        let row = idx / COLS;
        let cell = RectF {
            x: PAD + col as f32 * col_w,
            y: Self::view_top() + row as f32 * CELL_H - self.scroll,
            w: col_w,
            h: CELL_H,
        };
        RectF { x: cell.x + 4.0, y: cell.y + 3.0, w: cell.w - 8.0, h: cell.h - 6.0 }
    }

    fn hit_grid(&self, px: f32, py: f32) -> Option<usize> {
        let grid_y = Self::view_top();
        if py >= grid_y && px >= PAD && px <= self.panel_w - PAD {
            let col_w = (self.panel_w - PAD * 2.0) / COLS as f32;
            let col = ((px - PAD) / col_w).floor() as usize;
            let row = ((py - grid_y + self.scroll) / CELL_H).floor() as usize;
            let idx = row * COLS + col;
            (idx < self.filtered.len()).then_some(idx)
        } else {
            None
        }
    }

    /// Handles a forwarded input message; returns `LaunchpadEvent` when Launchpad should close, launch, or pin.
    pub fn handle_input(&mut self, msg: u32, wp: usize, lp: isize, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> LaunchpadEvent {
        let view_h = self.view_height();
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
                if next != self.selected || !self.kb_active {
                    self.selected = next;
                    self.kb_active = true;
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
                    self.kb_active = true;
                    self.scroll = 0.0;
                    self.refilter();
                    self.redraw(dev, text, theme);
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (wp >> 16) as u16 as i16;
                let (_, max_s) = grid_bounds(self.filtered.len(), COLS, view_h);
                self.scroll = (self.scroll - (delta as f32 / 120.0) * 56.0).clamp(0.0, max_s);
                self.redraw(dev, text, theme);
            }
            WM_MOUSEMOVE => {
                let px = (lp & 0xFFFF) as i16 as f32 / self.mon.scale;
                let py = ((lp >> 16) & 0xFFFF) as i16 as f32 / self.mon.scale;
                let next = self.hit_grid(px, py);
                if next != self.hover {
                    self.hover = next;
                    self.redraw(dev, text, theme);
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let px = (lp & 0xFFFF) as i16 as f32 / self.mon.scale;
                let py = ((lp >> 16) & 0xFFFF) as i16 as f32 / self.mon.scale;
                if msg == WM_LBUTTONUP {
                    for (cat, r) in category_chips(self.panel_w, PAD + SEARCH_H + 12.0) {
                        if r.contains(px, py) {
                            self.category = cat;
                            self.selected = 0;
                            self.scroll = 0.0;
                            self.refilter();
                            self.redraw(dev, text, theme);
                            return LaunchpadEvent::None;
                        }
                    }
                }
                if let Some(ci) = self.context_idx {
                    let bar_y = self.panel_h - 38.0;
                    if py >= bar_y {
                        if let Some(app) = self.filtered.get(ci).cloned() {
                            if px < self.panel_w * 0.5 {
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
                if let Some(idx) = self.hit_grid(px, py)
                    && let Some(app) = self.filtered.get(idx)
                {
                    if msg == WM_LBUTTONUP && self.hover == Some(idx) && pin_button_rect(self.tile_rect(idx)).contains(px, py) {
                        return LaunchpadEvent::Pin(app.id.clone());
                    }
                    if msg == WM_RBUTTONUP {
                        self.context_idx = Some(idx);
                        self.selected = idx;
                        self.kb_active = true;
                        self.redraw(dev, text, theme);
                    } else {
                        return LaunchpadEvent::Launch(app.id.clone());
                    }
                }
            }
            _ => {}
        }
        LaunchpadEvent::None
    }

    pub fn redraw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let s = self.mon.scale;
        let view_y = Self::view_top();
        let view_h = self.view_height();
        let first_row = (self.scroll / CELL_H).floor().max(0.0) as usize;
        let last_row = ((self.scroll + view_h) / CELL_H).ceil().max(0.0) as usize;
        let start_i = first_row * COLS;
        let end_i = ((last_row + 1) * COLS).min(self.filtered.len());
        let icon_px = icons::native_icon_px(ICON_DIP, s);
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
        let panel_w = self.panel_w;
        let panel_h = self.panel_h;
        let category = self.category;
        let query = self.query.clone();
        let hover = self.hover;
        let kb_active = self.kb_active;
        let selected = self.selected;
        let scroll = self.scroll;
        let context_idx = self.context_idx;
        let filtered = &self.filtered;
        let all_empty = self.all.is_empty();
        let _ = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, s, |p| {
            paint_launchpad(
                p,
                panel_w,
                panel_h,
                &query,
                category,
                filtered,
                all_empty,
                start_i,
                end_i,
                scroll,
                hover,
                kb_active,
                selected,
                context_idx,
                |id| self.icons.get(id),
            );
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_launchpad<'a>(
    p: &mut Painter,
    panel_w: f32,
    panel_h: f32,
    query: &str,
    category: AppCategory,
    filtered: &[AppItem],
    all_empty: bool,
    start_i: usize,
    end_i: usize,
    scroll: f32,
    hover: Option<usize>,
    kb_active: bool,
    selected: usize,
    context_idx: Option<usize>,
    icon_for: impl Fn(&str) -> Option<&'a ID2D1Bitmap1>,
) {
    let theme = p.theme.clone();
    let body = RectF { x: 0.0, y: 0.0, w: panel_w, h: panel_h };
    if !crate::winver::is_11() {
        p.round_rect(body, RADIUS, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xEC));
    }
    p.sheen(body, RADIUS, theme.text, 0x16);
    p.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: panel_w - 1.0, h: panel_h - 1.0 }, RADIUS, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x34));

    // Centred floating "Applications" search pill at top.
    let pill_w = (panel_w * 0.54).clamp(320.0, 620.0);
    let sr = RectF { x: (panel_w - pill_w) * 0.5, y: PAD, w: pill_w, h: SEARCH_H };
    p.round_rect(sr, SEARCH_H * 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
    p.round_rect_stroke(sr, SEARCH_H * 0.5, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x2E));
    p.icon('\u{E721}', RectF { x: sr.x + 14.0, y: sr.y, w: 18.0, h: sr.h }, 14.0, theme.subtext);
    let placeholder = if query.is_empty() { tr("Applications") } else { query };
    let scol = if query.is_empty() { theme.subtext } else { theme.text };
    p.text(placeholder, RectF { x: sr.x + 40.0, w: sr.w - 54.0, ..sr }, &TextStyle { size: 14.0, color: scol, ..TextStyle::default() });

    // Category chips row.
    for (cat, r) in category_chips(panel_w, PAD + SEARCH_H + 12.0) {
        let active = cat == category;
        let bg = if active { theme.text } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14) };
        let fg = if active { theme.tint } else { theme.text };
        p.round_rect(r, CHIP_H * 0.5, bg);
        p.text(tr(cat.label()), r, &TextStyle { size: 11.5, weight: if active { 600 } else { 400 }, color: fg, align: Align::Center, ellipsis: true, ..TextStyle::default() });
    }

    let view_y = Launchpad::view_top();
    let view_h = (panel_h - view_y - PAD).max(CELL_H);
    let clip_r = RectF { x: PAD, y: view_y, w: panel_w - PAD * 2.0, h: view_h };
    let col_w = (panel_w - PAD * 2.0) / COLS as f32;
    p.push_clip(clip_r);
    if all_empty {
        p.text(tr("Loading..."), clip_r, &TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    } else if filtered.is_empty() {
        p.text(tr("No matching apps"), clip_r, &TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    } else {
        for idx in start_i..end_i {
            let app = &filtered[idx];
            let col = idx % COLS;
            let row = idx / COLS;
            let cell = RectF {
                x: PAD + col as f32 * col_w,
                y: view_y + row as f32 * CELL_H - scroll,
                w: col_w,
                h: CELL_H,
            };
            let tile = RectF { x: cell.x + 4.0, y: cell.y + 3.0, w: cell.w - 8.0, h: cell.h - 6.0 };
            if kb_active && idx == selected {
                p.round_rect(tile, 12.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x26));
                p.round_rect_stroke(tile, 12.0, 1.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x60));
            } else if hover == Some(idx) {
                p.round_rect(tile, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1A));
                let plus = pin_button_rect(tile);
                p.round_rect(plus, 10.0, theme.accent);
                p.text("+", plus, &TextStyle { size: 13.0, weight: 700, color: Rgba(0xFF, 0xFF, 0xFF, 0xFF), align: Align::Center, ..TextStyle::default() });
            }
            let ir = RectF { x: cell.x + (cell.w - ICON_DIP) * 0.5, y: cell.y + 12.0, w: ICON_DIP, h: ICON_DIP };
            if let Some(bmp) = icon_for(&app.id) {
                p.crisp_image(bmp, ir);
            } else {
                p.icon('\u{E71D}', ir, 32.0, theme.text);
            }
            let lr = RectF { x: cell.x + 4.0, y: cell.y + 60.0, w: cell.w - 8.0, h: 28.0 };
            p.text(&app.name, lr, &TextStyle { size: 11.0, color: theme.text, align: Align::Center, ellipsis: true, ..TextStyle::default() });
        }
    }
    p.pop_clip();

    if let Some(ci) = context_idx
        && let Some(app) = filtered.get(ci)
    {
        let bar = RectF { x: PAD, y: panel_h - 38.0, w: panel_w - PAD * 2.0, h: 28.0 };
        p.round_rect(bar, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x22));
        let left = RectF { w: bar.w * 0.5, ..bar };
        let right = RectF { x: bar.x + bar.w * 0.5, w: bar.w * 0.5, ..bar };
        p.text(&format!("{}: {}", tr("Pin"), app.name), left, &TextStyle { size: 11.0, weight: 600, color: theme.accent, align: Align::Center, ellipsis: true, ..TextStyle::default() });
        p.text(tr("Hide"), right, &TextStyle { size: 11.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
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
    fn category_filtering_and_panel_scaling_work_across_screen_sizes() {
        let all = vec![
            item("Visual Studio Code", "vsc"),
            item("Xbox", "xbox"),
            item("Calculator", "calc"),
        ];
        assert_eq!(app_category("Visual Studio Code"), AppCategory::Developer);
        assert_eq!(app_category("Xbox"), AppCategory::Games);
        assert_eq!(filter_apps_in(&all, "", AppCategory::Developer, &[]).len(), 1);

        let (w1080, h1080) = panel_dip(RectI { left: 0, top: 0, right: 1920, bottom: 1080 }, 1.0);
        assert_eq!((w1080, h1080), (1040.0, 680.0));
        let (w768, h768) = panel_dip(RectI { left: 0, top: 0, right: 1366, bottom: 768 }, 1.0);
        assert!(w768 <= 1040.0 && h768 < 680.0);

        let tile = RectF { x: 20.0, y: 100.0, w: 120.0, h: 90.0 };
        let plus = pin_button_rect(tile);
        assert!(plus.contains(plus.x + 2.0, plus.y + 2.0));
    }

    #[test]
    fn move_selection_navigates_grid_safely() {
        assert_eq!(move_selection(0, 12, COLS, VK_RIGHT.0), 1);
        assert_eq!(move_selection(1, 12, COLS, VK_DOWN.0), 8);
        assert_eq!(move_selection(8, 12, COLS, VK_UP.0), 1);
        assert_eq!(move_selection(0, 12, COLS, VK_LEFT.0), 0);
        assert_eq!(move_selection(11, 12, COLS, VK_DOWN.0), 11);
    }

    #[test]
    #[ignore = "Phase 2 Launchpad picture"]
    fn picture_launchpad() {
        use crate::ui::painter::shot;
        let apps = vec![
            item("Visual Studio Code", "vsc"),
            item("Google Chrome", "chr"),
            item("Windows Terminal", "wt"),
            item("File Explorer", "exp"),
            item("Calculator", "calc"),
            item("Spotify", "spo"),
            item("Discord", "dis"),
            item("Blender", "ble"),
            item("Steam", "stm"),
            item("Notepad", "not"),
        ];
        shot::clear("launchpad", TARGET_W as u32, TARGET_H as u32, |p| {
            let ic = shot::app_icon(p, 44, '\u{E71D}', Rgba(0x3B, 0x82, 0xF6, 0xFF));
            paint_launchpad(
                p,
                TARGET_W,
                TARGET_H,
                "",
                AppCategory::All,
                &apps,
                false,
                0,
                apps.len(),
                0.0,
                Some(0),
                false,
                0,
                None,
                |_| Some(&ic),
            );
        });
    }
}
