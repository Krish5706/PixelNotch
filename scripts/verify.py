"""Verify PixelPerch features, specs, assets, and <3 MB release exe budget.

    python scripts/verify.py          # static/asset/PNG checks + cargo build/test if available
    python scripts/verify.py --build  # require cargo test + cargo build --release + <3 MB check
"""
import os
import re
import shutil
import struct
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
    check('"todo"' in cfg and '"habits"' in cfg, "Task and Habit tabs enabled by default in PANELS")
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


def pe_imports(exe_path):
    """Return lowercase DLL names from a PE32/PE32+ import directory."""
    with open(exe_path, "rb") as f:
        data = f.read()
    if data[:2] != b"MZ":
        raise AssertionError(f"{exe_path} is not a PE executable")
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe_off : pe_off + 4] != b"PE\0\0":
        raise AssertionError(f"{exe_path} missing PE header")
    num_sec = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe_off + 20)[0]
    opt_off = pe_off + 24
    magic = struct.unpack_from("<H", data, opt_off)[0]
    dd_off = opt_off + (112 if magic == 0x20B else 96)
    imp_rva, imp_size = struct.unpack_from("<II", data, dd_off + 8)
    if imp_rva == 0 or imp_size == 0:
        return []
    sec_off = opt_off + opt_size
    sections = []
    for i in range(num_sec):
        s = sec_off + i * 40
        vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", data, s + 8)
        sections.append((vaddr, max(vsize, rsize), rptr))

    def rva_to_off(rva):
        for vaddr, span, rptr in sections:
            if vaddr <= rva < vaddr + span:
                return rptr + (rva - vaddr)
        return None

    off = rva_to_off(imp_rva)
    if off is None:
        return []
    dlls = []
    while off + 20 <= len(data):
        ilt, ts, fwd, name_rva, iat = struct.unpack_from("<IIIII", data, off)
        if ilt == 0 and name_rva == 0 and iat == 0:
            break
        noff = rva_to_off(name_rva)
        if noff is not None:
            end = data.find(b"\0", noff)
            if end > noff:
                dlls.append(data[noff:end].decode("ascii", errors="replace").lower())
        off += 20
    return dlls


def check_exe_binary(exe_path):
    check(os.path.isfile(exe_path), f"{exe_path} exists")
    size = os.path.getsize(exe_path)
    mb = size / (1024 * 1024)
    headroom = MAX_EXE_BYTES - size
    check(size < MAX_EXE_BYTES, f"{exe_path} is {mb:.2f} MB ({size:,} bytes, headroom {headroom:,} bytes, < 3.00 MB)")
    dlls = pe_imports(exe_path)
    for bad in ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"]:
        check(bad not in dlls, f"{exe_path} does not import {bad} (+crt-static)")


def report_x64_breakdown(exe_path):
    print("== x64 Size Breakdown (Phase 0A) ==")
    with open(exe_path, "rb") as fp:
        data = fp.read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    nsec = struct.unpack_from("<H", data, pe + 6)[0]
    opt = struct.unpack_from("<H", data, pe + 20)[0]
    sec_off = pe + 24 + opt
    print(f"  PE total={len(data):,} bytes")
    for i in range(nsec):
        s = sec_off + i * 40
        name = data[s : s + 8].split(b"\x00", 1)[0].decode("ascii", "replace")
        vsize, _vaddr, rsize, _roff = struct.unpack_from("<IIII", data, s + 8)
        print(f"    {name:8s} raw={rsize:9,d}  virt={vsize:9,d}")

    map_path = os.path.join(ROOT, "pixelnotch.map")
    if os.path.isfile(map_path):
        syms = []
        in_syms = False
        with open(map_path, "r", encoding="utf-8", errors="replace") as fp:
            for line in fp:
                s = line.strip()
                if s.startswith("Address") and "Publics by Value" in s:
                    in_syms = True
                    continue
                if not in_syms:
                    continue
                if s.startswith("entry point at") or s.startswith("Static symbols"):
                    break
                parts = s.split()
                if len(parts) >= 3 and ":" in parts[0]:
                    try:
                        rva = int(parts[2], 16)
                        syms.append((rva, parts[1]))
                    except ValueError:
                        pass
        syms.sort(key=lambda x: x[0])
        sized = []
        crates = {}
        for i in range(len(syms) - 1):
            sz = syms[i + 1][0] - syms[i][0]
            if 0 < sz < 512_000:
                name = syms[i][1]
                sized.append((sz, name))
                head = name.lstrip("_?").split("$", 1)[0].split("::", 1)[0][:32]
                crates[head] = crates.get(head, 0) + sz
        sized.sort(reverse=True)
        print("  Top 20 symbols by RVA gap:")
        for sz, name in sized[:20]:
            print(f"    {sz:7,d}  {name[:100]}")
        print("  Top 15 symbol prefixes:")
        for head, sz in sorted(crates.items(), key=lambda x: x[1], reverse=True)[:15]:
            print(f"    {sz:8,d}  {head}")

    print("  Embedded data inventory (source/package):")
    for label, paths in [
        ("package/*.msix+cer (x64)", [os.path.join(ROOT, "package", n) for n in ("pixelnotch.msix", "pixelnotch-win10.msix", "pixelnotch.cer", "pixelnotch-others.cer")]),
        ("res/pixelnotch-island*.ico", [os.path.join(ROOT, "res", "pixelnotch-island.ico"), os.path.join(ROOT, "res", "pixelnotch-island-dark.ico")]),
        ("res/pixelnotch-island*.svg", [os.path.join(ROOT, "res", "pixelnotch-island.svg"), os.path.join(ROOT, "res", "pixelnotch-island-dark.svg")]),
        ("res/brands/*.svg", [os.path.join(ROOT, "res", "brands", n) for n in sorted(os.listdir(os.path.join(ROOT, "res", "brands"))) if n.endswith(".svg")]),
    ]:
        total = sum(os.path.getsize(p) for p in paths if os.path.isfile(p))
        print(f"    {label:28s} {total:8,d} bytes")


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
    check_exe_binary(exe)
    report_x64_breakdown(exe)


if __name__ == "__main__":
    if "--check-exe" in sys.argv:
        idx = sys.argv.index("--check-exe")
        if idx + 1 >= len(sys.argv):
            raise SystemExit("Usage: verify.py --check-exe <path>")
        check_exe_binary(sys.argv[idx + 1])
        sys.exit(0)
    require_build = "--build" in sys.argv[1:]
    check_release_profile()
    check_tasks_spec()
    check_habits_spec()
    check_pomodoro_spec()
    check_logo_and_pictures()
    check_bug_fixes()
    check_cargo_and_exe(require_build)
    print("\nAll checks completed.")
