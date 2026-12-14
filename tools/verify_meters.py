"""Check the meter row against Windows' own counters.

Launches NetFloat, hovers it open, screenshots the card and reads the same
numbers straight out of PowerShell so the two can be compared side by side.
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

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.FindWindowW.restype = wintypes.HWND
user32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.GetCursorPos.argtypes = [ctypes.POINTER(wintypes.POINT)]

PS = (
    "$cpu=(Get-Counter '\\Processor(_Total)\\% Processor Time').CounterSamples[0].CookedValue;"
    "$os=Get-CimInstance Win32_OperatingSystem;"
    "$ram=[math]::Round(100*($os.TotalVisibleMemorySize-$os.FreePhysicalMemory)/$os.TotalVisibleMemorySize,1);"
    "$gpu=0;"
    "try{$g=(Get-Counter '\\GPU Engine(*)\\Utilization Percentage' -ErrorAction Stop).CounterSamples;"
    "$gpu=[math]::Round(($g|Measure-Object CookedValue -Maximum).Maximum,1)}catch{};"
    "$tcp=0;"
    "for($i=0;$i -lt 3;$i++){"
    "$c=New-Object Net.Sockets.TcpClient;"
    "$sw=[Diagnostics.Stopwatch]::StartNew();"
    "try{$c.Connect('1.1.1.1',443);$sw.Stop();$tcp+=$sw.Elapsed.TotalMilliseconds}catch{};"
    "$c.Close()};"
    "$tcp=[math]::Round($tcp/3,1);"
    "$icmp=(Test-Connection -ComputerName 1.1.1.1 -Count 3 -ErrorAction SilentlyContinue | "
    "Measure-Object -Property ResponseTime -Average).Average;"
    "[pscustomobject]@{cpu=[math]::Round($cpu,1);ram=$ram;gpu=$gpu;"
    "tcp_connect_ms=$tcp;icmp_avg_ms=$icmp}|ConvertTo-Json -Compress"
)


def window_rect(handle):
    rect = wintypes.RECT()
    user32.GetWindowRect(handle, ctypes.byref(rect))
    return rect


def find_window(timeout=30):
    for _ in range(int(timeout / 0.4)):
        handle = user32.FindWindowW("NetFloat", None) or user32.FindWindowW(None, "NetFloat")
        if handle:
            return handle
        time.sleep(0.4)
    return 0


def main() -> int:
    origin = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(origin))

    proc = subprocess.Popen([str(EXE)])
    handle = find_window()
    if not handle:
        print("no window")
        return 1
    time.sleep(3.0)

    rest = window_rect(handle)
    grown = rest
    for attempt in range(5):
        # Move the pointer away first: if it is already sitting on the widget when
        # the page finishes loading there is no pointerenter transition to fire.
        user32.SetCursorPos(max(0, rest.left - 500), max(0, rest.top - 400))
        time.sleep(0.5)
        user32.SetCursorPos(rest.left + 60, rest.top + 18)
        time.sleep(1.5)
        grown = window_rect(handle)
        grew = (grown.right - grown.left) > (rest.right - rest.left) + 100
        print(f"attempt {attempt + 1}: {grown.right - grown.left}x{grown.bottom - grown.top} grew={grew}")
        if grew:
            break
    print(f"card: {grown.right - grown.left}x{grown.bottom - grown.top}")

    shot = Path(sys.argv[1] if len(sys.argv) > 1 else "meters.png").resolve()
    shot.parent.mkdir(parents=True, exist_ok=True)
    ImageGrab.grab(bbox=(grown.left, grown.top, grown.right, grown.bottom), all_screens=True).save(shot)
    print(f"capture: {shot}")

    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", PS], capture_output=True, text=True
    )
    try:
        windows = json.loads(out.stdout.strip())
    except json.JSONDecodeError:
        windows = {"error": out.stdout.strip()[:200] or out.stderr.strip()[:200]}
    print("windows counters:", json.dumps(windows))

    user32.SetCursorPos(origin.x, origin.y)
    proc.terminate()
    try:
        proc.wait(timeout=8)
    except subprocess.TimeoutExpired:
        proc.kill()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
