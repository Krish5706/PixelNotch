<div align="center">
  <img src="res/pixelnotch-island.svg" width="96" height="96" alt="PixelNotch" />
  <h1>PixelNotch</h1>
  <p><strong>A Dynamic Island and a glass dock (taskbar replacement) for Windows 11 and Windows 10, on x64 and ARM64: Tasks, Habits, Music, Calendar, Timer, AI, Clipboard, Screenshots and more. One small file, written in Rust.</strong></p>
  <p>
    <a href="https://github.com/Krish5706/PixelNotch/releases/tag/v1.0.0">Download v1.0.0 (GitHub Releases)</a> ·
    <a href="https://github.com/sponsors/Krish5706">Sponsor</a> ·
    <a href="https://krish5706.github.io/PixelNotch/support.html">Support Page</a> ·
    <a href="CHANGELOG.md">Release Notes</a> ·
    <a href="https://github.com/Krish5706/PixelNotch/issues">Issues</a>
  </p>
</div>

> **Availability:** Currently available for **Windows 10** and **Windows 11** (`PixelNotch-Setup-v1.0.0-x64.exe` and `PixelNotch-Setup-v1.0.0-arm64.exe` — installs cleanly to `%LOCALAPPDATA%\Programs\PixelNotch`), distributed **exclusively on GitHub Releases**. Not on the Microsoft Store.

---

## Everything in the Island

- **Music** — Album art, media controls, seek bar, synced lyrics (LRCLIB), and installed music app detection (Spotify, Apple Music, Media Player, VLC, Tidal, Deezer, etc.) with automatic fallback to YouTube Music &amp; YouTube (toggleable in Settings).
- **Search** — Instant local file &amp; app search, web search, and quick math with `Ctrl+C`/`Ctrl+X`/`Ctrl+V`.
- **AI** — Quick-launch tiles for installed AI desktop apps (ChatGPT, Claude, Copilot, Perplexity, Jan) or 14 built-in web assistants + custom apps (toggleable in Settings).
- **Calendar** — Upcoming events from ICS feeds (Google Calendar, Outlook, Todoist) with 10-minute island reminders and optional **Join meeting** button for Meet, Teams, and Zoom links (OFF by default).
- **Tasks (`Task` tab, ON by default)** — `Planned`, `In Progress`, `Completed`, and `Skipped` statuses; Priority (`Low`–`Urgent`); Categories; Overdue alerts; visual **Calendar Date Picker** &amp; **Time Stepper**; natural-language typing (`Pay rent friday 6pm`); full **Checklist CRUD**; and **Task Alarms** with Windows built-in sounds.
- **Habits (`Habits` tab, ON by default)** — `Build`, `Quit`, and `Measure` habit types; `Daily`, `Weekly` (any weekday), `Monthly` (day `1–31`, clamped to short months), `Days`, and `Every N days` schedules; 7-day strip; Yesterday &amp; Skip actions; Missed-days catch-up banner (from creation date); Rollover hour (`0–6`); Vacation/Pause mode; Streak badges; Checklist CRUD; and **Habit Alarms**.
- **Notes** — Quick scratchpad notes kept locally.
- **Widgets &amp; Timer** — Weather forecast, Drive space bars, and **Timer CRUD** (custom duration input like `15m`, `1:30`, `90s`, Edit, Pause/Resume, Cancel icons) + Pomodoro linked to your active In-Progress task.
- **Wallpapers** — Browse and apply local or curated wallpapers, including daily auto-rotation.
- **Tools &amp; Screenshots** — **Area**, active **Window**, and full **Screen** capture (with automatic `%LOCALAPPDATA%\PixelNotch\screenshots` fallback if Controlled Folder Access blocks `Pictures\Screenshots`), built-in file converter (images, audio, video, PDF, Office/LibreOffice), plus optional **Keep awake**, **Color picker** (`#RRGGBB`), **Local OCR** (`Windows.Media.Ocr`), and **Weekly review** (all OFF by default in Settings).
- **File Shelf** — Drag-and-drop temporary file holding tray.
- **Task Manager** — Live CPU/RAM process list with one-click End Task.
- **Screen Time** — Local per-app daily usage tracking.
- **Clipboard** — Searchable history (text, links, files, images) with pin, skip-app rules, and encrypted private copies.
- **Notifications** — Windows notification mirror with mute-app rules and ultra-low-power tab-aware polling.
- **Controls** — Volume, brightness, Wi-Fi, Bluetooth, Night Light, and power controls.
- **Glass Dock** — Optional taskbar replacement (`Classic` or macOS-style **Floating** with optional **Liquid Glass** rim &amp; launch bounce) with pinned apps, running windows, per-monitor minimize animations, and Windows 10 + Windows 11 tray icon support.
- **15 Languages &amp; Accessibility** — English plus 14 packed translations (including **Gujarati** and RTL **Hebrew**), automatic hover tooltips when button/label text is truncated, and Windows Efficiency Mode (**EcoQoS**) when closed.

