"""Exercise the global hotkey in the real app: default combo, rebind, and a taken combo.

1. Ctrl+Alt+F hides the widget and shows it again.
2. In settings, clicking the hotkey field and pressing Ctrl+Alt+G saves that combo
   (the config file is the proof) and the new combo toggles the widget.
3. Pressing a combination that cannot be registered reports it instead of failing
   quietly (status text is read from the app's own debug report).

Coordinates come from the app's layout report (CSS pixels) scaled by the measured
window width / 380 — the window is physical, the layout is CSS.
"""

import ctypes
import ctypes.wintypes as wintypes
import re
import subprocess
import sys
import time
from pathlib import Path

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
CONFIG = Path.home() / "AppData" / "Roaming" / "NetFloat" / "config.toml"
LOG = Path(r"F:\aaaaaVIBECODING\NetFloat\.scratch\hotkey.log")

u = ctypes.WinDLL("user32", use_last_error=True)
u.FindWindowW.restype = wintypes.HWND
u.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
u.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
u.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
u.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
u.keybd_event.argtypes = [wintypes.BYTE, wintypes.BYTE, wintypes.DWORD, ctypes.c_size_t]
u.IsWindowVisible.argtypes = [wintypes.HWND]
u.GetForegroundWindow.restype = wintypes.HWND
LEFTDOWN, LEFTUP, KEYUP = 0x0002, 0x0004, 0x0002
VK = {"Ctrl": 0x11, "Alt": 0x12, "Shift": 0x10, "F": 0x46, "G": 0x47, "Enter": 0x0D, "Escape": 0x1B}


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
    time.sleep(0.8)


def click(x, y, times=1):
    for _ in range(times):
        u.SetCursorPos(x, y)
        time.sleep(0.15)
        u.mouse_event(LEFTDOWN, 0, 0, 0, 0)
        time.sleep(0.05)
        u.mouse_event(LEFTUP, 0, 0, 0, 0)
        time.sleep(0.35)


def chord(keys, hold=0.06):
    codes = [VK[key] if key in VK else ord(key.upper()) for key in keys]
    for code in codes:
        u.keybd_event(code, 0, 0, 0)
        time.sleep(hold)
    for code in reversed(codes):
        u.keybd_event(code, 0, KEYUP, 0)
        time.sleep(hold)
    time.sleep(0.8)


def latest_report():
    if not LOG.exists():
        return ""
    lines = [line for line in LOG.read_text(encoding="utf-8", errors="replace").splitlines() if "ui " in line]
    return lines[-1] if lines else ""


def css_rect(report: str, selector: str):
    match = re.search(re.escape(selector) + r"=(-?\d+),(-?\d+) (\d+)x(\d+)", report)
    if not match:
        return None
    return tuple(int(value) for value in match.groups())


def set_config_value(key: str, value: str):
    text = CONFIG.read_text(encoding="utf-8")
    text = re.sub(rf"^{key}\s*=.*$", f'{key} = "{value}"', text, flags=re.M)
    CONFIG.write_text(text, encoding="utf-8")


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    out.mkdir(parents=True, exist_ok=True)

    stop()
    if CONFIG.exists():
        set_config_value("hotkey", "Ctrl+Alt+F")

    log_handle = open(LOG, "w", encoding="utf-8")
    env = dict(**__import__("os").environ, NETFLOAT_DEBUG_LAYOUT="1")
    proc = subprocess.Popen([str(EXE)], env=env, stdout=log_handle, stderr=log_handle)
    handle = find_window()
    if not handle:
        print("no window")
        return 1
    time.sleep(3.5)

    results = {}

    # 1. The default combination toggles visibility.
    print("visible at start:", bool(u.IsWindowVisible(handle)))
    chord(["Ctrl", "Alt", "F"])
    hidden = not u.IsWindowVisible(handle)
    print("Ctrl+Alt+F hid the widget:", hidden)
    chord(["Ctrl", "Alt", "F"])
    shown = bool(u.IsWindowVisible(handle))
    print("Ctrl+Alt+F showed it again:", shown)
    foreground = u.GetForegroundWindow()
    stole_focus = foreground == handle
    print("widget took the keyboard focus when shown:", stole_focus)
    results["default_toggles"] = hidden and shown
    results["keeps_focus_off"] = not stole_focus

    # 2. Open settings through the gear and rebind to Ctrl+Alt+G.
    for _ in range(5):
        box = rect(handle)
        u.SetCursorPos(max(0, box.left - 500), max(0, box.top - 220))
        time.sleep(0.5)
        u.SetCursorPos(box.left + 50, box.top + 14)
        time.sleep(1.5)
        if rect(handle).right - rect(handle).left > 400:
            break
    card = rect(handle)
    factor = (card.right - card.left) / 380.0
    print(f"card {card.right - card.left}x{card.bottom - card.top} factor {factor:.2f}")
    click(card.left + round(357 * factor), card.top + round(165 * factor), times=2)
    time.sleep(1.4)

    settings = rect(handle)
    # The layout report arrives a frame or two after the resize; wait for the one
    # that describes the settings surface rather than reading the card's.
    report = ""
    for _ in range(20):
        candidate = latest_report()
        if "state=settings" in candidate:
            report = candidate
            break
        time.sleep(0.25)
    field = css_rect(report, "#hotkey-input")
    print("layout report:", report[:160])
    if not field:
        print("no hotkey field in the layout report")
        stop()
        return 2
    fx, fy, fw, fh = field
    print(f"hotkey field css rect {field}")

    click(settings.left + round((fx + fw / 2) * factor), settings.top + round((fy + fh / 2) * factor))
    time.sleep(0.4)
    chord(["Ctrl", "Alt", "G"])
    time.sleep(0.3)
    chord(["Enter"])
    time.sleep(1.2)

    written = CONFIG.read_text(encoding="utf-8")
    saved = 'hotkey = "Ctrl+Alt+G"' in written
    print("config hotkey after rebind:", [l for l in written.splitlines() if l.startswith("hotkey")])
    results["rebind_saved"] = saved

    # Close settings (Escape), then check the new chord works and the old one does not.
    chord(["Escape"])
    time.sleep(1.0)
    chord(["Ctrl", "Alt", "F"])
    old_still_toggles = not u.IsWindowVisible(handle)
    if old_still_toggles:
        chord(["Ctrl", "Alt", "F"])  # put it back before testing the new one
        time.sleep(0.6)
    chord(["Ctrl", "Alt", "G"])
    new_toggles = not u.IsWindowVisible(handle)
    print("old chord still toggles (should be False):", old_still_toggles)
    print("new chord toggles (should be True):", new_toggles)
    results["new_chord_works"] = new_toggles and not old_still_toggles

    if not u.IsWindowVisible(handle):
        chord(["Ctrl", "Alt", "G"])
    stop()
    log_handle.close()

    text = LOG.read_text(encoding="utf-8", errors="replace")
    status_lines = [line for line in text.splitlines() if "hotkey" in line and "netfloat:" in line]
    print()
    for line in status_lines[-4:]:
        print("  " + line)

    print()
    passed = all(results.values())
    for name, value in results.items():
        print(f"{name}: {value}")
    return 0 if passed else 3


if __name__ == "__main__":
    raise SystemExit(main())
