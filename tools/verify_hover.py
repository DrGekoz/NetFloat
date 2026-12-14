"""Verify the real hover expansion: move the pointer onto the widget and check
that the window itself grows into the card, anchored at its bottom-right corner.

Moves the physical cursor, so it puts it back where it found it.
"""

import ctypes
import ctypes.wintypes as wintypes
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.GetCursorPos.argtypes = [ctypes.POINTER(wintypes.POINT)]


def window_rect(handle):
    rect = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(rect))
    return rect


def find_window(timeout=30):
    for _ in range(int(timeout / 0.4)):
        handle = user32.FindWindowW("NetFloat", None) or user32.FindWindowW(None, "NetFloat")
        if handle and user32.IsWindowVisible(handle):
            return handle
        time.sleep(0.4)
    return 0


def main() -> int:
    if not EXE.exists():
        print(f"missing exe: {EXE}")
        return 2

    origin = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(origin))

    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    if not handle:
        print("no window")
        return 1

    time.sleep(1.5)
    rest = window_rect(handle)
    print(f"rest:   {rest.left},{rest.top}  {rest.right - rest.left}x{rest.bottom - rest.top}")

    centre_x = rest.left + (rest.right - rest.left) // 2
    centre_y = rest.top + (rest.bottom - rest.top) // 2
    user32.SetCursorPos(centre_x, centre_y)
    time.sleep(1.2)

    grown = window_rect(handle)
    print(f"hover:  {grown.left},{grown.top}  {grown.right - grown.left}x{grown.bottom - grown.top}")

    same_corner = (
        abs(grown.right - rest.right) <= 2 and abs(grown.bottom - rest.bottom) <= 4
    )
    grew = (grown.right - grown.left) > (rest.right - rest.left) + 100
    print(f"grew into the card: {grew}")
    print(f"bottom-right corner held: {same_corner}")

    shot = Path(sys.argv[1] if len(sys.argv) > 1 else "hover.png").resolve()
    shot.parent.mkdir(parents=True, exist_ok=True)
    pad = 28
    ImageGrab.grab(
        bbox=(
            max(0, grown.left - pad),
            max(0, grown.top - pad),
            grown.right + pad,
            grown.bottom + pad,
        ),
        all_screens=True,
    ).save(shot)
    print(f"capture: {shot}")

    user32.SetCursorPos(origin.x, origin.y)
    proc.terminate()
    try:
        proc.wait(timeout=8)
    except subprocess.TimeoutExpired:
        proc.kill()
    return 0 if (grew and same_corner) else 3


if __name__ == "__main__":
    sys.exit(main())
