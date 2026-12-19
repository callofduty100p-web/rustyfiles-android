#!/usr/bin/env python3
"""Regression gate for RustyFiles benchmark reports (stdlib only; Python 3.8+).

Compares a current `rfa-bench/1` JSON report against a stored baseline in
`bench/baselines/` and FAILS (exit 1) when any baseline metric is missing from the
current report or exceeds the baseline by more than the budget (default +10%).

Every metric in the report is lower-is-better (`_ms` timings, `_bytes` sizes/heap).
A delta of exactly +10.0% passes ("more than 10%" is the failure rule). Improvements
and brand-new metrics never fail. Binary-size metrics (keys containing `bin`/`binary`
and ending in `_bytes`, plus `apk_size_bytes`) are highlighted in the summary.

Usage:
  python bench/gate.py --current <report.json> --baseline <baseline.json>
                       [--budget 0.10] [--json-out <gate.json>] [--quiet]

Exit codes: 0 = pass, 1 = regression, 2 = usage/schema error.
"""

from __future__ import annotations

import argparse
import json
import math
import sys

DEFAULT_BUDGET = 0.10
SCHEMA = "rfa-bench/1"


class GateError(Exception):
    """Invalid report or baseline file."""


def load_report(path):
    try:
        with open(path, "r", encoding="utf-8") as fh:
            data = json.load(fh)
    except OSError as exc:
        raise GateError(f"cannot read {path}: {exc}") from exc
    except json.JSONDecodeError as exc:
        raise GateError(f"invalid JSON in {path}: {exc}") from exc
    validate_report(data, path)
    return data


def validate_report(data, path="<report>"):
    if not isinstance(data, dict):
        raise GateError(f"{path}: report must be a JSON object")
    schema = data.get("schema")
    if schema != SCHEMA:
        raise GateError(f"{path}: unsupported schema {schema!r} (expected {SCHEMA!r})")
    metrics = data.get("metrics")
    if not isinstance(metrics, dict) or not metrics:
        raise GateError(f"{path}: 'metrics' must be a non-empty object")
    for key, value in metrics.items():
        if not isinstance(key, str) or not key:
            raise GateError(f"{path}: metric names must be non-empty strings")
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise GateError(f"{path}: metric {key!r} must be a number, got {type(value).__name__}")
        if not math.isfinite(float(value)):
            raise GateError(f"{path}: metric {key!r} is not finite")


def is_binary_size_metric(key):
    if key in ("apk_size_bytes", "binary_size_bytes"):
        return True
    return key.endswith("_bytes") and ("bin" in key or "apk" in key)


def compare(current, baseline, budget=DEFAULT_BUDGET):
    """Compare two reports. Returns a result dict; never raises for regressions."""
    if budget < 0:
        raise GateError("budget must be >= 0")
    cur_metrics = current["metrics"]
    base_metrics = baseline["metrics"]
    rows = []
    failures = []
    missing = []
    for key in sorted(base_metrics):
        base = float(base_metrics[key])
        row = {
            "metric": key,
            "baseline": base,
            "current": None,
            "delta": None,
            "delta_pct": None,
            "status": "pass",
            "binary_size": is_binary_size_metric(key),
        }
        if key not in cur_metrics:
            row["status"] = "missing"
            missing.append(key)
            failures.append({"metric": key, "reason": "missing from current report"})
            rows.append(row)
            continue
        cur = float(cur_metrics[key])
        row["current"] = cur
        if base <= 0:
            # No meaningful percentage delta from zero/non-positive baseline.
            if cur <= 0:
                row["delta"] = 0.0
                row["delta_pct"] = 0.0
            else:
                row["status"] = "fail"
                failures.append(
                    {
                        "metric": key,
                        "reason": f"baseline is {base:g} and current is {cur:g} (> baseline, cannot compute %)",
                    }
                )
            rows.append(row)
            continue
        delta = (cur - base) / base
        row["delta"] = delta
        row["delta_pct"] = delta * 100.0
        if delta > budget:
            row["status"] = "fail"
            failures.append(
                {
                    "metric": key,
                    "reason": f"+{delta * 100:.2f}% exceeds budget +{budget * 100:.2f}%",
                }
            )
        rows.append(row)
    new_metrics = sorted(k for k in cur_metrics if k not in base_metrics)
    verdict = "pass" if not failures else "fail"
    return {
        "schema": "rfa-gate/1",
        "verdict": verdict,
        "budget": budget,
        "current_kind": current.get("kind"),
        "baseline_kind": baseline.get("kind"),
        "current_label": (current.get("device") or {}).get("label"),
        "baseline_label": (baseline.get("device") or {}).get("label"),
        "rows": rows,
        "new_metrics": new_metrics,
        "missing": missing,
        "failures": failures,
    }


