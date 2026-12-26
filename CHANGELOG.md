# PixelNotch v1.0.0

**A Dynamic Island and glass dock for Windows 10 and Windows 11 (x64 &amp; ARM64) — exclusively on GitHub Releases.**

## Download
- **Windows x64 Installer:** `PixelNotch-Setup-v1.0.0-x64.exe` (under 3 MB, installs to `%LOCALAPPDATA%\Programs\PixelNotch`)
- **Windows ARM64 Installer:** `PixelNotch-Setup-v1.0.0-arm64.exe` (under 3 MB, installs to `%LOCALAPPDATA%\Programs\PixelNotch`)
- **Support &amp; Help:** [PixelNotch Support Page](https://krish5706.github.io/PixelNotch/support.html)
- **Sponsor:** [GitHub Sponsors](https://github.com/sponsors/Krish5706)

---

## What's New in v1.0.0

### Tasks &amp; Habits
- **Task Manager (`Task` tab, ON by default):** `Planned`, `In Progress`, `Completed`, `Skipped` statuses; Priority (`Low`–`Urgent`); Categories; Overdue alerts; visual **Calendar Date Picker** and **Hour/Minute/AM-PM Time Stepper**; full **Checklist CRUD**; and Task Alarms.
- **Habit / Routine Tracker (`Habits` tab, ON by default):** `Build` / `Quit` / `Measure` types; `Daily` / `Weekly` / `Monthly` / `Days` / `Every N days` schedules; 7-day strip; Rollover hour (`0–6`); Vacation/Pause mode; Streak badges; Checklist CRUD; and Habit Alarms.
- **Alarm Controls &amp; Sounds:** Edit, Start/Pause, and Cancel icons on alarms, plus built-in Windows system sound selection (`Default`, `Chime`, `Alert`, `Gentle`, `Silent`) with instant preview.

### Timer, Screenshots, Music, AI &amp; Input
- **Timer CRUD:** Custom duration input (`15m`, `1:30`, `90s`), Edit, Pause/Resume, and Cancel icons, plus Pomodoro with linked In-Progress task.
- **Screenshots (`Area`, `Window`, `Screen`):** Added active **Window** capture and automatic `%LOCALAPPDATA%\PixelNotch\screenshots` fallback when Controlled Folder Access blocks `Pictures\Screenshots`.
- **Music &amp; AI Installed Apps:** Detects installed Music &amp; AI desktop apps on your PC with automatic fallback to defaults, plus Settings toggles in **Music** and **AI**.
- **Clipboard Shortcuts:** Added `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` support in all input fields (`Task`, `Habit`, `Checklist`, `Timer`, `Search`).
- **Windows 10 &amp; Multi-Monitor Dock Fixes:** Added Windows 10 dock tray icon support and per-monitor `HSHELL_GETMINRECT` minimize animation targeting.

### Performance, Power &amp; Branding
- **90% fewer notification fallback wakeups** when closed (`30s` vs `3s`, `0` when push events work).
- **0-tick idle widgets**, **33% fewer idle cursor polls** (`150 ms`), **3× faster D2D memory trim** (`5s`), and **GPU thumbnail cleanup on close**.
- **Vector SVG branding &amp; live Light/Dark `.ico`** synced with **Settings → General → App icon** and Windows theme.