---

## Feature Comparison: PixelPerch vs PixelNotch

| Area | PixelPerch | PixelNotch v1.0.0 |
| :--- | :--- | :--- |
| **Platform** | Windows 11 &amp; Windows 10 | **Windows 10 &amp; Windows 11** |
| **Distribution** | GitHub &amp; Microsoft Store | **GitHub Releases only** (`PixelNotch-Setup-v1.0.0-x64.exe`, `PixelNotch-Setup-v1.0.0-arm64.exe`) |
| **Tasks** | Simple checkbox list | **4 Statuses** (`Planned`, `In Progress`, `Completed`, `Skipped`), **Priority**, **Categories**, **Overdue alerts**, **Calendar Date &amp; Time Pickers**, **Checklist CRUD**, &amp; **Alarms** |
| **Habits / Routine** | Not included | **Full Habit Tracker**: `Build`/`Quit`/`Measure`, `Daily`/`Weekly`/`Monthly`/`Days`/`Every N days`, 7-day strip, Rollover hour (`0–6`), Vacation/Pause, Checklist CRUD, &amp; **Alarms** |
| **Timer &amp; Pomodoro** | Preset minute buttons | **Custom duration input** (`15m`, `1:30`, `90s`), **Edit / Pause / Resume / Cancel** icons, **Pomodoro** with linked In-Progress task |
| **Alarms &amp; Sounds** | Calendar reminders only | **Task &amp; Habit alarms** (armed immediately on close) with **Edit / Start / Pause / Cancel** icons &amp; **Windows built-in sounds** (`Default`, `Chime`, `Alert`, `Gentle`, `Silent`) |
| **Screenshots** | Area &amp; Screen | **Area, Active Window, &amp; Full Screen** + automatic `%LOCALAPPDATA%\PixelNotch\screenshots` fallback for Controlled Folder Access |
| **Music &amp; AI Tabs** | Fixed default list | **Detects installed desktop apps** with automatic fallback to defaults + **Settings toggles** (`Installed` vs `Default`) |
| **Input &amp; Clipboard** | `Ctrl+A`, `Ctrl+Backspace` | **`Ctrl+C`, `Ctrl+X`, `Ctrl+V`**, `Ctrl+A`, `Ctrl+Backspace` in all input boxes |
| **Multi-Monitor Dock** | Primary dock minimize animation | **Per-monitor dock &amp; recent-click targeting** on `HSHELL_GETMINRECT` |
| **App Icon &amp; Logo** | Static PNG assets | **Lightweight Vector SVG** (`< 3 KB`) + **Light/Dark `.ico`** synced live with Settings &amp; Windows theme |

---

## Performance &amp; Resource Usage Comparison

