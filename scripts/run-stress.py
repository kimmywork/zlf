#!/usr/bin/env python3
"""Run the long-running report harness (S0.3) and pretty-print the report.

Usage: python3 scripts/run-stress.py [--report PATH]
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", default=None, help="report output path")
    args = parser.parse_args()

    report = args.report or os.path.join(tempfile.gettempdir(), "zlf-stress-report.json")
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
        print("stress harness failed", file=sys.stderr)
        return result.returncode
    with open(report) as handle:
        payload = json.load(handle)
    print(json.dumps(payload, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
