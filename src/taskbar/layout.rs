//! Pure layout of one dock: Start and the app icons, a divider, then the
//! status items in the chosen order and the Show desktop strip.
//!
//! A dock lays out along its length: left to right on a bottom or top
//! dock, top to bottom on a left or right one. Below, "along" sizes are
//! measured that way; every cell spans the dock's full thickness, and
//! positions are relative to the dock's own corner.

use crate::config::{DEFAULT_STATUS_ORDER, StatusItem};
use crate::layout::RectF;

/// Space before the first cell and after the last.
pub const DOCK_PAD: f32 = 6.0;
pub const BUTTON_W: f32 = 36.0;
/// The slot holding the thin line between the apps and the rest.
pub const DIVIDER: f32 = 13.0;
pub const CHEVRON_W: f32 = 26.0;
pub const TRAY_W: f32 = 30.0;
/// Battery icon and percentage, side by side (stacked on a vertical dock).
pub const BATTERY_LEN: f32 = 62.0;
pub const BATTERY_LEN_V: f32 = 40.0;
/// Time over date (the short two-line clock on a vertical dock).
pub const CLOCK_LEN: f32 = 74.0;
pub const CLOCK_LEN_V: f32 = 40.0;
/// The keyboard language: three letters over two (one line down a side).
pub const LANG_LEN: f32 = 48.0;
pub const LANG_LEN_V: f32 = 36.0;
/// The network's speed beside its icon (under it down a side), when it
/// always shows.
pub const SPEED_LEN: f32 = 46.0;
pub const SPEED_LEN_V: f32 = 34.0;
/// The speed on its own, with the network icon turned off.
pub const SPEED_ALONE_LEN: f32 = 52.0;
/// The strip that shows the desktop, at the very end.
pub const DESKTOP_W: f32 = 22.0;

/// Where everything on one dock goes (DIPs, from the dock's corner).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DockParts {
    /// The dock's length.
    pub len: f32,
    pub start: RectF,
    /// Launchpad button after Start, when enabled.
    pub launchpad: Option<RectF>,
    /// None when it's switched off.
    pub search: Option<RectF>,
    pub tasks: Vec<RectF>,
    /// Shown when not every app fits; lists the rest.
    pub more: Option<RectF>,
    pub divider: RectF,
    /// The "^" button for tray icons kept off the dock.
    pub chevron: Option<RectF>,
    pub tray: Vec<RectF>,
    /// None on a PC without a microphone, or when it's switched off.
    pub mic: Option<RectF>,
    /// Only with more than one keyboard language.
    pub lang: Option<RectF>,
    /// The network: its speed on a click.
    pub net: Option<RectF>,
    /// The speaker: its level, the volume on a click (#37).
    pub sound: Option<RectF>,
    /// Quick settings, on a PC without a battery.
    pub quick: Option<RectF>,
    /// None on a PC without a battery.
    pub battery: Option<RectF>,
    /// Only when it's switched on (the notch shows the time too).
    pub clock: Option<RectF>,
    /// Minimised window thumbnail cells, before Recycle Bin / Show desktop.
    pub min_thumbs: Vec<RectF>,
    /// The Recycle Bin cell, before Show desktop.
    pub trash: Option<RectF>,
    /// The "Show desktop" strip, when it's switched on.
    pub desktop: Option<RectF>,
}

/// What a dock holds besides Start.
#[derive(Clone, Copy, Debug)]
pub struct Contents {
    /// Start's button switched off: it takes no room (#40).
    pub no_start: bool,
    pub launchpad: bool,
    pub search: bool,
    pub tasks: usize,
    pub tray: usize,
    pub chevron: bool,
    pub mic: bool,
    pub lang: bool,
    /// The network's icon.
    pub net: bool,
    /// The network's speed always shows: beside its icon, or alone.
    pub net_speed: bool,
    pub sound: bool,
    pub quick: bool,
    pub battery: bool,
    pub clock: bool,
    pub min_thumbs: usize,
    pub trash: bool,
    pub desktop: bool,
    pub status_order: [StatusItem; 8],
}

impl Contents {
    const EMPTY: Self = Self {
        no_start: false, launchpad: false, search: false, tasks: 0, tray: 0, chevron: false,
        mic: false, lang: false, net: false, net_speed: false, sound: false,
        quick: false, battery: false, clock: false, min_thumbs: 0, trash: false, desktop: false,
        status_order: DEFAULT_STATUS_ORDER,
    };
}

