#!/usr/bin/env python3
"""Tests packaging/ready.py with a made-up GitHub, and that the workflows are as it expects them."""

import copy
import pathlib
import re
import unittest

import ready

REPO = "deniz/shop"
WORKFLOWS = pathlib.Path(__file__).resolve().parent.parent / ".github" / "workflows"
MAIN, BEFORE, HEAD, TESTED = "a" * 40, "b" * 40, "c" * 40, "d" * 40
SAME, OTHER = "1" * 40, "2" * 40


def run(number, workflow, commit, event="push", conclusion="success", **more):
    return {"id": number, "path": f".github/workflows/{workflow}", "head_sha": commit, "event": event,
            "head_branch": "main" if event == "push" else "feature/deniz/cart", "conclusion": conclusion,
            "head_repository": {"full_name": REPO}, "referenced_workflows": [], **more}


def called(commit=TESTED, ref="refs/pull/7/merge", file="package.yml"):
    return {"path": f"{REPO}/.github/workflows/{file}@{commit}", "sha": commit, "ref": ref}


class GitHub:
    """main is a merge of HEAD. Its package is built, its tests still run, and the pull request was green."""

    def __init__(self):
        self.runs = {
            1: run(1, "build.yml", HEAD, "pull_request", referenced_workflows=[called()]),
            2: run(2, "package.yml", MAIN),
            3: run(3, "build.yml", MAIN, conclusion=None),
        }
        self.jobs = {1: {name: "success" for name in ready.JOBS}, 2: {"release for windows": "success"}, 3: {"linux": None}}
        self.commits = {
            MAIN: {"tree": {"sha": SAME}, "parents": [{"sha": BEFORE}, {"sha": HEAD}]},
            TESTED: {"tree": {"sha": SAME}, "parents": [{"sha": BEFORE}, {"sha": HEAD}]},
        }
        self.tags = {}
        self.unlisted = set()

    def __call__(self, path):
        path, _, query = path.partition("?")
        query = dict(part.split("=") for part in query.split("&") if part)
        kind, *rest = path.split("/")
        if kind == "git" and rest[0] == "commits":
            return copy.deepcopy(self.commits.get(rest[1]))
        if kind == "git":
            return [{"ref": f"refs/tags/{tag}", "object": {"sha": sha}} for tag, sha in self.tags.items()]
        if rest[0] == "workflows":
            found = [one for one in self.runs.values() if one["path"].endswith("/" + rest[1]) and one["head_sha"] == query["head_sha"]
                     and query.get("event", one["event"]) == one["event"] and one["id"] not in self.unlisted]
            return {"total_count": len(found), "workflow_runs": copy.deepcopy(found)}
        if rest[-1] == "jobs":
            found = [{"name": name, "conclusion": conclusion} for name, conclusion in self.jobs[int(rest[1])].items()]
            return {"total_count": len(found), "jobs": found}
        return copy.deepcopy(self.runs[int(rest[1])])


