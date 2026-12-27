#!/usr/bin/env python3
"""Tests packaging/part.py, with made-up packages and with those of this repository."""

import json
import subprocess
import unittest

import part


def package(name, *tests):
    return {"name": name, "targets": [{"name": name, "kind": ["lib"]}, *({"name": test, "kind": ["test"]} for test in tests)]}


class Part(unittest.TestCase):
    shop = {"packages": [package("shop", "cart", "refund", "gallery"), package("shop-model", "sum", "gallery")]}

    def test_every_test_is_in_one_part_and_only_there(self):
        for of in (1, 2, 3):
            parts = [part.names(self.shop, n, of) for n in range(1, of + 1)]
            self.assertEqual(sorted(sum(parts, [])), ["cart", "gallery", "refund", "sum"], parts)

    def test_the_same_every_time(self):
        self.assertEqual(part.names(self.shop, 1, 2), part.names({"packages": self.shop["packages"][::-1]}, 1, 2))

    def test_the_first_part_has_what_is_no_file_below_tests(self):
        self.assertIn("--lib", part.arguments(self.shop, 1, 2))
        self.assertIn("--bins", part.arguments(self.shop, 1, 2))
        self.assertNotIn("--lib", part.arguments(self.shop, 2, 2))

    # `cargo test --test name` runs it in every package that has one of that name.
    def test_a_name_that_two_packages_have_is_asked_for_once(self):
        both = part.arguments(self.shop, 1, 2) + part.arguments(self.shop, 2, 2)
        self.assertEqual(both.count("gallery"), 1)

    def test_what_is_long_on_one_system_only_counts_there(self):
        shop = {"packages": [package("shop", "fit", "keyboard", "moving", "cart")]}
        self.assertEqual(part.names(shop, 1, 2, "windows"), ["fit"])
        self.assertEqual(sorted(part.names(shop, 1, 2, "macos") + part.names(shop, 2, 2, "macos")), ["cart", "fit", "keyboard", "moving"])
        self.assertNotIn("moving", next(p for p in (part.names(shop, n, 2, "macos") for n in (1, 2)) if "keyboard" in p))

    def test_a_kind_of_target_that_no_part_would_run_is_an_error(self):
        for kind in ("example", "bench"):
            odd = {"packages": [{"name": "shop", "targets": [{"name": "demo", "kind": [kind]}]}]}
            with self.assertRaises(SystemExit):
                part.names(odd, 1, 2)

    def test_a_part_that_does_not_exist_is_an_error(self):
        for n, of in ((0, 2), (3, 2)):
            with self.assertRaises(SystemExit):
                part.names(self.shop, n, of)

    def test_here_no_part_is_empty_and_the_slow_ones_exist(self):
        said = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], check=True, capture_output=True)
        here = json.loads(said.stdout)
        for system in ("windows", "macos"):
            one, two = part.names(here, 1, 2, system), part.names(here, 2, 2, system)
            self.assertTrue(len(one) > 10 and len(two) > 10, (one, two))
            self.assertEqual(len(one + two), len(set(one + two)), "a test is in both parts")
            named = set(part.SECONDS) | set(part.ON.get(system, {}))
            self.assertEqual(named - set(one + two), set(), "part.py names a test that is gone")


if __name__ == "__main__":
    unittest.main()