| Metric / Behaviour | PixelPerch (Baseline) | PixelNotch v1.0.0 | Improvement |
| :--- | :--- | :--- | :--- |
| **Executable Size** | ~2.8–3.0 MB | **&lt; 3.00 MB** (`opt-level = "z"`, LTO, stripped) | Strictly capped under 3 MB |
| **Idle Widget Tick** | 1,000 ms tick even when timer is idle | **0 ticks/min** unless Timer is actively running | **100% eliminated** when idle/paused |
| **Notifications Fallback Poll** | 3,000 ms (20 WinRT calls/min) while closed | **30,000 ms** when closed (0 ms with push events), 5,000 ms when tab open | **90% fewer (10×)** background WinRT wakeups |
| **Cursor Poll (`TIMER_POLL`)** | 100 ms (10 wakeups/sec) | **150 ms** (~6.67 wakeups/sec) | **33% fewer** UI thread wakeups |
| **Direct2D Memory Trim** | 15 seconds after island closes | **5 seconds** after island closes | **3× faster** GPU/D2D buffer release |
| **Tools Screenshot Thumbnails** | Retained in GPU memory when closed | **Freed on `on_close`** (`clear` + `shrink_to_fit`) | **0 GPU textures** held while closed |
| **Closed Tab Memory** | Task/Habit lists stay minimal | **Cleared &amp; shrunk on `on_close`**; zero background polling | **0 list data** in RAM while closed |

---

## PixelNotch Previews

| Island &amp; Desktop | Closed Pill | Glass Dock |
| :---: | :---: | :---: |
| ![Desktop](docs/pictures/desktop.png) | ![Closed](docs/pictures/closed.png) | ![Dock](docs/pictures/dock.png) |

| Tasks | Habits | Widgets &amp; Timer |
| :---: | :---: | :---: |
| ![Tasks](docs/pictures/todo.png) | ![Habits](docs/pictures/habits.png) | ![Widgets](docs/pictures/widgets.png) |

| Music | Search | AI |
| :---: | :---: | :---: |
| ![Music](docs/pictures/music.png) | ![Search](docs/pictures/search.png) | ![AI](docs/pictures/ai.png) |

| Calendar | Notes | Wallpapers |
| :---: | :---: | :---: |
| ![Calendar](docs/pictures/calendar.png) | ![Notes](docs/pictures/notes.png) | ![Wallpapers](docs/pictures/wallpapers.png) |

| Tools &amp; Screenshots | File Shelf | Task Manager |
| :---: | :---: | :---: |
| ![Tools](docs/pictures/tools.png) | ![Shelf](docs/pictures/shelf.png) | ![Task Manager](docs/pictures/taskmgr.png) |

| Screen Time | Clipboard | Notifications |
| :---: | :---: | :---: |
| ![Screen Time](docs/pictures/screentime.png) | ![Clipboard](docs/pictures/clipboard.png) | ![Notifications](docs/pictures/notifications.png) |

| Controls | Settings | Quick Link |
| :---: | :---: | :---: |
| ![Controls](docs/pictures/controls.png) | ![Settings](docs/pictures/setup.png) | ![Link](docs/pictures/link.png) |

---

## Support &amp; Links

- **Sponsor PixelNotch:** [GitHub Sponsors](https://github.com/sponsors/Krish5706)
- **Support Page:** [PixelNotch Support Page](https://krish5706.github.io/PixelNotch/support.html) (linked inside **Settings → Support PixelNotch**)
- **Download &amp; Updates:** [GitHub Releases](https://github.com/Krish5706/PixelNotch/releases) (`PixelNotch-Setup-v1.0.0-x64.exe` &amp; `PixelNotch-Setup-v1.0.0-arm64.exe`)
- **Bug Reports &amp; Suggestions:** [GitHub Issues](https://github.com/Krish5706/PixelNotch/issues)

---

## Build &amp; Verify From Source

```powershell
git clone https://github.com/Krish5706/PixelNotch.git
cd PixelNotch
cargo test --quiet
cargo build --release
python scripts/verify.py --build
pwsh -File scripts/test-all.ps1
```

---

## License

Licensed under the [MIT License](LICENSE). Built upon [Rover1218/PixelPerch](https://github.com/Rover1218/PixelPerch).