impl Default for Contents {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Lays out a dock `thick` DIPs thick that may be at most `max_len` long,
/// with Start's and the apps' buttons `button` long.
pub fn layout_dock(thick: f32, max_len: f32, vertical: bool, contents: Contents, button: f32) -> DockParts {
    let Contents { no_start, launchpad, search, tasks, tray, chevron, mic, lang, net, net_speed, sound, quick, battery, clock, min_thumbs, trash, desktop, status_order } = contents;
    // The status area grows with the apps' icons, so the tray and the rest
    // stay in the same proportion to them.
    let k = button / BUTTON_W;
    let (chevron_w, tray_w) = (CHEVRON_W * k, TRAY_W * k);
    let cell = |at: f32, size: f32| {
        if vertical { RectF { x: 0.0, y: at, w: thick, h: size } } else { RectF { x: at, y: 0.0, w: size, h: thick } }
    };
    let (battery_len, clock_len) = if vertical { (BATTERY_LEN_V, CLOCK_LEN_V) } else { (BATTERY_LEN, CLOCK_LEN) };
    let (battery_len, clock_len) = (battery_len * k, clock_len * k);
    let battery_len = if battery { battery_len } else { 0.0 };
    let clock_len = if clock { clock_len } else { 0.0 };
    // With nothing after it, there is nothing to divide.
    let divider_len = if tray > 0 || chevron || mic || lang || net || sound || quick || battery || clock || min_thumbs > 0 || trash || desktop { DIVIDER } else { 0.0 };
    let trash_len = if trash { tray_w } else { 0.0 };
    let desktop_len = if desktop { DESKTOP_W } else { 0.0 };
    let mic_len = if mic { tray_w } else { 0.0 };
    let net_len = match (net, net_speed, vertical) {
        (_, false, _) => tray_w,
        (true, true, false) => tray_w + SPEED_LEN * k,
        (true, true, true) => tray_w + SPEED_LEN_V * k,
        (false, true, false) => SPEED_ALONE_LEN * k,
        (false, true, true) => SPEED_LEN_V * k,
    };
    let net = net || net_speed;
    let icons_len = if net { net_len } else { 0.0 } + tray_w * (usize::from(sound) + usize::from(quick)) as f32;
    let lang_len = match (lang, vertical) {
        (false, _) => 0.0,
        (true, false) => LANG_LEN * k,
        (true, true) => LANG_LEN_V * k,
    };
    let tail = divider_len + if chevron { chevron_w } else { 0.0 } + tray_w * tray as f32 + mic_len + lang_len + icons_len + battery_len + clock_len + trash_len + desktop_len;
    let launchpad_len = if launchpad { button } else { 0.0 };
    let search_len = if search { button } else { 0.0 };
    let start_len = if no_start { 0.0 } else { button };
    let fixed = DOCK_PAD + start_len + launchpad_len + search_len + tail + DOCK_PAD;

    // When the apps don't fit, keep a slot for "more".
    let (shown, more) = if fixed + button * tasks as f32 <= max_len {
        (tasks, false)
    } else {
        ((((max_len - fixed - button) / button).floor().max(0.0) as usize).min(tasks), true)
    };
    let used_tasks = button * shown as f32 + if more { button } else { 0.0 };
    let spare = (max_len - fixed - used_tasks).max(0.0);
    let shown_thumbs = min_thumbs.min((spare / tray_w).floor().max(0.0) as usize);

    let mut at = DOCK_PAD;
    let mut take = |size: f32| {
        let r = cell(at, size);
        at += size;
        r
    };
    let start = take(start_len);
    let launchpad = launchpad.then(|| take(launchpad_len));
    let search = search.then(|| take(search_len));
    let task_cells = (0..shown).map(|_| take(button)).collect();
    let more = more.then(|| take(button));
    let divider = take(divider_len);
    let mut parts = DockParts { start, launchpad, search, tasks: task_cells, more, divider, ..DockParts::default() };
    for item in status_order {
        match item {
            StatusItem::Tray => {
                parts.chevron = chevron.then(|| take(chevron_w));
                parts.tray = (0..tray).map(|_| take(tray_w)).collect();
            }
            StatusItem::Mic => parts.mic = mic.then(|| take(mic_len)),
            StatusItem::Language => parts.lang = lang.then(|| take(lang_len)),
            StatusItem::Network => parts.net = net.then(|| take(net_len)),
            StatusItem::Sound => parts.sound = sound.then(|| take(tray_w)),
            StatusItem::Quick => parts.quick = quick.then(|| take(tray_w)),
            StatusItem::Battery => parts.battery = battery.then(|| take(battery_len)),
            StatusItem::Clock => parts.clock = clock.then(|| take(clock_len)),
        }
    }
    parts.min_thumbs = (0..shown_thumbs).map(|_| take(tray_w)).collect();
    parts.trash = trash.then(|| take(tray_w));
    parts.desktop = desktop.then(|| take(desktop_len));
    parts.len = at + DOCK_PAD;
    parts
}

/// The same dock stretched to `span` (DIP): Start and the apps
/// centred on it, and from the divider on at its far end, as Windows'
/// taskbar has them. Apps that can't be centred stop before the divider.
/// Down a side dock with `top`, Start and the apps stay at the top instead,
/// and new apps are added below the last one, so no gap opens above them.
pub fn stretch(parts: &DockParts, span: f32, vertical: bool, top: bool) -> DockParts {
    let room = span - parts.len;
    if room <= 0.0 {
        return parts.clone();
    }
    let along = |r: &RectF| if vertical { (r.y, r.h) } else { (r.x, r.w) };
    let last = parts.more.or(parts.tasks.last().copied()).unwrap_or(parts.start);
    let (from, _) = along(&parts.start);
    let (at, len) = along(&last);
    let head = if vertical && top { 0.0 } else { ((span - from - (at + len)) / 2.0).clamp(0.0, room) };
    let shift = |by: f32| move |r: RectF| if vertical { RectF { y: r.y + by, ..r } } else { RectF { x: r.x + by, ..r } };
    let (h, t) = (shift(head), shift(room));
    DockParts {
        len: span,
        start: h(parts.start),
        launchpad: parts.launchpad.map(h),
        search: parts.search.map(h),
        tasks: parts.tasks.iter().copied().map(h).collect(),
        more: parts.more.map(h),
        divider: t(parts.divider),
        chevron: parts.chevron.map(t),
        tray: parts.tray.iter().copied().map(t).collect(),
        mic: parts.mic.map(t),
        lang: parts.lang.map(t),
        net: parts.net.map(t),
        sound: parts.sound.map(t),
        quick: parts.quick.map(t),
        battery: parts.battery.map(t),
        clock: parts.clock.map(t),
        min_thumbs: parts.min_thumbs.iter().copied().map(t).collect(),
        trash: parts.trash.map(t),
        desktop: parts.desktop.map(t),
    }
}

impl DockParts {
    /// The same parts with every cell moved by (`dx`, `dy`): from the dock's
    /// corner to its place in a larger window.
    pub fn moved(&self, dx: f32, dy: f32) -> DockParts {
        let m = |r: RectF| RectF { x: r.x + dx, y: r.y + dy, ..r };
        DockParts {
            len: self.len,
            start: m(self.start),
            launchpad: self.launchpad.map(m),
            search: self.search.map(m),
            tasks: self.tasks.iter().copied().map(m).collect(),
            more: self.more.map(m),
            divider: m(self.divider),
            chevron: self.chevron.map(m),
            tray: self.tray.iter().copied().map(m).collect(),
            mic: self.mic.map(m),
            lang: self.lang.map(m),
            net: self.net.map(m),
            sound: self.sound.map(m),
            quick: self.quick.map(m),
            battery: self.battery.map(m),
            clock: self.clock.map(m),
            min_thumbs: self.min_thumbs.iter().copied().map(m).collect(),
            trash: self.trash.map(m),
            desktop: self.desktop.map(m),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar::bar::{BarHit, hit_at, hits_of};

    /// Just the battery and the clock.
    const ENDS: Contents = Contents { battery: true, clock: true, ..Contents::EMPTY };

    fn all_status_items() -> Contents {
        Contents {
            tray: 2, chevron: true, mic: true, lang: true, net: true, net_speed: true,
            sound: true, quick: true, battery: true, clock: true, desktop: true, ..Contents::default()
        }
    }

    #[test]
    fn the_default_order_keeps_every_status_item_in_its_old_place() {
        let all = all_status_items();
        for vertical in [false, true] {
            let p = layout_dock(48.0, 900.0, vertical, all, BUTTON_W);
            let empty = Contents { status_order: crate::config::resolved_status_order(&[]), ..all };
            assert_eq!(layout_dock(48.0, 900.0, vertical, empty, BUTTON_W), p);
            let cells = [
                p.start, p.divider, p.chevron.unwrap(), p.tray[0], p.tray[1], p.mic.unwrap(),
                p.lang.unwrap(), p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap(),
                p.battery.unwrap(), p.clock.unwrap(), p.desktop.unwrap(),
            ];
            if vertical {
                assert_eq!(cells.map(|r| r.y), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 207.0, 271.0, 301.0, 331.0, 371.0, 411.0]);
                assert_eq!(p.len, 439.0);
            } else {
                assert_eq!(cells.map(|r| r.x), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 219.0, 295.0, 325.0, 355.0, 417.0, 491.0]);
                assert_eq!(p.len, 519.0);
            }
        }
    }

