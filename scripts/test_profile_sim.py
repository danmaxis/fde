"""Profiling report contracts, with no Cargo or wall-time assertions."""
import copy
import json
import subprocess
import unittest
from pathlib import Path
from unittest.mock import Mock

from scripts.profile_sim import batch_sizes, merge_profiles, render_markdown, run_case


def profile(elapsed=100, calls=2, percentile=90):
    return {
        "schema_version": 1, "enabled": True, "retained": calls, "dropped": 0,
        "timings_inclusive": True,
        "phases": {"whole_tick": {
            "calls": calls, "work_items": 30, "total_elapsed_ns": elapsed,
            "mean_ns": elapsed // calls, "p50_ns": percentile, "p95_ns": percentile,
            "max_ns": percentile, "totals_saturated": False,
        }},
        "process": {"cpu_ticks": {"Available": 0}, "rss_bytes": {"Unavailable": "Overflow"}},
    }


class ProfileTests(unittest.TestCase):
    def test_batches_are_bounded_and_preserve_the_requested_tick_count(self):
        self.assertEqual(batch_sizes(0), [0])
        self.assertEqual(batch_sizes(65), [32, 32, 1])
        self.assertEqual(sum(batch_sizes(481)), 481)
        for count in [-1, True, 1.5]:
            with self.assertRaises(ValueError):
                batch_sizes(count)

    def test_aggregation_keeps_quantiles_per_batch_and_honest_metrics(self):
        a, b = profile(), profile(900, 3, 800)
        b["dropped"] = 7
        b["phases"]["whole_tick"]["totals_saturated"] = True
        result = merge_profiles([a, b])
        phase = result["phases"]["whole_tick"]
        self.assertEqual(phase["calls"], 5)
        self.assertEqual(phase["total_elapsed_ns"], 1000)
        self.assertEqual(phase["mean_ns"], 200)
        self.assertEqual(phase["max_ns"], 800)
        self.assertEqual([row["p95_ns"] for row in phase["batch_quantiles"]], [90, 800])
        self.assertTrue(phase["totals_saturated"])
        self.assertEqual(result["dropped"], 7)
        self.assertEqual(result["process_by_batch"][0], a["process"])

    def test_malformed_or_disabled_profile_is_not_reported_as_zero(self):
        for invalid in [{}, {**profile(), "enabled": False}, {**profile(), "schema_version": 9}]:
            with self.assertRaises(ValueError):
                merge_profiles([invalid])
        invalid = copy.deepcopy(profile())
        invalid["phases"]["whole_tick"]["calls"] = -1
        with self.assertRaises(ValueError):
            merge_profiles([invalid])

    def test_run_compares_complete_canonical_results_and_sets_subprocess_bounds(self):
        canonical = {"tick": 1, "state_version": 1, "state_hash": "a" * 64, "events": [], "input_log": []}
        runner = Mock(side_effect=[
            subprocess.CompletedProcess([], 0, json.dumps({**canonical, "profiler": None}), ""),
            subprocess.CompletedProcess([], 0, json.dumps({**canonical, "profiler": profile()}), ""),
        ])
        result = run_case(Path("/test/fde-cli"), 42, 101, 1, 7, runner=runner)
        self.assertEqual(result["state_hash"], "a" * 64)
        self.assertEqual(result["population"], 101)
        for call in runner.call_args_list:
            self.assertEqual(call.kwargs["timeout"], 7)
            self.assertEqual(call.kwargs["encoding"], "utf-8")
            self.assertNotIn("shell", call.kwargs)
        runner = Mock(side_effect=[
            subprocess.CompletedProcess([], 0, json.dumps({**canonical, "profiler": None}), ""),
            subprocess.CompletedProcess([], 0, json.dumps({**canonical, "events": ["different"], "profiler": profile()}), ""),
        ])
        with self.assertRaisesRegex(ValueError, "canonical"):
            run_case(Path("/test/fde-cli"), 42, 30, 1, 7, runner=runner)

    def test_markdown_labels_inclusive_windows_and_does_not_sum_phases(self):
        report = {"cases": [{"seed": 42, "population": 30, "ticks": 1, "profile": merge_profiles([profile()])}]}
        markdown = render_markdown(report)
        self.assertIn("inclusive", markdown)
        self.assertIn("retained", markdown)
        self.assertIn("whole_tick", markdown)
        self.assertIn("100.00%", markdown)
        self.assertNotIn("Grand total", markdown)


if __name__ == "__main__":
    unittest.main()
