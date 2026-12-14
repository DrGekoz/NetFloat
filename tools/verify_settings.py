"""Drive the real settings surface: open it, change a setting, prove it took.

Clicks the gear in the card, waits for the settings window, flips units to bits,
returns to the card, then checks the written config file and captures the widget.
Coordinates are computed from the window rect at each step, because the window
resizes (and its top edge moves) between surfaces.
"""

import ctypes
import ctypes.wintypes as wintypes
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
CONFIG = Path.home() / "AppData" / "Roaming" / "NetFloat" / "config.toml"

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.mouse_event.argtypes = [
    wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t
]
LEFTDOWN, LEFTUP = 0x0002, 0x0004
VK_ESCAPE = 0x1B


def rect(handle):
    box = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(box))
    return box


def find_window(name, timeout=25):
    for _ in range(int(timeout / 0.4)):
        handle = user32.FindWindowW(None, name) or user32.FindWindowW(name, None)
        if handle:
            return handle
        time.sleep(0.4)
    return 0


def click(x, y):
    user32.SetCursorPos(x, y)
    time.sleep(0.2)
    user32.mouse_event(LEFTDOWN, 0, 0, 0, 0)
    time.sleep(0.05)
    user32.mouse_event(LEFTUP, 0, 0, 0, 0)
    time.sleep(0.5)


def escape():
    ctypes.windll.user32.keybd_event(VK_ESCAPE, 0, 0, 0)
    ctypes.windll.user32.keybd_event(VK_ESCAPE, 0, 2, 0)
    time.sleep(0.8)


def stop():
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Stop-Process -Name netfloat -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    time.sleep(0.8)


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    out.mkdir(parents=True, exist_ok=True)

    stop()
    # Start from a known config so "bits" is a real change.
    if CONFIG.exists():
        text = CONFIG.read_text(encoding="utf-8")
        CONFIG.write_text(
            "\n".join(
                line for line in text.splitlines() if not line.startswith("units")
            )
            + "\nunits = \"bytes\"\n",
            encoding="utf-8",
        )

    proc = subprocess.Popen([str(EXE)])
    handle = find_window("NetFloat")
    if not handle:
        print("no window")
        return 1
    time.sleep(3.5)

    for attempt in range(5):
        box = rect(handle)
        user32.SetCursorPos(max(0, box.left - 500), max(0, box.top - 220))
        time.sleep(0.5)
        user32.SetCursorPos(box.left + 60, box.top + 18)
        time.sleep(1.4)
        if rect(handle).right - rect(handle).left > 300:
            break
        print(f"  hover attempt {attempt + 1} still {rect(handle).right - rect(handle).left}px")

    card = rect(handle)
    width = card.right - card.left
    height = card.bottom - card.top
    # The layout is designed in CSS pixels; the window is physical. Scale the
    # offsets by the measured factor instead of assuming 96 DPI.
    factor = width / 380.0 if width else 1.0
    if width < 400 or factor < 0.9:
        print(f"card did not open at the expected size: {width}x{height} (factor {factor:.2f})")
        stop()
        return 2
    print(f"card {width}x{height} (css factor {factor:.2f})")

    # The gear sits at the right end of the meta row. Two clicks: the first on an
    # unfocused window is spent activating it.
    click(card.left + round(357 * factor), card.top + round(165 * factor))
    click(card.left + round(357 * factor), card.top + round(165 * factor))
    time.sleep(1.4)
    settings = rect(handle)
    height = settings.bottom - settings.top
    surface_factor = (settings.right - settings.left) / 380.0 if settings.right > settings.left else 1.0
    print(f"settings surface: {settings.right - settings.left}x{height} (css {round((settings.right - settings.left) / surface_factor)}x{round(height / surface_factor)})")
    ImageGrab.grab(
        bbox=(settings.left, settings.top, settings.right, settings.bottom), all_screens=True
    ).save(out / "settings-open.png")

    if round(height / surface_factor) != 300:
        print("settings surface did not open")
        stop()
        return 3

    # Units row is the second one; "bits" is the right-hand choice.
    click(settings.left + round(300 * surface_factor), settings.top + round(65 * surface_factor))
    time.sleep(1.2)

    escape()
    time.sleep(1.0)
    after = rect(handle)
    ImageGrab.grab(
        bbox=(after.left, after.top, after.right, after.bottom), all_screens=True
    ).save(out / "card-after.png")

    stop()

    written = CONFIG.read_text(encoding="utf-8") if CONFIG.exists() else ""
    print()
    print("config units line:", [line for line in written.splitlines() if line.startswith("units")])
    print("opacity line:", [line for line in written.splitlines() if line.startswith("opacity")])
    saved = 'units = "bits"' in written
    print(f"units persisted as bits: {saved}")
    return 0 if saved else 4


if __name__ == "__main__":
    raise SystemExit(main())
