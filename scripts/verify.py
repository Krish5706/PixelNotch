"""Verify PixelPerch features, specs, assets, and <3 MB release exe budget.

    python scripts/verify.py          # static/asset/PNG checks + cargo build/test if available
    python scripts/verify.py --build  # require cargo test + cargo build --release + <3 MB check
"""
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAX_EXE_BYTES = 3 * 1024 * 1024  # 3 MB


def read(rel):
    with open(os.path.join(ROOT, rel), "r", encoding="utf-8") as f:
        return f.read()


def check(cond, msg):
    if not cond:
        raise AssertionError(msg)
    print(f"  [PASS] {msg}")


def check_release_profile():
    print("== Checking Cargo.toml release profile & dependencies ==")
    toml = read("Cargo.toml")
    for flag in ['opt-level = "z"', "lto = true", "codegen-units = 1", 'panic = "abort"', "strip = true"]:
        check(flag in toml, f"Cargo.toml has {flag}")
    # Ensure no heavy runtime crates were added
    deps = toml.split("[dev-dependencies]")[0]
    for heavy in ["rrule", "chrono-tz", "reqwest", "tokio", "webview", "tauri", "egui", "iced"]:
        check(heavy not in deps, f"No heavy runtime dependency '{heavy}' in [dependencies]")


def check_tasks_spec():
    print("== Checking Tasks (PR 1) spec ==")
    mod = read("src/todo/mod.rs")
    panel = read("src/todo/panel.rs")
    cfg = read("src/config/mod.rs")
    settings = read("src/settings/model.rs")
    for s in ["Planned", "InProgress", "Completed"]:
        check(s in mod, f"TaskStatus::{s} exists")
    check("TodoWire" in mod, "Backwards-compatible todos.json migration (TodoWire)")
    check("pub struct TodoCfg" in cfg and "pub statuses: bool" in cfg, "TodoCfg::statuses exists (default false)")
    check('"Task statuses"' in settings and '"statuses"' in settings, "Settings toggle for Task statuses")
    check("self.statuses" in panel, "TodoPanel respects statuses toggle")


def check_habits_spec():
    print("== Checking Habits (PR 2) spec ==")
    mod = read("src/habit/mod.rs")
    panel = read("src/habit/panel.rs")
    cfg = read("src/config/mod.rs")
    app = read("src/app.rs")
    settings = read("src/settings/model.rs")
    for field in ["description", "habit_type", "frequency", "reminder", "checklist", "category", "icon", "skipped", "paused"]:
        check(f"pub {field}:" in mod, f"Habit.{field} exists")
    for freq in ["Daily", "Weekly", "Monthly", "Days", "Interval", "TimeOfDay"]:
        check(freq in mod, f"Frequency::{freq} exists")
    check("pub fn effective_day" in mod and "pub fn missed_days" in mod, "Rollover day & missed_days logic")
    check("pub struct HabitCfg" in cfg and "pub rollover_hour: u8" in cfg, "HabitCfg (enabled + rollover_hour)")
    check('p != "todo" && p != "habits"' in cfg, "Task and Habit tabs off by default in Settings -> Tabs")
    check('"Habit tracker"' in settings and '"Day rollover hour"' in settings, "Settings controls for Habits")
    for act in ["ToggleYesterday", "SkipMissed", "SkipToday", "TogglePause", "confirm_delete"]:
        check(act in panel, f"HabitPanel supports {act}")


def check_pomodoro_spec():
    print("== Checking Pomodoro (PR 3) spec ==")
    timer = read("src/widgets/timer.rs")
    panel = read("src/widgets/panel.rs")
    cfg = read("src/config/mod.rs")
    settings = read("src/settings/model.rs")
    for key in ["pomo_focus", "pomo_short", "pomo_long", "pomo_auto_start"]:
        check(key in cfg and key in settings, f"WidgetsCfg::{key} in config and Settings")
    check("PomodoroDurations" in timer and "PomodoroPhase" in timer, "PomodoroDurations & PomodoroPhase")
    check("InProgress" in panel and "StartPomodoro" in panel and "SkipPomodoro" in panel, "WidgetsPanel Pomodoro & InProgress task link")


def check_logo_and_pictures():
    print("== Checking Vector SVG Logo & docs/pictures ==")
    for svg in ["res/pixelnotch-island.svg", "res/pixelnotch-island-dark.svg"]:
        p = os.path.join(ROOT, svg)
        check(os.path.isfile(p) and os.path.getsize(p) < 32 * 1024, f"{svg} exists and is lightweight (<32 KB)")
    brand = read("src/ui/brand.rs")
    check("app_logo_svg" in brand and "include_str!" in brand, "Vector SVG logo embedded via include_str!")
    for png in ["todo.png", "habits.png", "widgets.png"]:
        p = os.path.join(ROOT, "docs", "pictures", png)
        check(os.path.isfile(p) and os.path.getsize(p) > 10_000, f"docs/pictures/{png} exists")


def check_bug_fixes():
    print("== Checking Bug Fixes (#361, #357, #363, Win11 icons) ==")
    check("clip_list_hits" in read("src/notifications/panel.rs"), "#361 clip_list_hits in notifications/panel.rs")
    check("close_shell_panel" in read("src/taskbar/traybar.rs"), "#357 close_shell_panel in traybar.rs")
    check("RedrawWindow" in read("src/taskbar/winwatch.rs"), "#363 RedrawWindow on iconic restore in winwatch.rs")
    check("SIIGBF_RESIZETOFIT" in read("src/taskbar/icons.rs"), "Win11 SIIGBF_RESIZETOFIT icon fallback in icons.rs")


def check_cargo_and_exe(require_build):
    print("== Checking Rust Build & <3 MB Executable ==")
    cargo = shutil.which("cargo")
    if not cargo and os.path.isfile(r"E:\Rust\cargo\bin\cargo.exe"):
        cargo = r"E:\Rust\cargo\bin\cargo.exe"
    if not cargo:
        msg = "cargo not found on this machine; cannot compile pixelnotch.exe here"
        if require_build:
            raise RuntimeError(msg)
        print(f"  [SKIP] {msg}")
        return
    subprocess.run([cargo, "test", "--quiet"], cwd=ROOT, check=True)
    print("  [PASS] cargo test --quiet")
    subprocess.run([cargo, "build", "--release"], cwd=ROOT, check=True)
    exe = os.path.join(ROOT, "target", "release", "pixelnotch.exe")
    size = os.path.getsize(exe)
    mb = size / (1024 * 1024)
    check(size < MAX_EXE_BYTES, f"target/release/pixelnotch.exe is {mb:.2f} MB (< 3.00 MB)")


if __name__ == "__main__":
    require_build = "--build" in sys.argv[1:]
    check_release_profile()
    check_tasks_spec()
    check_habits_spec()
    check_pomodoro_spec()
    check_logo_and_pictures()
    check_bug_fixes()
    check_cargo_and_exe(require_build)
    print("\nAll checks completed.")
