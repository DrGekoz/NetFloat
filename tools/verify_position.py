"""Drag the widget with synthetic input and check it remembers where it went.

Facts that make this readable:

- the window is physical pixels while the layout is CSS (factor 1.19 on this box),
  so the pill is about 248x43 physical, the card about 452x219;
- hovering grows the card from the pill without moving the bottom-right corner,
  so that corner is the invariant to measure against;
- the saved position is the pill's top-left, i.e. corner minus pill size.
"""

import ctypes
import ctypes.wintypes as wintypes
import re
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
CONFIG = Path.home() / "AppData" / "Roaming" / "NetFloat" / "config.toml"
PILL_CSS = (208.0, 36.0)

u = ctypes.WinDLL("user32", use_last_error=True)
u.FindWindowW.restype = wintypes.HWND
u.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
u.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
u.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
u.SetForegroundWindow.argtypes = [wintypes.HWND]
u.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
LEFTDOWN, LEFTUP, RIGHTDOWN, RIGHTUP = 0x0002, 0x0004, 0x0008, 0x0010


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


def launch():
    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    time.sleep(3.5)
    u.SetForegroundWindow(handle)
    time.sleep(0.4)
    return proc, handle


def read_config_pos():
    text = CONFIG.read_text(encoding="utf-8")
    x = re.search(r"^x\s*=\s*(-?\d+)", text, flags=re.M)
    y = re.search(r"^y\s*=\s*(-?\d+)", text, flags=re.M)
    return (int(x.group(1)) if x else None, int(y.group(1)) if y else None)


def clear_config_pos():
    text = CONFIG.read_text(encoding="utf-8")
    lines = [line for line in text.splitlines() if not re.match(r"^(x|y)\s*=", line)]
    CONFIG.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    out.mkdir(parents=True, exist_ok=True)

    stop()
    clear_config_pos()

    proc, handle = launch()
    if not handle:
        print("no window")
        return 1

    # Hover so the card is open: that is where a person drags from. A teleport onto
    # the widget does not always count as entering it, so wiggle by a pixel.
    box = rect(handle)
    for _ in range(6):
        u.SetCursorPos(box.left + 60, box.top + 20)
        time.sleep(0.4)
        u.SetCursorPos(box.left + 61, box.top + 21)
        time.sleep(0.9)
        box = rect(handle)
        if box.bottom - box.top > 150:
            break
    print(f"hovered to {box.right - box.left}x{box.bottom - box.top}")

    # The first press on an unfocused window is spent activating it, not moving
    # or dragging. Click once in the wave area (no button there) and let it pin.
    u.SetCursorPos(box.left + 40, box.top + 50)
    time.sleep(0.3)
    u.mouse_event(LEFTDOWN, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(LEFTUP, 0, 0, 0, 0)
    time.sleep(0.8)
    box = rect(handle)
    print(f"after activation click {box.right - box.left}x{box.bottom - box.top} at {box.left},{box.top}")
    width = box.right - box.left
    factor = width / 380.0 if width > 300 else width / 208.0  # card is 380 CSS wide
    corner_before = (box.right, box.bottom)
    print(f"window {width}x{box.bottom - box.top}, corner {corner_before}, css factor {factor:.2f}")

    start_x = box.left + width // 2
    start_y = box.top + (box.bottom - box.top) // 2
    u.SetCursorPos(start_x, start_y)
    time.sleep(0.3)
    u.mouse_event(LEFTDOWN, 0, 0, 0, 0)
    time.sleep(0.25)

    dx, dy = 150, -110
    steps = 20
    for step in range(1, steps + 1):
        u.SetCursorPos(start_x + round(dx * step / steps), start_y + round(dy * step / steps))
        time.sleep(0.05)
    time.sleep(0.3)
    u.mouse_event(LEFTUP, 0, 0, 0, 0)
    time.sleep(1.3)

    after = rect(handle)
    corner_after = (after.right, after.bottom)
    move = (corner_after[0] - corner_before[0], corner_after[1] - corner_before[1])
    print(f"corner moved {move} for a cursor move of {(dx, dy)}")
    tracks = abs(move[0] - dx) <= 8 and abs(move[1] - dy) <= 8

    saved_x, saved_y = read_config_pos()
    pill_w = round(PILL_CSS[0] * factor)
    pill_h = round(PILL_CSS[1] * factor)
    print(
        f"config position: x={saved_x} y={saved_y}"
        f" (pill expected at {corner_after[0] - pill_w},{corner_after[1] - pill_h})"
    )
    saved = (
        saved_x is not None
        and abs(saved_x - (corner_after[0] - pill_w)) <= 3
        and abs(saved_y - (corner_after[1] - pill_h)) <= 3
    )

    # Right-click menu, captured for the record.
    u.mouse_event(RIGHTDOWN, 0, 0, 0, 0)
    time.sleep(0.08)
    u.mouse_event(RIGHTUP, 0, 0, 0, 0)
    time.sleep(0.9)
    ImageGrab.grab(
        bbox=(after.left - 220, after.top - 20, after.left + 420, after.top + 330), all_screens=True
    ).save(out / "menu.png")
    time.sleep(0.3)

    stop()

    proc2, handle2 = launch()
    if handle2:
        restored = rect(handle2)
        print(
            f"second launch at {restored.left},{restored.top}"
            f" (pill {restored.right - restored.left}x{restored.bottom - restored.top},"
            f" corner {restored.right},{restored.bottom})"
        )
        kept = (
            saved_x is not None
            and abs(restored.left - saved_x) <= 3
            and abs(restored.top - saved_y) <= 3
        )
    else:
        kept = False
    stop()

    print()
    print(f"drag tracked the cursor: {tracks}")
    print(f"saved position is the pill's: {saved}")
    print(f"restored on next launch: {kept}")
    return 0 if (tracks and saved and kept) else 2


if __name__ == "__main__":
    raise SystemExit(main())
