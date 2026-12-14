"""Prove the desktop behind the widget is genuinely blurred.

A/B on one backdrop: a maximised Notepad full of dense text stays open behind the
widget for both runs, and only the app's frost changes (`NETFLOAT_BACKDROP=off`
draws the plain translucent glass, the default draws the captured-and-blurred
desktop). The same empty band of the card is measured in each, so the text behind
it — and every glyph of the UI itself — is held constant.

Sharp text behind glass keeps its edges; a blurred capture does not. A heavily
blurred band still varies (it is a soft wash of the text, not a flat panel), so
variance is checked as well as edge energy.
"""

import ctypes
import ctypes.wintypes as wintypes
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageFilter, ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
TEXT_NAME = "netfloat-dense.txt"

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user32.SetForegroundWindow.argtypes = [wintypes.HWND]
user32.SetWindowPos.argtypes = [
    wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int,
    ctypes.c_int, ctypes.c_int, wintypes.UINT,
]
SW_MAXIMIZE = 3
SWP_SHOWWINDOW = 0x0040


def rect(handle):
    box = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(box))
    return box


def find_window(name, timeout=20):
    for _ in range(int(timeout / 0.4)):
        handle = user32.FindWindowW(None, name) or user32.FindWindowW(name, None)
        if handle:
            return handle
        time.sleep(0.4)
    return 0


def stop(name):
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", f"Stop-Process -Name {name} -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    time.sleep(0.8)


def band(handle, out, tag):
    box = rect(handle)
    image = ImageGrab.grab(
        bbox=(box.left + 16, box.top + 74, box.right - 16, box.top + 78),
        all_screens=True,
    ).convert("L")
    image.save(out / f"band-{tag}.png")
    values = list(image.getdata())
    smooth = list(image.filter(ImageFilter.GaussianBlur(1.5)).getdata())
    return {
        "mean": sum(values) / len(values),
        "sd": statistics.pstdev(values),
        "energy": sum(abs(a - b) for a, b in zip(values, smooth)) / len(values),
    }


def run(mode, out):
    env = dict(os.environ)
    env["NETFLOAT_BACKDROP"] = mode

    proc = subprocess.Popen([str(EXE)], env=env)
    handle = find_window("NetFloat")
    if not handle:
        print(f"{mode}: no window")
        return None
    time.sleep(3.5)

    for attempt in range(5):
        box = rect(handle)
        user32.SetCursorPos(max(0, box.left - 500), max(0, box.top - 220))
        time.sleep(0.5)
        user32.SetCursorPos(box.left + 60, box.top + 18)
        time.sleep(1.4)
        if rect(handle).right - rect(handle).left > 300:
            break
        print(f"  {mode} hover attempt {attempt + 1} still {rect(handle).right - rect(handle).left}px")

    if rect(handle).right - rect(handle).left != 380:
        stop("netfloat")
        print(f"{mode}: card never opened")
        return None

    # Capture mode refreshes every 2.5s; let at least one land.
    time.sleep(3.0)
    result = band(handle, out, mode)

    stop("netfloat")
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
    print(f"{mode:8s} mean {result['mean']:6.1f} sd {result['sd']:5.1f} energy {result['energy']:6.2f}")
    return result


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    out.mkdir(parents=True, exist_ok=True)

    text = out / TEXT_NAME
    text.write_text(
        "".join(
            f"line {i:03d} THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG 0123456789\n"
            for i in range(1, 141)
        ),
        encoding="utf-8",
    )

    stop("netfloat")
    stop("notepad")
    subprocess.Popen(["notepad.exe", str(text)])
    pad = find_window(f"{TEXT_NAME} - Notepad") or find_window("Notepad")
    if not pad:
        print("notepad did not open")
        return 1
    time.sleep(1.5)
    user32.ShowWindow(pad, SW_MAXIMIZE)
    user32.SetWindowPos(pad, 0, -8, -8, 1936, 1096, SWP_SHOWWINDOW)
    user32.SetForegroundWindow(pad)
    time.sleep(2.0)

    try:
        flat = run("off", out)
        frosted = run("capture", out)
    finally:
        stop("netfloat")
        stop("notepad")

    if not flat or not frosted:
        print("capture failed")
        return 2

    if flat["energy"] < 2.0:
        print("no text behind the band — test invalid, not claiming a result")
        return 3

    ratio = frosted["energy"] / flat["energy"]
    print()
    print(f"edge energy: plain glass {flat['energy']:.2f} -> frosted {frosted['energy']:.2f} (ratio {ratio:.2f})")
    print(f"frosted band still varies (not a flat panel): {frosted['sd'] > 0.5} (sd {frosted['sd']:.2f})")

    blurred = ratio < 0.6 and frosted["sd"] > 0.5
    print(f"\nbackdrop visibly blurred: {blurred}")
    return 0 if blurred else 4


if __name__ == "__main__":
    raise SystemExit(main())
