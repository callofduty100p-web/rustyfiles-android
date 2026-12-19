#!/usr/bin/env python3
"""Unit tests for bench/gate.py using synthetic deltas (stdlib unittest only).

Run: python bench/test_gate.py   (or: python -m unittest discover -s bench -p "test_*.py")
"""

from __future__ import annotations

import copy
import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gate  # noqa: E402


def report(metrics, kind="host", label="synthetic"):
    return {
        "schema": "rfa-bench/1",
        "kind": kind,
        "device": {"label": label},
        "metrics": metrics,
    }


BASE = report(
    {
        "list_100k_ms": 100.0,
        "arena_heap_100k_bytes": 5_000_000,
        "binary_size_bytes": 1_000_000,
        "list_1k_ms": 10.0,
    }
)


class CompareTests(unittest.TestCase):
    def test_identical_passes(self):
        result = gate.compare(report(dict(BASE["metrics"])), BASE)
        self.assertEqual(result["verdict"], "pass")
        self.assertEqual(result["failures"], [])
        self.assertTrue(all(r["delta_pct"] == 0.0 for r in result["rows"]))

    def test_exactly_ten_percent_passes(self):
        cur = report(dict(BASE["metrics"], list_100k_ms=110.0))
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "pass")
        row = {r["metric"]: r for r in result["rows"]}["list_100k_ms"]
        self.assertAlmostEqual(row["delta_pct"], 10.0)
        self.assertEqual(row["status"], "pass")

    def test_just_over_ten_percent_fails(self):
        cur = report(dict(BASE["metrics"], list_100k_ms=110.01))
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "fail")
        self.assertEqual([f["metric"] for f in result["failures"]], ["list_100k_ms"])

    def test_improvement_passes(self):
        cur = report(dict(BASE["metrics"], list_100k_ms=40.0))
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "pass")
        row = {r["metric"]: r for r in result["rows"]}["list_100k_ms"]
        self.assertLess(row["delta_pct"], 0)
        self.assertEqual(row["status"], "pass")

    def test_missing_metric_fails(self):
        metrics = dict(BASE["metrics"])
        del metrics["arena_heap_100k_bytes"]
        result = gate.compare(report(metrics), BASE)
        self.assertEqual(result["verdict"], "fail")
        self.assertEqual(result["missing"], ["arena_heap_100k_bytes"])
        self.assertEqual(result["failures"][0]["metric"], "arena_heap_100k_bytes")
        self.assertIn("missing", result["failures"][0]["reason"])

    def test_new_metric_is_informational(self):
        cur = report(dict(BASE["metrics"], brand_new_metric_ms=999.0))
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "pass")
        self.assertEqual(result["new_metrics"], ["brand_new_metric_ms"])
        self.assertEqual(len(result["rows"]), 4)

    def test_binary_size_regression_fails_and_is_flagged(self):
        cur = report(dict(BASE["metrics"], binary_size_bytes=1_100_001))
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "fail")
        row = {r["metric"]: r for r in result["rows"]}["binary_size_bytes"]
        self.assertTrue(row["binary_size"])
        self.assertEqual(row["status"], "fail")
        text = gate.format_report(result)
        self.assertIn("Binary size:", text)
        self.assertIn("binary_size_bytes", text)

    def test_zero_baseline(self):
        base = report({"cold_start_ms": 0.0})
        self.assertEqual(gate.compare(report({"cold_start_ms": 0.0}), base)["verdict"], "pass")
        result = gate.compare(report({"cold_start_ms": 1.0}), base)
        self.assertEqual(result["verdict"], "fail")
        self.assertIsNone(result["rows"][0]["delta_pct"])

    def test_custom_budget(self):
        cur = report(dict(BASE["metrics"], list_100k_ms=105.0))
        self.assertEqual(gate.compare(cur, BASE, budget=0.10)["verdict"], "pass")
        self.assertEqual(gate.compare(cur, BASE, budget=0.02)["verdict"], "fail")

    def test_multiple_failures_reported(self):
        cur = report(
            dict(
                BASE["metrics"],
                list_100k_ms=130.0,
                list_1k_ms=12.0,
                arena_heap_100k_bytes=5_600_000,
            )
        )
        result = gate.compare(cur, BASE)
        self.assertEqual(result["verdict"], "fail")
        self.assertEqual(
            sorted(f["metric"] for f in result["failures"]),
            ["arena_heap_100k_bytes", "list_100k_ms", "list_1k_ms"],
        )

    def test_device_kind_mismatch_is_reported_not_fatal(self):
        cur = report(dict(BASE["metrics"]), kind="host", label="host-pc")
        base = report(dict(BASE["metrics"]), kind="device", label="pixel")
        result = gate.compare(cur, base)
        self.assertEqual(result["verdict"], "pass")
        self.assertEqual(result["current_kind"], "host")
        self.assertEqual(result["baseline_kind"], "device")