class Ready(unittest.TestCase):
    def setUp(self):
        self.github = GitHub()

    def look(self, seen=None):
        return ready.ready(self.github, REPO, MAIN, seen)

    def waits(self, because):
        build, why = self.look()
        self.assertIsNone(build, why)
        self.assertIn(because, why)

    # --- without waiting

    def test_what_a_pull_request_tested_to_the_last_byte_does_not_wait(self):
        build, why = self.look()
        self.assertEqual(build, 2, why)
        self.assertIn("run 1", why)

    def test_the_files_are_those_of_main_and_never_those_of_the_pull_request(self):
        self.github.runs[9] = run(9, "package.yml", MAIN, "pull_request", head_branch="main")
        self.assertEqual(self.look()[0], 2)
        del self.github.runs[2]
        self.waits("no build of the release")

    def test_a_branch_called_main_of_a_fork_is_not_main(self):
        self.github.runs[2]["head_repository"] = {"full_name": "elif/shop"}
        self.waits("no build of the release")

    def test_a_release_that_was_not_built_does_not_go_out(self):
        for conclusion in (None, "failure", "cancelled"):
            self.github.runs[2]["conclusion"] = conclusion
            self.waits("no build of the release")

    def test_the_newest_build_of_the_release_is_taken(self):
        self.github.runs[12] = run(12, "package.yml", MAIN, "workflow_dispatch", head_branch="main")
        self.assertEqual(self.look()[0], 12)

    # --- what is no proof

    def test_another_tree_waits(self):
        self.github.commits[TESTED]["tree"]["sha"] = OTHER
        self.waits("other files")

    def test_a_fork_waits(self):
        self.github.runs[1]["head_repository"] = {"full_name": "elif/shop"}
        self.waits("fork")
        self.github.runs[1]["head_repository"] = None
        self.waits("fork")

    def test_a_run_that_is_not_green_waits(self):
        for conclusion in (None, "failure", "cancelled"):
            self.github.runs[1]["conclusion"] = conclusion
            self.waits("not green")

    def test_a_job_that_was_left_out_waits(self):
        for name in ready.JOBS:
            self.github.jobs[1] = {**{job: "success" for job in ready.JOBS}, name: "skipped"}
            self.waits(name)
            del self.github.jobs[1][name]
            self.waits(name)

    def test_a_job_that_is_new_there_counts_too(self):
        self.github.jobs[1]["freebsd"] = "skipped"
        self.waits("freebsd")

    def test_only_what_github_noted_says_which_commit_was_tested(self):
        for noted in ([], [called(ref="refs/heads/main")], [called(ref=None)], [called(file="other.yml")], [called(), called(MAIN)],
                      [{**called(), "path": f"elif/shop/.github/workflows/package.yml@{TESTED}"}]):
            self.github.runs[1]["referenced_workflows"] = noted
            self.waits("which commit")

    def test_the_tested_commit_is_the_merge_of_this_pull_request(self):
        self.github.commits[TESTED]["parents"][1]["sha"] = OTHER
        self.waits("not the merge")
        del self.github.commits[TESTED]
        self.waits("not the merge")

    def test_a_commit_that_is_no_merge_waits(self):
        self.github.commits[MAIN]["parents"].pop()
        self.waits("no merge")

    def test_no_run_of_the_pull_request_waits(self):
        del self.github.runs[1]
        self.waits("no run")

    def test_one_proof_is_enough(self):
        self.github.runs[8] = run(8, "build.yml", HEAD, "pull_request", conclusion="cancelled")
        self.assertEqual(self.look()[0], 2)

    # --- the tests of main

    def test_without_proof_the_tests_of_main_decide(self):
        del self.github.runs[1]
        self.github.runs[3]["conclusion"] = "success"
        self.assertEqual(self.look()[0], 2)

    def test_what_main_already_found_wrong_is_not_released(self):
        for conclusion in ("failure", "cancelled", "timed_out"):
            self.github.jobs[3] = {"linux": conclusion, "macos 1 of 2": None}
            self.waits("linux")
        self.github.jobs[3] = {}
        self.github.runs[3]["conclusion"] = "startup_failure"
        self.waits("startup_failure")

    # Without them nobody would hear of it if the release was a mistake.
    def test_the_tests_of_main_have_to_run_beside_the_release(self):
        del self.github.runs[3]
        self.waits("have not started")

    def test_tests_that_were_started_again_and_passed_count(self):
        self.github.runs[3]["conclusion"] = "failure"
        self.github.runs[4] = run(4, "build.yml", MAIN, "workflow_dispatch", head_branch="main")
        self.assertEqual(self.look()[0], 2)

    def test_the_run_that_just_ended_counts_before_github_lists_it(self):
        self.github.unlisted.add(2)
        self.waits("no build of the release")
        self.assertEqual(self.look(seen=2)[0], 2)

    def test_a_run_of_another_commit_that_just_ended_does_not_count(self):
        self.github.runs[2]["head_sha"] = BEFORE
        self.assertIsNone(self.look(seen=2)[0])

    # --- a release that came out before main said no

    def test_red_tests_after_the_release_are_told(self):
        self.github.tags = {"app-1.0.8": BEFORE, "app-1.0.9": MAIN}
        self.assertIsNone(ready.regret(self.github, REPO, MAIN))
        self.github.jobs[3] = {"linux": "failure"}
        said = ready.regret(self.github, REPO, MAIN)
        for word in ("app-1.0.9", "linux", "higher number", "Do not delete"):
            self.assertIn(word, said)

    def test_red_tests_without_a_release_are_not(self):
        self.github.tags = {"app-1.0.8": BEFORE}
        self.github.jobs[3] = {"linux": "failure"}
        self.assertIsNone(ready.regret(self.github, REPO, MAIN))

    def test_nor_once_they_passed(self):
        self.github.tags = {"app-1.0.9": MAIN}
        self.github.runs[3]["conclusion"] = "failure"
        self.github.runs[4] = run(4, "build.yml", MAIN)
        self.assertIsNone(ready.regret(self.github, REPO, MAIN))


