"""Compare backdrop routes on the real window: transparency first, then blur.

For each mode: open a maximised dense-text window behind the widget, capture the
empty band of the card, close that window, capture the band over the bare desktop.
An opaque surface reads the same mean over both — that check comes first, because
an opaque tint passes any blur test trivially.

Modes come from the app's own `NETFLOAT_BACKDROP` switch (`off`, `dwm`, `capture`),
so both runs use one build. Every window the harness opens is closed at the end.
"""

import ctypes
import ctypes.wintypes as wintypes
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

from PIL import Image, ImageFilter, ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
TEXT = Path(r"F:\aaaaaVIBECODING\NetFloat\.scratch\dense.txt")
MODES = ("off", "dwm")  # capture was verified separately; keep the screen quiet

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


def band(handle):
    box = rect(handle)
    image = ImageGrab.grab(
        bbox=(box.left + 16, box.top + 74, box.right - 16, box.top + 78),
        all_screens=True,
    ).convert("L")
    values = list(image.getdata())
    smooth = list(image.filter(ImageFilter.GaussianBlur(1.5)).getdata())
    return {
        "mean": sum(values) / len(values),
        "sd": statistics.pstdev(values),
        "energy": sum(abs(a - b) for a, b in zip(values, smooth)) / len(values),
    }


def run_mode(mode, out):
    env = dict(os.environ)
    env["NETFLOAT_BACKDROP"] = mode

    stop("netfloat")
    stop("notepad")
    subprocess.Popen(["notepad.exe", str(TEXT)])
    pad = find_window("dense.txt - Notepad") or find_window("Notepad")
    if pad:
        time.sleep(1.2)
        user32.ShowWindow(pad, SW_MAXIMIZE)
        user32.SetWindowPos(pad, 0, -8, -8, 1936, 1096, SWP_SHOWWINDOW)
        user32.SetForegroundWindow(pad)
        time.sleep(1.8)

    proc = subprocess.Popen([str(EXE)], env=env)
    handle = find_window("NetFloat")
    if not handle:
        stop("notepad")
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
        stop("notepad")
        print(f"{mode}: card never opened")
        return None

    time.sleep(3.0)  # let one capture refresh land in capture mode
    over_text = band(handle)
    ImageGrab.grab(
        bbox=(rect(handle).left - 100, rect(handle).top, rect(handle).right, rect(handle).bottom),
        all_screens=True,
    ).save(out / f"{mode}-text.png")

    stop("notepad")
    time.sleep(2.0)
    over_desktop = band(handle)

    stop("netfloat")
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()

    shift = abs(over_text["mean"] - over_desktop["mean"])
    print(
        f"{mode:8s} text: mean {over_text['mean']:6.1f} sd {over_text['sd']:5.1f} energy {over_text['energy']:6.2f}"
        f" | desktop: mean {over_desktop['mean']:6.1f} | shift {shift:5.1f}"
    )
    return {"text": over_text, "desktop": over_desktop, "shift": shift}


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    out.mkdir(parents=True, exist_ok=True)

    results = {}
    try:
        for mode in MODES:
            got = run_mode(mode, out)
            if got:
                results[mode] = got
    finally:
        stop("netfloat")
        stop("notepad")

    if "off" not in results:
        print("baseline (off) failed; nothing to compare")
        return 1

    baseline = results["off"]["text"]["energy"]
    print()
    verdicts = {}
    for mode in ("dwm", "capture"):
        if mode not in results:
            continue
        entry = results[mode]
        transparent = entry["shift"] > 2.0
        ratio = entry["text"]["energy"] / baseline if baseline else 1.0
        blurred = ratio < 0.6 and entry["text"]["sd"] > 0.5
        verdicts[mode] = (transparent, blurred, ratio)
        print(f"{mode:8s} transparent {transparent} | blurred {blurred} | energy ratio {ratio:.2f}")

    best = [m for m, (t, b, _) in verdicts.items() if t and b]
    print()
    print(f"routes that actually blur and stay see-through: {best or 'none'}")
    return 0 if best else 3


if __name__ == "__main__":
    raise SystemExit(main())