class ValidationTests(unittest.TestCase):
    def test_rejects_wrong_schema(self):
        bad = report({"a_ms": 1.0})
        bad["schema"] = "other/1"
        with self.assertRaises(gate.GateError):
            gate.validate_report(bad)

    def test_rejects_non_numeric_metric(self):
        with self.assertRaises(gate.GateError):
            gate.validate_report(report({"a_ms": "fast"}))

    def test_rejects_non_finite_metric(self):
        with self.assertRaises(gate.GateError):
            gate.validate_report(report({"a_ms": float("nan")}))

    def test_rejects_empty_metrics(self):
        with self.assertRaises(gate.GateError):
            gate.validate_report(report({}))

    def test_validate_report_accepts_valid(self):
        gate.validate_report(copy.deepcopy(BASE))


class CliTests(unittest.TestCase):
    def run_gate(self, current, baseline):
        with tempfile.TemporaryDirectory() as tmp:
            cur_path = os.path.join(tmp, "cur.json")
            base_path = os.path.join(tmp, "base.json")
            gate_path = os.path.join(tmp, "gate.json")
            with open(cur_path, "w", encoding="utf-8") as fh:
                json.dump(current, fh)
            with open(base_path, "w", encoding="utf-8") as fh:
                json.dump(baseline, fh)
            proc = subprocess.run(
                [
                    sys.executable,
                    os.path.join(HERE, "gate.py"),
                    "--current",
                    cur_path,
                    "--baseline",
                    base_path,
                    "--json-out",
                    gate_path,
                ],
                capture_output=True,
                text=True,
            )
            out = None
            if os.path.exists(gate_path):
                with open(gate_path, "r", encoding="utf-8") as fh:
                    out = json.load(fh)
            return proc, out

    def test_cli_pass_exit_zero(self):
        proc, out = self.run_gate(report(dict(BASE["metrics"])), BASE)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("PASS", proc.stdout)
        self.assertEqual(out["verdict"], "pass")

    def test_cli_regression_exit_one(self):
        proc, out = self.run_gate(report(dict(BASE["metrics"], list_100k_ms=111.0)), BASE)
        self.assertEqual(proc.returncode, 1, proc.stderr)
        self.assertIn("FAIL", proc.stdout)
        self.assertEqual(out["verdict"], "fail")
        self.assertEqual(out["failures"][0]["metric"], "list_100k_ms")

    def test_cli_bad_schema_exit_two(self):
        bad = {"schema": "nope", "metrics": {"a": 1}}
        proc, _ = self.run_gate(bad, BASE)
        self.assertEqual(proc.returncode, 2)
        self.assertIn("gate error", proc.stderr)

    def test_cli_missing_file_exit_two(self):
        proc = subprocess.run(
            [
                sys.executable,
                os.path.join(HERE, "gate.py"),
                "--current",
                os.path.join(HERE, "does-not-exist.json"),
                "--baseline",
                os.path.join(HERE, "does-not-exist-either.json"),
            ],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 2)
        self.assertIn("gate error", proc.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
