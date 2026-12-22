# SPDX-License-Identifier: AGPL-3.0-only
import contextlib
import json
import os
import re
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))

from dictate_cascade import CascadeEngine
from dictate_cascade.protocol import handle_line


MAX_REQUEST_LINE = 80_000_000


def request_seq(line: str) -> int:
    found = re.search(r'"seq"\s*:\s*(\d+)', line[:256])
    return int(found.group(1)) if found else 0


def answer(line: str, engine) -> dict:
    try:
        return handle_line(line, engine)
    except Exception as error:
        request = {}
        try:
            request = json.loads(line)
        except ValueError:
            pass
        seq = request.get("seq", 0) if isinstance(request, dict) else 0
        return {"op": "error", "seq": seq, "error": type(error).__name__}


def main() -> int:
    sys.stdin.reconfigure(encoding="utf-8", errors="replace")
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    engine = CascadeEngine(source=os.environ.get("DICTATE_CASCADE_SOURCE", "auto"))
    busy = threading.Lock()
    warm = os.environ.get("DICTATE_CASCADE_WARMUP", "1") != "0"
    warmed = False

    def background_warmup() -> None:
        if not warm:
            return
        for label in engine.warmup_stages():
            with busy:
                with contextlib.redirect_stdout(sys.stderr):
                    engine.warmup_stage(label)

    def watch_idle() -> None:
        while True:
            time.sleep(60)
            if not busy.acquire(blocking=False):
                continue
            try:
                dropped = engine.unload_if_idle()
            finally:
                busy.release()
            if dropped:
                print(
                    "unloaded " + ", ".join(dropped) + " after sitting idle",
                    file=sys.stderr,
                )

    threading.Thread(target=watch_idle, daemon=True).start()
    for line in sys.stdin:
        if len(line) > MAX_REQUEST_LINE:
            response = {"op": "error", "seq": request_seq(line), "error": "request is too large"}
            sys.stdout.write(json.dumps(response) + "\n")
            sys.stdout.flush()
            continue
        if not line.strip():
            continue
        first = not warmed
        if first:
            response = answer(line, engine)
            warmed = True
        else:
            with busy:
                response = answer(line, engine)
        sys.stdout.write(json.dumps(response) + "\n")
        sys.stdout.flush()
        if first:
            threading.Thread(target=background_warmup, daemon=True).start()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