def format_row_value(value):
    if value is None:
        return "n/a"
    if float(value).is_integer() and abs(value) >= 1000:
        return f"{int(value):,}"
    return f"{value:.3f}".rstrip("0").rstrip(".") if abs(value) < 1000 else f"{value:,.1f}"


def format_report(result):
    lines = []
    label_cur = result.get("current_label") or "?"
    label_base = result.get("baseline_label") or "?"
    lines.append(
        f"Regression gate: current={label_cur} ({result.get('current_kind')}) "
        f"baseline={label_base} ({result.get('baseline_kind')}) budget=+{result['budget'] * 100:.2f}%"
    )
    name_w = max([len("Metric")] + [len(r["metric"]) for r in result["rows"]]) + 2
    lines.append(f"{'Metric':<{name_w}} {'Baseline':>14} {'Current':>14} {'Delta':>10}  Status")
    lines.append("-" * (name_w + 14 + 14 + 10 + 10))
    for row in result["rows"]:
        if row["delta_pct"] is None:
            delta = "n/a"
        else:
            delta = f"{row['delta_pct']:+.2f}%"
        marker = "*" if row["binary_size"] else " "
        lines.append(
            f"{marker}{row['metric']:<{name_w - 1}} {format_row_value(row['baseline']):>14} "
            f"{format_row_value(row['current']):>14} {delta:>10}  {row['status'].upper()}"
        )
    for key in result["new_metrics"]:
        lines.append(f" +{key}: new metric (not in baseline; informational)")
    binary_rows = [r for r in result["rows"] if r["binary_size"]]
    if binary_rows:
        lines.append("Binary size:")
        for row in binary_rows:
            if row["current"] is None:
                lines.append(f"  {row['metric']}: MISSING")
            else:
                pct = "n/a" if row["delta_pct"] is None else f"{row['delta_pct']:+.2f}%"
                lines.append(
                    f"  {row['metric']}: baseline {format_row_value(row['baseline'])} -> "
                    f"current {format_row_value(row['current'])} ({pct}) [{row['status']}]"
                )
    if result["failures"]:
        lines.append(f"FAIL: {len(result['failures'])} regression(s):")
        for failure in result["failures"]:
            lines.append(f"  - {failure['metric']}: {failure['reason']}")
    else:
        lines.append(
            f"PASS: {len(result['rows'])} metric(s) within +{result['budget'] * 100:.2f}% budget"
        )
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description="RustyFiles benchmark regression gate (+10% budget)")
    parser.add_argument("--current", required=True, help="current rfa-bench/1 report JSON")
    parser.add_argument("--baseline", required=True, help="stored baseline rfa-bench/1 JSON")
    parser.add_argument(
        "--budget",
        type=float,
        default=DEFAULT_BUDGET,
        help=f"maximum allowed regression as a fraction (default {DEFAULT_BUDGET})",
    )
    parser.add_argument("--json-out", help="optional path for the machine-readable gate result")
    parser.add_argument("--quiet", action="store_true", help="only print failures/summary line")
    args = parser.parse_args(argv)
    try:
        current = load_report(args.current)
        baseline = load_report(args.baseline)
        result = compare(current, baseline, args.budget)
    except GateError as exc:
        print(f"gate error: {exc}", file=sys.stderr)
        return 2
    if args.quiet:
        if result["verdict"] == "pass":
            print(f"PASS: {len(result['rows'])} metrics within +{result['budget'] * 100:.2f}%")
        else:
            print(f"FAIL: {len(result['failures'])} regression(s)")
            for failure in result["failures"]:
                print(f"  - {failure['metric']}: {failure['reason']}")
    else:
        print(format_report(result))
    if args.json_out:
        with open(args.json_out, "w", encoding="utf-8") as fh:
            json.dump(result, fh, indent=2)
            fh.write("\n")
    return 0 if result["verdict"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
