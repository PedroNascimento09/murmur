# SPDX-License-Identifier: AGPL-3.0-only
"""Run numbered desktop tasks against a running Murmur and score them.

Each task is one JSON object: id, text (the request Murmur hears), and one
check. Checks read the result on disk or in the reply, never the model:

- file_contains: path + text the file must hold
- file_exists: path must exist
- reply_contains: text the final reply must hold

The harness posts each request to POST /write, stamps the first step event
(first action) and the final event, then scores the check. It prints a
summary and writes the full report as JSON. It never claims a result for a
task it did not run: the report lists every task with its own timings.

Usage:
    python scripts/osworld_harness.py --tasks scripts/osworld_tasks.json
    python scripts/osworld_harness.py --tasks scripts/osworld_tasks.json --out report.json
"""

from __future__ import annotations

import argparse
import json
import time
import urllib.request
from pathlib import Path


def load_tasks(path: str) -> list[dict]:
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(data, list):
        raise ValueError("the tasks file must hold a JSON list")
    tasks = []
    for entry in data:
        if not isinstance(entry, dict):
            raise ValueError("every task must be a JSON object")
        task_id = str(entry.get("id", "")).strip()
        text = str(entry.get("text", "")).strip()
        check = entry.get("check")
        if not task_id or not text or not isinstance(check, dict):
            raise ValueError(f"task {task_id!r} needs id, text and check")
        kind = check.get("kind")
        if kind not in ("file_contains", "file_exists", "reply_contains"):
            raise ValueError(f"task {task_id} has an unknown check kind {kind!r}")
        tasks.append({"id": task_id, "text": text, "check": check})
    return tasks


def parse_sse(lines, started: float) -> list[dict]:
    """Turn SSE data lines into events with millisecond offsets."""
    events = []
    for line in lines:
        line = line.strip()
        if not line.startswith("data:"):
            continue
        payload = line[5:].strip()
        if not payload:
            continue
        try:
            body = json.loads(payload)
        except ValueError:
            continue
        if not isinstance(body, dict):
            continue
        kind = next(
            (name for name in ("step", "token", "done", "error", "confirm", "paused", "stopped") if name in body),
            "other",
        )
        events.append({"kind": kind, "at_ms": round((time.perf_counter() - started) * 1000, 1), "body": body})
        if body.get("done"):
            break
    return events


def score(check: dict, reply: str) -> tuple[bool, str]:
    kind = check.get("kind")
    if kind == "reply_contains":
        wanted = str(check.get("text", ""))
        if wanted and wanted in reply:
            return True, "reply holds the text"
        return False, f"reply does not hold {wanted!r}"
    path = str(check.get("path", ""))
    if kind == "file_exists":
        ok = Path(path).exists()
        return (ok, "path exists" if ok else "path is missing")
    if kind == "file_contains":
        wanted = str(check.get("text", ""))
        try:
            held = Path(path).read_text(encoding="utf-8")
        except OSError:
            return False, "file is missing"
        if wanted in held:
            return True, "file holds the text"
        return False, f"file does not hold {wanted!r}"
    return False, "unknown check"


def median(values: list[float]) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    middle = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[middle]
    return (ordered[middle - 1] + ordered[middle]) / 2


def percentile(values: list[float], pct: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    rank = (len(ordered) - 1) * pct / 100.0
    low = int(rank)
    high = min(low + 1, len(ordered) - 1)
    frac = rank - low
    return ordered[low] + frac * (ordered[high] - ordered[low])


def run_task(base: str, token: str, task: dict, timeout: float) -> dict:
    request = json.dumps({"text": task["text"]}).encode("utf-8")
    http = urllib.request.Request(
        base.rstrip("/") + "/write",
        data=request,
        method="POST",
        headers={"Content-Type": "application/json", "Authorization": f"Bearer {token}"},
    )
    started = time.perf_counter()
    events: list[dict] = []
    reply = ""
    error = ""
    try:
        with urllib.request.urlopen(http, timeout=timeout) as answer:
            lines = (raw.decode("utf-8", "replace") for raw in answer)
            events = parse_sse(lines, started)
        for event in events:
            body = event["body"]
            if event["kind"] == "done" and isinstance(body.get("text"), str):
                reply = body["text"]
            if event["kind"] == "error":
                error = str(body.get("error", ""))
    except Exception as exc:  # noqa: BLE001 - the report must record the failure
        error = f"{type(exc).__name__}: {exc}"
    total_ms = round((time.perf_counter() - started) * 1000, 1)
    first_step = next((event["at_ms"] for event in events if event["kind"] == "step"), None)
    passed, note = score(task["check"], reply)
    if error:
        passed = False
        note = error
    return {
        "id": task["id"],
        "ok": passed,
        "note": note,
        "first_step_ms": first_step,
        "total_ms": total_ms,
        "events": len(events),
    }


def summarize(results: list[dict]) -> dict:
    passed = [item for item in results if item["ok"]]
    first_steps = [item["first_step_ms"] for item in results if item["first_step_ms"] is not None]
    totals = [item["total_ms"] for item in results]
    return {
        "tasks": len(results),
        "passed": len(passed),
        "success_rate": round(len(passed) / len(results), 3) if results else 0.0,
        "median_first_step_ms": round(median(first_steps), 1),
        "p95_first_step_ms": round(percentile(first_steps, 95), 1),
        "median_total_ms": round(median(totals), 1),
        "p95_total_ms": round(percentile(totals, 95), 1),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default="http://127.0.0.1:8787")
    parser.add_argument("--token", default="")
    parser.add_argument("--tasks", required=True)
    parser.add_argument("--timeout", type=float, default=120.0)
    parser.add_argument("--out", default="")
    parser.add_argument("--machine", default="")
    parser.add_argument("--model", default="")
    args = parser.parse_args()
    tasks = load_tasks(args.tasks)
    results = [run_task(args.base, args.token, task, args.timeout) for task in tasks]
    summary = summarize(results)
    report = {"machine": args.machine, "model": args.model, "summary": summary, "results": results}
    print(json.dumps(summary, indent=2))
    for item in results:
        state = "PASS" if item["ok"] else "FAIL"
        print(f"{state} {item['id']}: {item['note']} (first step {item['first_step_ms']} ms, total {item['total_ms']} ms)")
    if args.out:
        Path(args.out).write_text(json.dumps(report, indent=2), encoding="utf-8")
    return 0 if summary["passed"] == summary["tasks"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
