<div align="center">

<img src="res/pixelnotch-island.svg" width="88" alt="PixelNotch logo">

# PixelNotch

**A Dynamic Island and glass dock for Windows 11 and Windows 10 (x64 & ARM64) — one lightweight native Rust binary under 3 MB.**

[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
![Windows 11 and 10](https://img.shields.io/badge/Windows-11%20%7C%2010-0078D4)
![x64 and ARM64](https://img.shields.io/badge/PC-x64%20%7C%20ARM64-0078D4)

</div>

**PixelNotch** sits at the top of your screen as a compact glass pill with the clock. Point at or click it to expand: **Music**, **Search**, **AI**, **Calendar**, **Tasks**, **Habits**, **Pomodoro**, **Notes**, **Widgets**, **Wallpapers**, **Tools**, **File Shelf**, **Task Manager**, **Screen Time**, **Clipboard**, **Notifications**, and **Quick Controls** — plus an optional glass taskbar replacement (**the dock**).

---

## Highlights

* **Light & Fast (< 3 MB):** Single native Rust binary (`opt-level = "z"`, LTO, static CRT, Direct2D/DirectWrite + `Windows.UI.Composition`).
* **Minimal Power Draw:** Zero background polling while the island is closed; Direct2D caches are released 15 seconds after closing; respects Windows reduced-motion (`SPI_GETCLIENTAREAANIMATION`).
* **Private & Offline-First:** No accounts, no telemetry. All data stays locally in `data\` next to `pixelnotch.exe`, with DPAPI encryption for sensitive items.
* **SVG-Only Branding:** Includes selectable vector app logos ([res/pixelnotch-island.svg](res/pixelnotch-island.svg) and [res/pixelnotch-island-dark.svg](res/pixelnotch-island-dark.svg)) rendered via Direct2D `ID2D1SvgDocument`.

---

## Features

| Tab / Area | Capabilities |
|---|---|
| **Tasks (`Todo`)** | Full CRUD (inline text & natural date editing via `✎`), optional off-by-default **Task statuses** (`Planned` → `InProgress` → `Completed`), `3 px` status bars, overdue indicators, and manual `Clear`. |
| **Habits** | Off-by-default **Habit tracker** (`[habit] enabled = false`) with 7-day dot strip (clickable to fix earlier days), `Yest` quick-log, `Skip`, `Vacation` pause-all, **Measure** goal targets, `best_streak`, `rollover_hour` (`0–6`), and 2-step delete confirmation. |
| **Pomodoro (`Widgets`)** | Configurable Focus / Short break / Long break durations (`25m / 5m / 15m`), auto-start toggle, active `InProgress` task linking, and live closed-island countdown. |
| **Dock & Popups** | Taskbar replacement with Jump Lists, tray icon hosting, per-profile browser grouping, and custom volume/brightness/OSD popups. |

---

## Build & Verify

```powershell
# Run static, spec, and < 3 MB binary checks (plus cargo test & release build)
python scripts\verify.py --build

# Or build & install locally to .\app\pixelnotch.exe
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

GitHub Actions ([.github/workflows/build.yml](.github/workflows/build.yml)) automatically runs `cargo test --quiet`, `cargo build --release`, verifies `target/release/pixelnotch.exe < 3.00 MB`, and uploads `pixelnotch-windows-x64` as a downloadable artifact.

---

## License & Attribution

Licensed under the [MIT License](LICENSE). Built upon [Rover1218/PixelPerch](https://github.com/Rover1218/PixelPerch).
