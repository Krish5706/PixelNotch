<div align="center">
  <img src="res/pixelnotch-island.svg" width="96" height="96" alt="PixelNotch logo" />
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

> **Availability:** Currently available for **Windows 10** and **Windows 11** (x64 &amp; ARM64), distributed **exclusively on GitHub** (`v1.0.0`). Not on the Microsoft Store.

---

## Feature Comparison: PixelPerch vs PixelNotch

| Area | PixelPerch | PixelNotch v1.0.0 |
| :--- | :--- | :--- |
| **Platform** | Windows 11 &amp; Windows 10 | **Windows 10 &amp; Windows 11** (including Win10 dock tray icons via #398) |
| **Distribution** | GitHub &amp; Microsoft Store | **GitHub Releases only** (`pixelnotch.exe`, MSIX identity packages) |
| **Tasks** | Simple checkbox list | **4 Statuses** (`Planned`, `In Progress`, `Completed`, `Skipped`), **Priority**, **Categories**, **Overdue alerts**, **Calendar Date &amp; Time Pickers**, **Checklist CRUD**, &amp; **Alarms** |
| **Habits / Routine** | Not included | **Full Habit Tracker**: `Build`/`Quit`/`Measure`, `Daily`/`Weekly`/`Monthly`/`Days`/`Every N days`, 7-day strip, Rollover hour (`0–6`), Vacation/Pause, Checklist CRUD, &amp; **Alarms** |
| **Timer &amp; Pomodoro** | Preset minute buttons | **Custom duration input** (`15m`, `1:30`, `90s`), **Edit / Pause / Resume / Cancel** icons, **Pomodoro** with linked In-Progress task |
| **Alarms &amp; Sounds** | Calendar reminders only | **Task &amp; Habit alarms** (armed immediately on close) with **Edit / Start / Pause / Cancel** icons &amp; **Windows built-in sounds** (`Default`, `Chime`, `Alert`, `Gentle`, `Silent`) |
| **Screenshots** | Area &amp; Screen | **Area, Active Window, &amp; Full Screen** + automatic `%LOCALAPPDATA%\PixelNotch\screenshots` fallback for Controlled Folder Access |
| **Music &amp; AI Tabs** | Fixed default list | **Detects installed desktop apps** with automatic fallback to defaults + **Settings toggles** (`Installed` vs `Default`) |
| **Input &amp; Clipboard** | `Ctrl+A`, `Ctrl+Backspace` | **`Ctrl+C`, `Ctrl+X`, `Ctrl+V`**, `Ctrl+A`, `Ctrl+Backspace` in all input boxes |
| **Multi-Monitor Dock** | Primary dock minimize animation | **Per-monitor dock &amp; recent-click targeting** on `HSHELL_GETMINRECT` (#400) |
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

## Previews

| Tasks | Habits | Widgets &amp; Timer |
| :---: | :---: | :---: |
| ![Tasks](docs/pictures/todo.png) | ![Habits](docs/pictures/habits.png) | ![Widgets](docs/pictures/widgets.png) |

---

## Support &amp; Links

- **Support PixelNotch:** [PixelNotch Support Page](https://krish5706.github.io/PixelNotch/support.html) (also linked directly inside **Settings → Support PixelNotch** and **Data &amp; about**)
- **Download &amp; Updates:** [GitHub Releases](https://github.com/Krish5706/PixelNotch/releases)
- **Bug Reports &amp; Suggestions:** [GitHub Issues](https://github.com/Krish5706/PixelNotch/issues)

---

## Build &amp; Verify From Source

```powershell
git clone https://github.com/Krish5706/PixelNotch.git
cd PixelNotch
cargo test --quiet
cargo build --release
python scripts/verify.py --build
```

---

## License

Licensed under the [MIT License](LICENSE). Built upon [Rover1218/PixelPerch](https://github.com/Rover1218/PixelPerch).