    #[test]
    fn status_items_grow_with_the_icon_size() {
        for vertical in [false, true] {
            let normal = layout_dock(48.0, 2000.0, vertical, all_status_items(), BUTTON_W);
            let bigger = layout_dock(48.0, 2000.0, vertical, all_status_items(), BUTTON_W * 1.5);
            let lengths = |p: &DockParts| {
                let len = |r: RectF| if vertical { r.h } else { r.w };
                [
                    len(p.chevron.unwrap()), len(p.tray[0]), len(p.mic.unwrap()),
                    len(p.lang.unwrap()), len(p.net.unwrap()), len(p.sound.unwrap()),
                    len(p.quick.unwrap()), len(p.battery.unwrap()), len(p.clock.unwrap()),
                ]
            };
            assert_eq!(lengths(&bigger), lengths(&normal).map(|l| l * 1.5), "vertical={vertical}");
            let len = |r: RectF| if vertical { r.h } else { r.w };
            assert_eq!(len(bigger.desktop.unwrap()), len(normal.desktop.unwrap()));
        }
    }
    fn reordered_dock(vertical: bool) -> DockParts {
        use StatusItem::*;
        let status_order = [Clock, Quick, Battery, Sound, Tray, Network, Language, Mic];
        layout_dock(48.0, 900.0, vertical, Contents { status_order, ..all_status_items() }, BUTTON_W)
    }

