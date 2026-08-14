#!/usr/bin/env python3
"""Record a disabled-feature baseline (S0.4) for the current commit.

Usage: python3 scripts/record-baseline.py
Writes docs/track/2026-07-10-02-roadmap-stage9/research/baselines/<commit>.json
"""
import json
import os
import subprocess
import sys
import tempfile

BASELINE_DIR = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "docs",
    "track",
    "2026-07-10-02-roadmap-stage9",
    "research",
    "baselines",
)


def main() -> int:
    commit = (
        subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"], capture_output=True, text=True
        )
        .stdout.strip()
    )
    report = os.path.join(tempfile.gettempdir(), "zlf-baseline-report.json")
    env = dict(os.environ, ZLF_STRESS_REPORT=report)
    result = subprocess.run(
        [
            "cargo",
            "test",
            "-p",
            "zlf-query",
            "--test",
            "long_running_report",
            "--",
            "--ignored",
            "--nocapture",
        ],
        env=env,
    )
    if result.returncode != 0:
        print("baseline run failed", file=sys.stderr)
        return result.returncode
    os.makedirs(BASELINE_DIR, exist_ok=True)
    target = os.path.join(BASELINE_DIR, f"{commit}.json")
    with open(report) as handle:
        payload = json.load(handle)
    with open(target, "w") as handle:
        json.dump(payload, handle, indent=2)
    print(f"baseline recorded: {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