def jobs(text):
    """The jobs of a workflow by their id, each with its text."""
    parts = re.split(r"^  ([\w-]+):\n", text.partition("\njobs:\n")[2], flags=re.M)
    return dict(zip(parts[1::2], parts[2::2]))


class Workflows(unittest.TestCase):
    def setUp(self):
        self.build, self.package, self.release = (
            (WORKFLOWS / f"{name}.yml").read_text(encoding="utf-8") for name in ("build", "package", "release"))

    def test_the_jobs_of_a_pull_request_are_those_that_are_asked_for(self):
        named = []
        for job, text in jobs(self.build).items():
            name = re.search(r"^    name: (.*)", text, re.M)
            if job == "package":
                inside = [re.search(r"^    name: (.*)", inner, re.M)[1] for inner in jobs(self.package).values()]
                named += [f"package / {inner}" for inner in inside]
            elif name and "matrix" in name[1]:
                named += re.findall(r"^          - \{ name: ([^,]+),", text, re.M)
            else:
                named.append(name[1] if name else job)
        self.assertEqual(sorted(named), sorted(ready.JOBS))

    def test_checks_needs_every_other_job(self):
        needs = re.search(r"^    needs: \[(.*)\]", jobs(self.build)["checks"], re.M)[1].split(", ")
        self.assertEqual(sorted(needs), sorted(set(jobs(self.build)) - {"checks"}))

    # GitHub notes the commit of a workflow that is called. A fixed commit or branch would say nothing.
    def test_a_pull_request_calls_the_package_of_its_own_commit(self):
        self.assertIn("    uses: ./.github/workflows/package.yml\n", jobs(self.build)["package"])

    def test_main_builds_the_release_in_a_run_of_its_own(self):
        self.assertIn("github.event_name != 'push'", jobs(self.build)["package"])
        self.assertRegex(self.package, r"(?m)^  push:\n    branches: \[main\]$")
        self.assertRegex(self.package, r"(?m)^  workflow_call:$")
        self.assertRegex(self.release, r"(?m)^    workflows: \[build, package\]$")

    def test_only_the_job_that_releases_may_write(self):
        for text in (self.build, self.package):
            self.assertNotIn("write", re.findall(r"^ +\"?[\w-]+\"?: (read|write)$", text, re.M))
        writes = [job for job, text in jobs(self.release).items() if re.search(r": write$", text, re.M)]
        self.assertEqual(writes, ["release"])

    def test_deciding_is_no_change_of_the_program(self):
        unimportant = re.search(r"grep -qvE '([^']+)'", self.release)[1]
        for file in ("packaging/ready.py", "packaging/test-ready.py", ".github/workflows/package.yml"):
            self.assertRegex(file, unimportant)
        for file in ("packaging/windows/app.ps1", "packaging/third_party.py", "src/main.rs", "Cargo.lock"):
            self.assertNotRegex(file, unimportant)


if __name__ == "__main__":
    unittest.main()