    fn reordered_cells(p: &DockParts) -> [(RectF, BarHit); 11] {
        [
            (p.clock.unwrap(), BarHit::Clock),
            (p.quick.unwrap(), BarHit::Quick),
            (p.battery.unwrap(), BarHit::Battery),
            (p.sound.unwrap(), BarHit::Sound),
            (p.chevron.unwrap(), BarHit::Chevron),
            (p.tray[0], BarHit::Tray(0)),
            (p.tray[1], BarHit::Tray(1)),
            (p.net.unwrap(), BarHit::Net),
            (p.lang.unwrap(), BarHit::Lang),
            (p.mic.unwrap(), BarHit::Mic),
            (p.desktop.unwrap(), BarHit::Desktop),
        ]
    }

    #[test]
    fn reordered_cells_fit_together_from_the_divider_to_the_desktop_strip() {
        for vertical in [false, true] {
            let p = reordered_dock(vertical);
            let lengths = if vertical {
                [40.0, 30.0, 40.0, 30.0, 26.0, 30.0, 30.0, 64.0, 36.0, 30.0, 22.0]
            } else {
                [74.0, 30.0, 62.0, 30.0, 26.0, 30.0, 30.0, 76.0, 48.0, 30.0, 22.0]
            };
            let mut at = if vertical { p.divider.y + p.divider.h } else { p.divider.x + p.divider.w };
            for ((r, hit), len) in reordered_cells(&p).into_iter().zip(lengths) {
                let expected = if vertical {
                    RectF { x: 0.0, y: at, w: 48.0, h: len }
                } else {
                    RectF { x: at, y: 0.0, w: len, h: 48.0 }
                };
                assert_eq!(r, expected, "{hit:?}");
                at += len;
            }
            assert_eq!(p.len, at + DOCK_PAD);
            assert_eq!(p.len, if vertical { 439.0 } else { 519.0 });
        }
    }

    #[test]
    fn stretching_moves_every_reordered_cell_with_the_divider() {
        for vertical in [false, true] {
            let fit = reordered_dock(vertical);
            let full = stretch(&fit, fit.len + 100.0, vertical, false);
            let shifted = if vertical { fit.moved(0.0, 100.0) } else { fit.moved(100.0, 0.0) };
            assert_eq!(full.len, fit.len + 100.0);
            assert_eq!(full.divider, shifted.divider);
            assert_eq!(reordered_cells(&full), reordered_cells(&shifted));
        }
    }

    #[test]
    fn clicks_follow_each_reordered_status_item_on_either_axis() {
        for vertical in [false, true] {
            let p = reordered_dock(vertical);
            let hits = hits_of(&p);
            for (r, hit) in reordered_cells(&p) {
                assert_eq!(hit_at(&hits, r.x, r.y), Some(hit));
                assert_eq!(hit_at(&hits, r.x + r.w / 2.0, r.y + r.h / 2.0), Some(hit));
            }
            let end = p.len - 0.5;
            let (x, y) = if vertical { (24.0, end) } else { (end, 24.0) };
            assert_eq!(hit_at(&hits, x, y), Some(BarHit::Desktop));
        }
    }

