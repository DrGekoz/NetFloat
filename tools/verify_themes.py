"""Prove the theme picker in the real window: open it, pick a palette, persist it.

Drives the built exe with real mouse input, then reads back the window size, the
written config file and two screenshots so the colour change is visible.
"""

import ctypes
import ctypes.wintypes as wintypes
import json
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
user32.GetCursorPos.argtypes = [ctypes.POINTER(wintypes.POINT)]
user32.mouse_event.argtypes = [
    wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t
]
LEFTDOWN, LEFTUP = 0x0002, 0x0004


def rect(handle):
    box = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(box))
    return box


def size(handle):
    box = rect(handle)
    return box.right - box.left, box.bottom - box.top


def click(x, y):
    user32.SetCursorPos(x, y)
    time.sleep(0.25)
    user32.mouse_event(LEFTDOWN, 0, 0, 0, 0)
    time.sleep(0.06)
    user32.mouse_event(LEFTUP, 0, 0, 0, 0)


def shot(handle, path, label):
    box = rect(handle)
    ImageGrab.grab(bbox=(box.left, box.top, box.right, box.bottom), all_screens=True).save(path)
    print(f"{label}: {path} ({size(handle)[0]}x{size(handle)[1]})")


def find_window(timeout=30):
    for _ in range(int(timeout / 0.4)):
        handle = user32.FindWindowW("NetFloat", None) or user32.FindWindowW(None, "NetFloat")
        if handle:
            return handle
        time.sleep(0.4)
    return 0


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "themes").resolve()
    out.mkdir(parents=True, exist_ok=True)

    subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Stop-Process -Name netfloat -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    time.sleep(1.0)

    origin = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(origin))

    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    if not handle:
        print("no window appeared")
        return 1
    time.sleep(3.5)

    # Open the card: move away first, then in, retrying (no pointerenter if the
    # cursor was already inside when the page attached its listeners).
    for attempt in range(5):
        box = rect(handle)
        user32.SetCursorPos(max(0, box.left - 500), max(0, box.top - 400))
        time.sleep(0.5)
        user32.SetCursorPos(box.left + 60, box.top + 18)
        time.sleep(1.4)
        if size(handle)[0] > 300:
            break
        print(f"  hover attempt {attempt + 1} still {size(handle)}")
    if size(handle)[0] < 300:
        print("card never opened")
        return 2

    shot(handle, out / "card-atelier.png", "card (atelier)")
    before = CONFIG.read_text(encoding="utf-8") if CONFIG.exists() else "<no config>"

    # The theme chip is the last 42x11 box of the meta row, which sits ~20px above
    # the card's bottom edge. Clicked twice: the first click on an unfocused
    # window can be spent activating it.
    box = rect(handle)
    click(box.right - 30, box.bottom - 24)
    time.sleep(0.6)
    click(box.right - 30, box.bottom - 24)
    time.sleep(2.2)
    card_size = size(handle)
    print(f"after chip click: {card_size[0]}x{card_size[1]} (expect 380x296)")
    shot(handle, out / "picker-open.png", "picker")

    # Second swatch, first row: always a built-in that is not the default.
    box = rect(handle)
    click(box.left + 190, box.top + 42)
    time.sleep(1.6)
    shot(handle, out / "after-pick.png", "after pick")

    after = CONFIG.read_text(encoding="utf-8") if CONFIG.exists() else "<no config>"
    print("config before:", json.dumps(before.splitlines()[:3]))
    print("config after :", json.dumps(after.splitlines()[:3]))

    # Close the picker and quit.
    ctypes.windll.user32.keybd_event(0x1B, 0, 0, 0)
    ctypes.windll.user32.keybd_event(0x1B, 0, 2, 0)
    time.sleep(0.8)
    print(f"after escape: {size(handle)[0]}x{size(handle)[1]}")

    user32.SetCursorPos(origin.x, origin.y)
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Stop-Process -Name netfloat -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()

    saved = "theme = " in after and "atelier" not in after.splitlines()[0]
    print(f"\npicker opened: {card_size == (380, 296)}")
    print(f"theme persisted away from the default: {saved}")
    return 0 if card_size == (380, 296) and saved else 3


if __name__ == "__main__":
    raise SystemExit(main())
