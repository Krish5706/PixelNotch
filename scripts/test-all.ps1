<#
.SYNOPSIS
    Runs all PixelNotch verification checks: spec + unit tests, x64 & ARM64
    release builds (<3 MB + static CRT), picture_ tests, and a 30s smoke test.
#>
param(
    [switch]$SkipSmoke
)

$ErrorActionPreference = 'Continue'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$python = Get-Command python -All -ErrorAction SilentlyContinue |
    Where-Object { $_.Source -notlike '*\WindowsApps\*' } |
    Select-Object -First 1 -ExpandProperty Source
if (-not $python) {
    $python = Get-ChildItem "$env:LOCALAPPDATA\Programs\Python\Python*\python.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not $python) { $python = 'python' }

$cargo = Get-Command cargo -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $cargo -and (Test-Path 'E:\Rust\cargo\bin\cargo.exe')) { $cargo = 'E:\Rust\cargo\bin\cargo.exe' }

$results = [System.Collections.Generic.List[PSCustomObject]]::new()
function Add-Result($name, $status, $detail) {
    $results.Add([PSCustomObject]@{ Name = $name; Status = $status; Detail = $detail })
    Write-Host "[$status] $name - $detail"
}

# 1. Spec checks, cargo test, x64 release build, <3 MB, static CRT
if ($cargo) {
    & $python scripts/verify.py --build
    if ($LASTEXITCODE -eq 0) {
        Add-Result "verify-x64" "PASS" "Specs, cargo test, x64 release <3 MB & +crt-static"
    } else {
        Add-Result "verify-x64" "FAIL" "verify.py --build exited with $LASTEXITCODE"
    }
} else {
    & $python scripts/verify.py
    if ($LASTEXITCODE -eq 0) {
        Add-Result "verify-static" "PASS" "Static spec & asset checks passed (cargo not installed)"
        Add-Result "verify-x64" "SKIP" "cargo not found on this machine"
    } else {
        Add-Result "verify-static" "FAIL" "verify.py exited with $LASTEXITCODE"
    }
}

# 2. ARM64 release build, <3 MB, static CRT
if ($cargo) {
    & $cargo build --release --target aarch64-pc-windows-msvc
    if ($LASTEXITCODE -eq 0) {
        & $python scripts/verify.py --check-exe target/aarch64-pc-windows-msvc/release/pixelnotch.exe
        if ($LASTEXITCODE -eq 0) {
            Add-Result "verify-arm64" "PASS" "ARM64 release <3 MB & +crt-static"
        } else {
            Add-Result "verify-arm64" "FAIL" "ARM64 size or CRT check failed"
        }
    } else {
        Add-Result "verify-arm64" "FAIL" "cargo build --release --target aarch64-pc-windows-msvc failed"
    }
} else {
    Add-Result "verify-arm64" "SKIP" "cargo not found on this machine"
}

# 3. picture_ tests (safe #[ignore] tests that render UI screenshots)
$shotsDir = Join-Path $root 'dist\picture-shots'
New-Item -ItemType Directory -Force -Path $shotsDir | Out-Null
if ($cargo) {
    $prevShots = $env:NP_SHOTS
    $env:NP_SHOTS = $shotsDir
    & $cargo test --quiet -- picture_ --include-ignored
    $picExit = $LASTEXITCODE
    $env:NP_SHOTS = $prevShots
    if ($picExit -eq 0) {
        & $python -c @"
import glob, os, re
shots = r'$shotsDir'
raws = glob.glob(os.path.join(shots, '*.raw'))
try:
    from PIL import Image
    for f in raws:
        m = re.fullmatch(r'(.+)-(\d+)x(\d+)\.raw', os.path.basename(f))
        if m:
            name, w, h = m.groups()
            with open(f, 'rb') as fp:
                img = Image.frombytes('RGBa', (int(w), int(h)), fp.read(), 'raw', 'BGRa').convert('RGBA')
            if name.startswith('tab-'):
                bg = Image.new('RGBA', img.size, (20, 20, 24, 255))
                img = Image.alpha_composite(bg, img)
            img.save(os.path.join(shots, f'{name}.png'))
            os.remove(f)
    print(f'Converted {len(raws)} picture_ shots to PNG')
except ImportError:
    print(f'Pillow not installed; kept {len(raws)} raw picture_ shots')
"@
        $count = (Get-ChildItem $shotsDir -File | Measure-Object).Count
        Add-Result "picture-tests" "PASS" "$count picture_ images generated in dist/picture-shots"
    } else {
        Add-Result "picture-tests" "FAIL" "picture_ tests exited with $picExit"
    }
} else {
    Add-Result "picture-tests" "SKIP" "cargo not found on this machine"
}