    #[test]
    fn the_show_desktop_strip_ends_the_dock() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let with = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..all }, BUTTON_W);
        let d = with.desktop.expect("the strip");
        assert_eq!(with.len, without.len + DESKTOP_W);
        assert_eq!((d.x, d.w, d.h), (with.len - DOCK_PAD - DESKTOP_W, DESKTOP_W, 48.0));
        assert_eq!(without.desktop, None);
        // On its own it still has a divider before it.
        let alone = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(alone.divider.w, DIVIDER);
        // Down a side dock it ends the column.
        let v = layout_dock(48.0, 900.0, true, Contents { desktop: true, ..all }, BUTTON_W).desktop.unwrap();
        assert_eq!((v.w, v.h), (48.0, DESKTOP_W));
    }

    #[test]
    fn trash_sits_before_desktop_without_pushing_status_items() {
        let with = layout_dock(48.0, 1536.0, false, Contents { clock: true, trash: true, desktop: true, ..Contents::default() }, BUTTON_W);
        let t = with.trash.expect("trash");
        let c = with.clock.expect("clock");
        let d = with.desktop.expect("desktop");
        assert!(t.x >= c.x + c.w - 0.01);
        assert!(t.x + t.w <= d.x + 0.01);
    }

    #[test]
    fn the_keyboard_language_sits_between_the_microphone_and_the_battery() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let with = layout_dock(48.0, 1536.0, false, Contents { lang: true, ..all }, BUTTON_W);
        let l = with.lang.expect("the language");
        assert_eq!(with.len, without.len + LANG_LEN);
        assert_eq!((l.x, l.w), (219.0 + TRAY_W, LANG_LEN));
        assert_eq!(with.battery.map(|b| b.x), without.battery.map(|b| b.x + LANG_LEN));
        assert_eq!(without.lang, None);
        assert_eq!(with.moved(10.0, 0.0).lang.map(|m| m.x), Some(l.x + 10.0));
        let v = layout_dock(48.0, 900.0, true, Contents { lang: true, ..all }, BUTTON_W).lang.unwrap();
        assert_eq!((v.w, v.h), (48.0, LANG_LEN_V));
    }

    #[test]
    fn a_full_width_dock_keeps_its_apps_centred_and_the_rest_at_the_end() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, lang: true, desktop: true, ..ENDS };
        let fit = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let full = stretch(&fit, 1536.0, false, true);
        assert_eq!(full.len, 1536.0);
        // Start and the apps, centred on the dock.
        let (head_start, head_end) = (full.start.x, full.tasks[2].x + full.tasks[2].w);
        assert!(((head_start + head_end) / 2.0 - 768.0).abs() < 0.01);
        assert_eq!(full.tasks[0].x - full.start.x, fit.tasks[0].x - fit.start.x);
        // The tray and the rest, at the end, as they were laid out.
        let end = full.desktop.unwrap();
        assert_eq!(end.x + end.w, 1536.0 - DOCK_PAD);
        assert_eq!(full.clock.unwrap().x - full.divider.x, fit.clock.unwrap().x - fit.divider.x);
        // Down a side, the same along its length, with Start at the top.
        let fit_v = layout_dock(48.0, 900.0, true, all, BUTTON_W);
        let v = stretch(&fit_v, 900.0, true, true);
        assert_eq!(v.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
        assert_eq!(v.start.x, 0.0);
        assert_eq!(v.start.y, DOCK_PAD);
        assert_eq!(v.tasks[2].y, fit_v.tasks[2].y);
        // Centred instead, when asked: the same block, moved to the middle.
        let c = stretch(&fit_v, 900.0, true, false);
        assert!(c.start.y > DOCK_PAD);
        assert_eq!(c.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
    }

    #[test]
    fn centred_down_a_side_the_block_stays_in_the_middle_as_apps_are_added() {
        for tasks in 1..=12 {
            let fit = layout_dock(48.0, 900.0, true, Contents { tasks, ..ENDS }, BUTTON_W);
            let full = stretch(&fit, 900.0, true, false);
            let last = full.more.or(full.tasks.last().copied()).unwrap();
            let centre = (full.start.y + last.y + last.h) / 2.0;
            assert!((centre - 450.0).abs() < 0.01, "{tasks} apps: centre at {centre}");
        }
    }

    #[test]
    fn a_dock_with_no_room_to_stretch_stays_as_it_is() {
        let fit = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
        assert_eq!(stretch(&fit, fit.len, false, true), fit);
        assert_eq!(stretch(&fit, fit.len - 50.0, false, true), fit);
        // Apps too many to centre: they stop before the tray, never on it.
        let crowded = layout_dock(48.0, 400.0, false, Contents { search: false, tasks: 7, ..ENDS }, BUTTON_W);
        let full = stretch(&crowded, crowded.len + 10.0, false, true);
        let last = full.tasks.last().unwrap();
        assert!(last.x + last.w <= full.divider.x + 0.01);
    }

    #[test]
    fn the_network_and_quick_settings_buttons_sit_before_the_battery() {
        let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
        let (net, quick, battery) = (p.net.unwrap(), p.quick.unwrap(), p.battery.unwrap());
        assert_eq!((net.w, quick.w), (TRAY_W, TRAY_W));
        assert_eq!((net.x + net.w, quick.x + quick.w), (quick.x, battery.x));
        assert_eq!(p.len, layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).len + 2.0 * TRAY_W);
        let moved = stretch(&p, p.len + 100.0, false, true);
        assert_eq!(moved.net.map(|r| r.x), Some(net.x + 100.0));
    }

    #[test]
    fn the_network_widens_for_its_speed_only_when_that_is_on() {
        let off = layout_dock(48.0, 1536.0, false, Contents { net: true, ..ENDS }, BUTTON_W);
        let on = layout_dock(48.0, 1536.0, false, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W);
        assert_eq!(off.net.unwrap().w, TRAY_W);
        assert_eq!(on.net.unwrap().w, TRAY_W + SPEED_LEN);
        assert_eq!(on.len, off.len + SPEED_LEN);
        assert_eq!(on.net.map(|n| n.x + n.w), on.battery.map(|b| b.x));
        let v = layout_dock(48.0, 900.0, true, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
        assert_eq!((v.w, v.h), (48.0, TRAY_W + SPEED_LEN_V), "down a side, the speed goes under the icon");
        // Without the network icon the speed shows alone.
        let alone = layout_dock(48.0, 1536.0, false, Contents { net_speed: true, ..ENDS }, BUTTON_W);
        assert_eq!(alone.net.unwrap().w, SPEED_ALONE_LEN);
        assert_eq!(alone.len, off.len - TRAY_W + SPEED_ALONE_LEN);
        let v = layout_dock(48.0, 900.0, true, Contents { net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
        assert_eq!(v.h, SPEED_LEN_V);
    }

    #[test]
    fn the_sound_button_sits_right_after_the_network() {
        let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: true, quick: true, ..ENDS }, BUTTON_W);
        let (net, sound, quick) = (p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap());
        assert_eq!(sound.w, TRAY_W);
        assert_eq!((net.x + net.w, sound.x + sound.w), (sound.x, quick.x), "Wi-Fi, sound, then the rest, as Windows has them (#37)");
        let without = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
        assert_eq!((without.sound, without.len), (None, p.len - TRAY_W));
        let alone = layout_dock(48.0, 1536.0, false, Contents { sound: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(alone.divider.w, DIVIDER, "it needs the divider before it");
        assert_eq!(stretch(&p, p.len + 100.0, false, true).sound.map(|r| r.x), Some(sound.x + 100.0));
        assert_eq!(p.moved(5.0, 0.0).sound.map(|r| r.x), Some(sound.x + 5.0));
    }

    #[test]
    fn dock_is_as_long_as_its_contents() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let p = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        assert_eq!(p.len, 391.0);
        assert_eq!((p.start.x, p.tasks[2].x, p.divider.x, p.clock.map(|c| c.x)), (6.0, 114.0, 150.0, Some(311.0)));
        // The microphone sits between the tray icons and the battery.
        assert_eq!(p.mic.map(|m| (m.x, m.w)), Some((219.0, TRAY_W)));
        // Without the clock it ends after the battery.
        let p = layout_dock(48.0, 1536.0, false, Contents { clock: false, ..all }, BUTTON_W);
        assert_eq!((p.len, p.clock), (317.0, None));
        let p = layout_dock(48.0, 1536.0, false, Contents { mic: false, ..all }, BUTTON_W);
        assert_eq!((p.len, p.mic), (361.0, None));
    }

    #[test]
    fn without_start_the_apps_begin_at_the_edge() {
        let with = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, ..ENDS }, BUTTON_W);
        let without = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, no_start: true, ..ENDS }, BUTTON_W);
        assert_eq!(without.start.w, 0.0, "no room for it (#40)");
        assert_eq!(without.tasks[0].x, DOCK_PAD);
        assert_eq!(without.len, with.len - BUTTON_W);
    }

    #[test]
    fn search_comes_right_after_start_and_the_apps_make_room() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: true, tasks: 2, ..ENDS }, BUTTON_W);
        let without = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!((p.search.map(|s| s.x), p.tasks[0].x, p.len), (Some(42.0), 78.0, without.len + BUTTON_W));
        assert_eq!(p.moved(10.0, 0.0).search.map(|s| s.x), Some(52.0));
        // A full dock still ends at the side.
        let p = layout_dock(48.0, 600.0, false, Contents { search: true, tasks: 30, ..ENDS }, BUTTON_W);
        assert!(p.len <= 600.0 && p.more.is_some());
    }

    #[test]
    fn with_only_apps_there_is_no_divider() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..Contents::default() }, BUTTON_W);
        assert_eq!((p.divider.w, p.len), (0.0, 84.0));
    }

    #[test]
    fn crowded_dock_stops_at_the_side_and_shows_more() {
        let p = layout_dock(48.0, 600.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
        assert!(p.len <= 600.0 && p.more.is_some() && p.tasks.len() < 30);
    }

    #[test]
    fn vertical_dock_runs_top_to_bottom() {
        let p = layout_dock(48.0, 864.0, true, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!(p.start, RectF { x: 0.0, y: 6.0, w: 48.0, h: 36.0 });
        assert_eq!((p.battery.map(|b| b.h), p.clock.map(|c| c.h), p.len), (Some(40.0), Some(40.0), 213.0));
    }

    #[test]
    fn no_battery_means_no_battery_cell() {
        assert!(layout_dock(48.0, 1536.0, false, Contents::default(), BUTTON_W).battery.is_none());
    }

    #[test]
    fn moved_parts_keep_their_sizes() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..ENDS }, BUTTON_W);
        let m = p.moved(10.0, 2.0);
        assert_eq!(m.start, RectF { x: 16.0, y: 2.0, w: 36.0, h: 48.0 });
        assert_eq!((m.tasks[0].x, m.len), (52.0, p.len));
        assert_eq!((m.battery.map(|b| b.x), m.clock.map(|c| c.x)), (p.battery.map(|b| b.x + 10.0), p.clock.map(|c| c.x + 10.0)));
    }

    #[test]
    fn zero_tasks_still_place_the_start_button() {
        assert_eq!(layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).start.w, 36.0);
    }

    #[test]
    fn reorder_status_item_moves_items_and_rejects_invalid_indices() {
        let mut order = DEFAULT_STATUS_ORDER.to_vec();
        assert!(reorder_status_item(&mut order, 0, 3));
        assert_eq!(order[3], DEFAULT_STATUS_ORDER[0]);
        assert!(!reorder_status_item(&mut order, 99, 0));
        assert!(!reorder_status_item(&mut order, 2, 2));
    }
}

