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
- **Task Manager (`Task` tab, ON by default):** `Planned`, `In Progress`, `Completed`, `Skipped` statuses (workflow ON by default); Priority (`Low`–`Urgent`); Categories; Overdue alerts; visual **Calendar Date Picker** and **Hour/Minute/AM-PM Time Stepper**; full **Checklist CRUD**; and Task Alarms.
- **Habit / Routine Tracker (`Habits` tab, ON by default):** `Build` / `Quit` / `Measure` types; `Daily` / `Weekly` (any weekday, defaulting to creation day) / `Monthly` (day `1–31`, clamped to short months) / `Days` / `Every N days` schedules; 7-day strip; Missed-days catch-up from creation date; Rollover hour (`0–6` clamped everywhere); `[habit] enabled` toggle honored; Vacation/Pause mode; Streak badges; Checklist CRUD; and Habit Alarms.
- **Alarm Controls, Snooze &amp; Scheduling:** Edit, Start/Pause, and Cancel icons on alarms, built-in Windows system sound selection (`Default`, `Chime`, `Alert`, `Gentle`, `Silent`), seconds-accurate one-shot scheduling respecting due dates, habit schedules, rollover hour, Done/Skipped, and persistent **Done / 10 min / Tomorrow** popup actions without breaking streaks.
- **Floating Dock Style &amp; Liquid Glass:** Optional macOS-style **Floating** dock in **Settings → Taskbar** (`Classic` by default) with 12 px edge gap, 36–64 px icons (48 px default), up to 2.0× magnification (1.8× default), hover name bubbles, optional **Liquid Glass** specular rim + glass status pill, and launch icon bounce.
- **Productivity Utilities (all OFF by default in Settings):** **Join meeting** button on validated Meet/Teams/Zoom calendar events, **Keep awake** (`30 min`, `1 h`, `Until off`, always released on exit), **Color picker** (`#RRGGBB` across mixed-DPI monitors), **Local OCR** (`Windows.Media.Ocr`, deletes capture afterwards), and **Weekly review** from stored local data. *(Screen recording omitted to preserve the `< 3.00 MB` x64 release binary budget.)*

### Timer, Screenshots, Music, AI &amp; Input
- **Timer CRUD:** Custom duration input (`15m`, `1:30`, `90s`), Edit, Pause/Resume, and Cancel icons, plus Pomodoro with linked In-Progress task.
- **Screenshots (`Area`, `Window`, `Screen`):** Added active **Window** capture and automatic `%LOCALAPPDATA%\PixelNotch\screenshots` fallback when Controlled Folder Access blocks `Pictures\Screenshots`.
- **Music &amp; AI Installed Apps:** Detects installed Music &amp; AI desktop apps on your PC with automatic fallback to defaults, plus Settings toggles in **Music** and **AI**.
- **Clipboard Shortcuts:** Added `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` support in all input fields (`Task`, `Habit`, `Checklist`, `Timer`, `Search`).
- **Windows 10 &amp; Multi-Monitor Dock Fixes:** Added Windows 10 dock tray icon support and per-monitor `HSHELL_GETMINRECT` minimize animation targeting.

### Performance, Power &amp; Branding
- **15 Languages &amp; Hover Tooltips:** Added **Gujarati (`ગુજરાતી`)**, localized OCR status messages across all 14 translation files, and automatic hover tooltips whenever button or label text is truncated.
- **Reliability, Power &amp; Security:** Windows Efficiency Mode (**EcoQoS**) when the island is closed, clean process exit on Quit, `sync_all()` atomic saves, SHA-pinned CI actions, and mandatory signed `update.json` / `update-arm64.json` release manifests.
- **90% fewer notification fallback wakeups** when closed (`30s` vs `3s`, `0` when push events work).
- **0-tick idle widgets**, **33% fewer idle cursor polls** (`150 ms`), **3× faster D2D memory trim** (`5s`), and **GPU thumbnail cleanup on close**.
- **Vector SVG branding &amp; live Light/Dark `.ico`** synced with **Settings → General → App icon** and Windows theme.