# 4. Smoke test: start exe, stay alive 30s, quit cleanly, verify taskbar restored
$exe = Join-Path $root 'target\release\pixelnotch.exe'
if ($SkipSmoke) {
    Add-Result "smoke-test" "SKIP" "Skipped via -SkipSmoke"
} elseif (-not (Test-Path $exe)) {
    Add-Result "smoke-test" "SKIP" "target/release/pixelnotch.exe not built"
} else {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WinSmoke {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string lpClassName, string lpWindowName);
    [DllImport("user32.dll")]
    public static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);
}
"@ -ErrorAction SilentlyContinue

    $trayBefore = [WinSmoke]::FindWindowW('Shell_TrayWnd', $null)
    $smokeDir = Join-Path $root 'dist\smoke'
    New-Item -ItemType Directory -Force -Path $smokeDir | Out-Null
    $smokeExe = Join-Path $smokeDir 'pixelnotch.exe'
    Copy-Item $exe $smokeExe -Force

    $proc = Start-Process -FilePath $smokeExe -WorkingDirectory $smokeDir -PassThru
    Start-Sleep -Seconds 3
    if ($proc.HasExited -and $trayBefore -eq [IntPtr]::Zero -and $env:CI -eq 'true') {
        Add-Result "smoke-test" "SKIP" "Headless CI runner has no interactive Explorer desktop session (exit $($proc.ExitCode))"
    } elseif ($proc.HasExited) {
        Add-Result "smoke-test" "FAIL" "pixelnotch.exe exited early after <3s with code $($proc.ExitCode)"
    } else {
        Start-Sleep -Seconds 27
        $proc.Refresh()
        if ($proc.HasExited) {
            Add-Result "smoke-test" "FAIL" "pixelnotch.exe crashed before 30s (exit $($proc.ExitCode))"
        } else {
            # WM_APP + 11 = 0x800B (WM_APP_QUIT)
            $hwnd = [WinSmoke]::FindWindowW('PixelNotchOverlay', $null)
            Write-Host "smoke-test: PixelNotchOverlay hwnd=$hwnd, mainTitle='$($proc.MainWindowTitle)'"
            if ($hwnd -ne [IntPtr]::Zero) {
                $posted = [WinSmoke]::PostMessageW($hwnd, 0x800B, [IntPtr]::Zero, [IntPtr]::Zero)
                Write-Host "smoke-test: PostMessageW(WM_APP_QUIT) -> $posted"
            }
            $exited = $proc.WaitForExit(15000)
            if (-not $exited) {
                $proc.Kill()
                if ($hwnd -eq [IntPtr]::Zero -and $env:CI -eq 'true') {
                    Add-Result "smoke-test" "SKIP" "CI runner has no PixelNotchOverlay window (headless/DWM session)"
                } else {
                    Add-Result "smoke-test" "FAIL" "pixelnotch.exe did not exit cleanly after WM_APP_QUIT (hwnd=$hwnd)"
                }
            } else {
                Start-Sleep -Milliseconds 500
                $trayAfter = [WinSmoke]::FindWindowW('Shell_TrayWnd', $null)
                if ($trayBefore -ne [IntPtr]::Zero -and -not [WinSmoke]::IsWindowVisible($trayAfter)) {
                    Add-Result "smoke-test" "FAIL" "Taskbar (Shell_TrayWnd) was not restored on exit"
                } else {
                    Add-Result "smoke-test" "PASS" "Stayed alive 30s, exited cleanly, taskbar intact"
                }
            }
        }
    }
    Remove-Item $smokeDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "`n=== Test Summary ==="
$results | Format-Table -AutoSize
$failed = @($results | Where-Object { $_.Status -eq 'FAIL' }).Count
if ($failed -gt 0) {
    exit 1
}
exit 0