/// Reorders a status item inside `order` when dragged on the dock or settings.
pub fn reorder_status_item(order: &mut Vec<StatusItem>, from: usize, to: usize) -> bool {
    if from >= order.len() || to >= order.len() || from == to {
        return false;
    }
    let item = order.remove(from);
    order.insert(to, item);
    true
}

/// Applies cosine magnification from `resting` centres, moving neighbours apart
/// and widening `parts.len` without ever overlapping adjacent cells.
pub fn magnify_dock_parts(resting: &DockParts, lens: &super::lens::Lens, vertical: bool, growth: f32, max_len: f32) -> DockParts {
    if lens.strength <= 0.0 || growth <= 0.0 {
        return resting.clone();
    }
    let span_of = |r: RectF| if vertical { (r.y, r.h) } else { (r.x, r.w) };
    let set_span = |r: RectF, start: f32, len: f32| {
        if vertical { RectF { y: start, h: len, ..r } } else { RectF { x: start, w: len, ..r } }
    };

    #[derive(Clone, Copy)]
    enum Slot {
        Start,
        Launchpad,
        Search,
        Task(usize),
        More,
        Divider,
        Chevron,
        Tray(usize),
        Mic,
        Lang,
        Net,
        Sound,
        Quick,
        Battery,
        Clock,
        MinThumb(usize),
        Trash,
        Desktop,
    }

    let mut entries: Vec<(Slot, RectF, bool)> = Vec::new();
    let push_if = |v: &mut Vec<(Slot, RectF, bool)>, slot: Slot, r: RectF, mag: bool| {
        if r.w > 0.0 && r.h > 0.0 {
            v.push((slot, r, mag));
        }
    };
    push_if(&mut entries, Slot::Start, resting.start, true);
    if let Some(r) = resting.launchpad { push_if(&mut entries, Slot::Launchpad, r, true); }
    if let Some(r) = resting.search { push_if(&mut entries, Slot::Search, r, true); }
    for (i, &r) in resting.tasks.iter().enumerate() { push_if(&mut entries, Slot::Task(i), r, true); }
    if let Some(r) = resting.more { push_if(&mut entries, Slot::More, r, false); }
    push_if(&mut entries, Slot::Divider, resting.divider, false);
    if let Some(r) = resting.chevron { push_if(&mut entries, Slot::Chevron, r, false); }
    for (i, &r) in resting.tray.iter().enumerate() { push_if(&mut entries, Slot::Tray(i), r, false); }
    if let Some(r) = resting.mic { push_if(&mut entries, Slot::Mic, r, false); }
    if let Some(r) = resting.lang { push_if(&mut entries, Slot::Lang, r, false); }
    if let Some(r) = resting.net { push_if(&mut entries, Slot::Net, r, false); }
    if let Some(r) = resting.sound { push_if(&mut entries, Slot::Sound, r, false); }
    if let Some(r) = resting.quick { push_if(&mut entries, Slot::Quick, r, false); }
    if let Some(r) = resting.battery { push_if(&mut entries, Slot::Battery, r, false); }
    if let Some(r) = resting.clock { push_if(&mut entries, Slot::Clock, r, false); }
    for (i, &r) in resting.min_thumbs.iter().enumerate() { push_if(&mut entries, Slot::MinThumb(i), r, false); }
    if let Some(r) = resting.trash { push_if(&mut entries, Slot::Trash, r, true); }
    if let Some(r) = resting.desktop { push_if(&mut entries, Slot::Desktop, r, false); }

    entries.sort_by(|a, b| span_of(a.1).0.total_cmp(&span_of(b.1).0));
    if entries.is_empty() {
        return resting.clone();
    }

    let raw_extras: Vec<f32> = entries
        .iter()
        .map(|(_, r, mag)| {
            if !*mag {
                return 0.0;
            }
            let (s, l) = span_of(*r);
            let sc = lens.scale_with(s + l * 0.5, l.max(1.0), growth);
            l * (sc - 1.0)
        })
        .collect();
    let total_extra: f32 = raw_extras.iter().sum();
    let avail_extra = (max_len - resting.len).max(0.0);
    let fit = if total_extra > avail_extra && total_extra > 0.0 { avail_extra / total_extra } else { 1.0 };

    let mut out = resting.clone();
    let (first_s, _) = span_of(entries[0].1);
    let mut cursor = first_s;
    let mut prev_end = first_s;
    for (idx, ((slot, r, _), extra)) in entries.iter().zip(raw_extras).enumerate() {
        let (s, l) = span_of(*r);
        let gap = if idx == 0 { 0.0 } else { (s - prev_end).max(0.0) };
        cursor += gap;
        let new_l = l + extra * fit;
        let moved = set_span(*r, cursor, new_l);
        match *slot {
            Slot::Start => out.start = moved,
            Slot::Launchpad => out.launchpad = Some(moved),
            Slot::Search => out.search = Some(moved),
            Slot::Task(i) => out.tasks[i] = moved,
            Slot::More => out.more = Some(moved),
            Slot::Divider => out.divider = moved,
            Slot::Chevron => out.chevron = Some(moved),
            Slot::Tray(i) => out.tray[i] = moved,
            Slot::Mic => out.mic = Some(moved),
            Slot::Lang => out.lang = Some(moved),
            Slot::Net => out.net = Some(moved),
            Slot::Sound => out.sound = Some(moved),
            Slot::Quick => out.quick = Some(moved),
            Slot::Battery => out.battery = Some(moved),
            Slot::Clock => out.clock = Some(moved),
            Slot::MinThumb(i) => out.min_thumbs[i] = moved,
            Slot::Trash => out.trash = Some(moved),
            Slot::Desktop => out.desktop = Some(moved),
        }
        cursor += new_l;
        prev_end = s + l;
    }
    let Some((_, last_r, _)) = entries.last() else {
        return resting.clone();
    };
    let last_orig_end = span_of(*last_r).0 + span_of(*last_r).1;
    let trail = (resting.len - last_orig_end).max(0.0);
    out.len = (cursor + trail).min(max_len);
    out
}

