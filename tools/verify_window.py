"""Run the built NetFloat.exe and verify the window it actually creates.

Checks the real thing rather than the intent: window found, size in physical
pixels, always-on-top extended style, taskbar exclusion, and a capture of the
screen region it occupies so the pixels can be looked at.
"""

import ctypes
import ctypes.wintypes as wintypes
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\NetFloat.exe")

user32 = ctypes.WinDLL("user32", use_last_error=True)

GWL_EXSTYLE = -20
WS_EX_TOPMOST = 0x00000008
WS_EX_TOOLWINDOW = 0x00000080

user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetWindowLongW.restype = ctypes.c_long
user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]


def find_window() -> int:
    for _ in range(60):
        handle = user32.FindWindowW("NetFloat", None)
        if not handle:
            handle = user32.FindWindowW(None, "NetFloat")
        if handle and user32.IsWindowVisible(handle):
            return handle
        time.sleep(0.5)
    return 0


def main() -> int:
    if not EXE.exists():
        print(f"missing exe: {EXE}")
        return 2

    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    if not handle:
        print("no visible NetFloat window appeared")
        proc.terminate()
        return 1

    time.sleep(1.5)
    rect = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(rect))
    style = user32.GetWindowLongW(handle, GWL_EXSTYLE)
    title = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(handle, title, 256)

    width = rect.right - rect.left
    height = rect.bottom - rect.top
    print(f"window:   title={title.value!r} hwnd={handle:#x}")
    print(f"rect:     {rect.left},{rect.top}  {width}x{height}")
    print(f"topmost:  {bool(style & WS_EX_TOPMOST)}")
    print(f"toolwindow (hidden from taskbar/alt-tab): {bool(style & WS_EX_TOOLWINDOW)}")

    shot_arg = sys.argv[1] if len(sys.argv) > 1 else "live-window.png"
    shot = Path(shot_arg).resolve()
    shot.parent.mkdir(parents=True, exist_ok=True)
    pad = 24
    box = (
        max(0, rect.left - pad),
        max(0, rect.top - pad),
        rect.right + pad,
        rect.bottom + pad,
    )
    ImageGrab.grab(bbox=box, all_screens=True).save(shot)
    print(f"capture:  {shot}")

    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    print("process stopped")
    return 0


if __name__ == "__main__":
    sys.exit(main())
