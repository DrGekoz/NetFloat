"""Drive the right-click menu with the keyboard and check an item did something.

Right-click opens the native menu; Down selects the first item (Themes) and Enter
activates it. The picker surface is 380x296 CSS, so the window grows from the pill
to about 452x352 physical if the item fired.
"""

import ctypes
import ctypes.wintypes as wintypes
import subprocess
import sys
import time
from pathlib import Path

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")

u = ctypes.WinDLL("user32", use_last_error=True)
u.FindWindowW.restype = wintypes.HWND
u.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
u.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
u.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
u.SetForegroundWindow.argtypes = [wintypes.HWND]
u.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
u.keybd_event.argtypes = [wintypes.BYTE, wintypes.BYTE, wintypes.DWORD, ctypes.c_size_t]

VK_DOWN = 0x28
VK_RETURN = 0x0D
KEYUP = 0x0002


def rect(handle):
    box = wintypes.RECT()
    u.GetWindowRect(handle, ctypes.byref(box))
    return box


def find_window(timeout=25):
    for _ in range(int(timeout / 0.4)):
        handle = u.FindWindowW(None, "NetFloat") or u.FindWindowW("NetFloat", None)
        if handle:
            return handle
        time.sleep(0.4)
    return 0


def stop():
    subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Stop-Process -Name netfloat -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    time.sleep(0.9)


def key(code):
    u.keybd_event(code, 0, 0, 0)
    time.sleep(0.06)
    u.keybd_event(code, 0, KEYUP, 0)
    time.sleep(0.25)


def main() -> int:
    stop()
    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    if not handle:
        print("no window")
        return 1
    time.sleep(3.5)
    u.SetForegroundWindow(handle)
    time.sleep(0.4)

    box = rect(handle)
    print(f"before: {box.right - box.left}x{box.bottom - box.top}")

    u.SetCursorPos(box.left + 40, box.top + 12)
    time.sleep(0.3)
    u.mouse_event(0x0008, 0, 0, 0, 0)  # right down
    time.sleep(0.08)
    u.mouse_event(0x0010, 0, 0, 0, 0)  # right up
    time.sleep(0.8)

    key(VK_DOWN)
    key(VK_RETURN)
    time.sleep(1.6)

    after = rect(handle)
    width = after.right - after.left
    height = after.bottom - after.top
    print(f"after Themes: {width}x{height}")

    stop()
    opened_picker = height > 300
    print(f"picker opened from the menu: {opened_picker}")
    return 0 if opened_picker else 2


if __name__ == "__main__":
    raise SystemExit(main())