/// Returns `true` when no two cells along the dock overlap.
pub fn no_overlapping_cells(parts: &DockParts, vertical: bool) -> bool {
    let span_of = |r: RectF| if vertical { (r.y, r.y + r.h) } else { (r.x, r.x + r.w) };
    let mut spans: Vec<(f32, f32)> = Vec::new();
    let mut push = |r: RectF| {
        if r.w > 0.0 && r.h > 0.0 {
            spans.push(span_of(r));
        }
    };
    push(parts.start);
    if let Some(r) = parts.launchpad { push(r); }
    if let Some(r) = parts.search { push(r); }
    for &r in &parts.tasks { push(r); }
    if let Some(r) = parts.more { push(r); }
    push(parts.divider);
    if let Some(r) = parts.chevron { push(r); }
    for &r in &parts.tray { push(r); }
    if let Some(r) = parts.mic { push(r); }
    if let Some(r) = parts.lang { push(r); }
    if let Some(r) = parts.net { push(r); }
    if let Some(r) = parts.sound { push(r); }
    if let Some(r) = parts.quick { push(r); }
    if let Some(r) = parts.battery { push(r); }
    if let Some(r) = parts.clock { push(r); }
    for &r in &parts.min_thumbs { push(r); }
    if let Some(r) = parts.trash { push(r); }
    if let Some(r) = parts.desktop { push(r); }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    spans.windows(2).all(|w| w[0].1 <= w[1].0 + 1e-3)
}

#[cfg(test)]
mod phase1_tests {
    use super::*;
    use super::super::lens::Lens;

    #[test]
    fn magnification_moves_neighbours_apart_without_overlap_at_middle_and_ends() {
        let contents = Contents {
            launchpad: true,
            search: true,
            tasks: 6,
            tray: 2,
            chevron: true,
            battery: true,
            clock: true,
            trash: true,
            ..Contents::default()
        };
        let rest = layout_dock(56.0, 1920.0, false, contents, 44.0);
        assert!(no_overlapping_cells(&rest, false));
        let mid = rest.tasks[3].x + rest.tasks[3].w * 0.5;
        let left = rest.start.x + rest.start.w * 0.5;
        let right = rest.trash.unwrap().x + rest.trash.unwrap().w * 0.5;
        for at in [mid, left, right] {
            let mag = magnify_dock_parts(&rest, &Lens::full(at), false, 0.8, 1920.0);
            assert!(mag.len > rest.len, "plate should widen at {at}");
            assert!(no_overlapping_cells(&mag, false), "overlap detected at {at}");
        }
    }
}
