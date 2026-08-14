#!/usr/bin/env python3
"""Diff two stress/baseline reports. Fails only on schema mismatch — no
absolute performance assertions (S0 noise policy).

Usage: python3 scripts/diff-baseline.py <a.json> <b.json>
"""
import json
import sys

SCHEMA_KEYS = [
    "schema_version",
    "commit",
    "dataset",
    "limits",
    "wall_time_ms",
    "peak_rss_kib",
    "table_metrics",
    "provider_answers",
    "proof_nodes",
    "fallback_counts",
]


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    with open(sys.argv[1]) as handle:
        left = json.load(handle)
    with open(sys.argv[2]) as handle:
        right = json.load(handle)
    missing = [key for key in SCHEMA_KEYS if key not in left or key not in right]
    if missing:
        print(f"schema mismatch, missing keys: {missing}", file=sys.stderr)
        return 1
    print(f"schema ok: {sys.argv[1]} vs {sys.argv[2]}")
    print(f"  wall_time_ms: {left['wall_time_ms']} -> {right['wall_time_ms']}")
    print(f"  peak_rss_kib: {left['peak_rss_kib']} -> {right['peak_rss_kib']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
