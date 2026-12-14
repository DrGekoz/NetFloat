"""Prove today's totals survive a restart: run, stop, read the file, run again.

Deletes the stats file first so the first number is definitely this run's.
"""

import json
import os
import subprocess
import time
from pathlib import Path

EXE = Path(r"F:\aaaaaVIBECODING\NetFloat\src-tauri\target\release\netfloat.exe")
STATS = Path(os.environ["APPDATA"]) / "NetFloat" / "stats.json"


def stop_all() -> None:
    subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         "Stop-Process -Name netfloat -Force -ErrorAction SilentlyContinue"],
        capture_output=True,
    )
    time.sleep(1.0)


def read_stats(label: str):
    if not STATS.exists():
        print(f"{label}: no stats file")
        return None
    data = json.loads(STATS.read_text(encoding="utf-8"))
    print(f"{label}: date={data['date']} down={data['down']:,}B up={data['up']:,}B")
    return data


def main() -> int:
    stop_all()
    if STATS.exists():
        STATS.unlink()
    print(f"stats file: {STATS}")
    print("cleared")

    first = subprocess.Popen([str(EXE)])
    time.sleep(22)  # long enough for the 15-tick periodic write
    alive = first.poll() is None
    print(f"run 1 alive after 22s: {alive}")
    stop_all()
    run1 = read_stats("after run 1")

    second = subprocess.Popen([str(EXE)])
    time.sleep(20)  # longer than the 15-tick save interval, so run 2 writes too
    stop_all()
    run2 = read_stats("after run 2")

    ok = bool(run1 and run2 and run2["down"] >= run1["down"] and run2["down"] > 0)
    print(f"\ncarried over instead of resetting: {ok}")
    if run1 and run2:
        print(f"delta: +{run2['down'] - run1['down']:,}B down, "
              f"+{run2['up'] - run1['up']:,}B up")
    return 0 if ok else 3


if __name__ == "__main__":
    raise SystemExit(main())
