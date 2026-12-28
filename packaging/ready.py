#!/usr/bin/env python3
"""Whether what main built may go out to people. It only asks GitHub (GH_REPO names the repository).

    python3 packaging/ready.py ready <commit of main> [<run that just ended>]
    python3 packaging/ready.py regret <commit of main>

`ready` prints `ready=true` and `build=<run of package.yml that holds the files>`, or `ready=false`,
and says why. The files always come from a run on main. They wait for the tests of main, unless a pull
request already tested the same files, byte by byte: then its green run is the proof, and the tests of
main run beside the release.

`regret` fails if the tests of main are red for a commit that is already released.

What a pull request tests is not its own commit but the merge that GitHub made of it and main at that
time, which is not what main gets if main moved on. A run cannot be asked which commit that was: what
it prints or uploads is written by the code under test. But GitHub itself notes the commit of every
workflow that a run calls from its own repository (`referenced_workflows`), and build.yml calls
package.yml that way. The trees of the two commits are compared. If they are equal, the pull request
also ran the same workflows as main, so its green says as much as that of main.
"""

import json
import os
import re
import subprocess
import sys

# Every job of a pull request that changes the program, by the name GitHub shows. One that is missing
# or was left out is no proof. test-ready.py compares this with build.yml.
JOBS = ["what this change touches", "format, title and commits", "licences and known vulnerabilities",
        "windows 1 of 2", "windows 2 of 2", "macos 1 of 2", "macos 2 of 2", "linux",
        "program for a mac", "package / release for windows", "checks"]


def github(path):
    """What GitHub answers, or None for what it does not have."""
    said = subprocess.run(["gh", "api", f"repos/{os.environ['GH_REPO']}/{path}"], capture_output=True, text=True, encoding="utf-8")
    if said.returncode and "(HTTP 404)" in said.stderr:
        return None
    if said.returncode:
        sys.exit(f"GitHub did not answer {path}: {said.stderr}")
    return json.loads(said.stdout)


def ours(run, repo):
    return (run["head_repository"] or {}).get("full_name") == repo


def on_main(ask, repo, workflow, commit, seen=None):
    """The runs of a workflow for this commit of main, the newest first. GitHub's list can be a moment
    late, so `seen`, the run that just ended, is asked for by itself."""
    runs = ask(f"actions/workflows/{workflow}/runs?head_sha={commit}&per_page=100")["workflow_runs"]
    if seen:
        runs.append(ask(f"actions/runs/{seen}"))
    runs = {run["id"]: run for run in runs
            if run["path"] == f".github/workflows/{workflow}" and run["head_sha"] == commit
            and run["event"] in ("push", "workflow_dispatch") and run["head_branch"] == "main" and ours(run, repo)}
    return [runs[number] for number in sorted(runs, reverse=True)]


def results(ask, run):
    """What became of each job. Of one that was started again the last time counts."""
    said = ask(f"actions/runs/{run['id']}/jobs?filter=latest&per_page=100")
    if said["total_count"] != len(said["jobs"]):
        sys.exit(f"run {run['id']} has more jobs than were read")
    return {job["name"]: job["conclusion"] for job in said["jobs"]}


def red(ask, runs):
    """What main's tests found wrong so far, or None. They may still be running."""
    if any(run["conclusion"] == "success" for run in runs):
        return None
    for run in runs:
        bad = [f"{name}: {result}" for name, result in results(ask, run).items() if result not in (None, "success", "skipped")]
        if not bad and run["conclusion"]:
            bad = [run["conclusion"]]
        if bad:
            return f"run {run['id']} on main is not green ({', '.join(bad)})"
    return None


def no_proof(ask, repo, run, main):
    """Why this run of a pull request does not show that `main` was tested, or None if it does."""
    if not ours(run, repo):
        return "it is of a fork"
    if run["path"] != ".github/workflows/build.yml" or run["event"] != "pull_request" or run["conclusion"] != "success":
        return "it is not green"
    noted = [call for call in run["referenced_workflows"]
             if call["path"] == f"{repo}/.github/workflows/package.yml@{call['sha']}"
             and re.fullmatch(r"refs/pull/\d+/merge", call.get("ref") or "")]
    if len(noted) != 1:
        return "GitHub did not note which commit it tested"
    tested = ask(f"git/commits/{noted[0]['sha']}")
    if not tested or [parent["sha"] for parent in tested["parents"]][1:] != [run["head_sha"]]:
        return "the commit it tested is not the merge of this pull request"
    if tested["tree"]["sha"] != main["tree"]["sha"]:
        return "it tested other files than main has now"
    jobs = results(ask, run)
    left = [name for name in {**dict.fromkeys(JOBS), **jobs} if jobs.get(name) != "success"]
    return f"these did not run: {', '.join(left)}" if left else None


def proof(ask, repo, commit):
    """Whether a pull request tested exactly the files of this commit, and what shows it."""
    main = ask(f"git/commits/{commit}")
    if len(main["parents"]) != 2:
        return False, "it is no merge of a pull request"
    head = main["parents"][1]["sha"]
    runs = ask(f"actions/workflows/build.yml/runs?event=pull_request&head_sha={head}&per_page=100")["workflow_runs"]
    reasons = []
    for run in runs:
        reason = no_proof(ask, repo, run, main)
        if not reason:
            return True, f"run {run['id']} of the pull request tested exactly these files"
        reasons.append(f"run {run['id']}: {reason}")
    return False, "; ".join(reasons) or "there is no run of the pull request"


def ready(ask, repo, commit, seen=None):
    """The run that holds the files if they may go out, else None; and why."""
    built = [run for run in on_main(ask, repo, "package.yml", commit, seen) if run["conclusion"] == "success"]
    if not built:
        return None, "there is no build of the release yet"
    tests = on_main(ask, repo, "build.yml", commit, seen)
    if any(run["conclusion"] == "success" for run in tests):
        return built[0]["id"], "the tests of main passed"
    if not tests:
        return None, "the tests of main have not started"
    wrong = red(ask, tests)
    if wrong:
        return None, wrong
    proven, why = proof(ask, repo, commit)
    return (built[0]["id"], why) if proven else (None, f"it waits for the tests of main: {why}")


def regret(ask, repo, commit):
    """What to say if this commit was released and the tests of main are red, else None."""
    out = [tag["ref"].removeprefix("refs/tags/") for tag in ask("git/matching-refs/tags/app-") if tag["object"]["sha"] == commit]
    wrong = out and red(ask, on_main(ask, repo, "build.yml", commit))
    if not wrong:
        return None
    return (f"{out[0]} is out, and {wrong}. If a job only got no machine or failed by chance, start it again. Else merge a "
            f"repair: it goes out under a higher number, and no installed app takes a lower one. Do not delete the release.")


def main(todo="", commit="", seen=None):
    repo = os.environ["GH_REPO"]
    if todo == "ready":
        build, why = ready(github, repo, commit, seen)
        print(f"{commit[:7]}: {why}", file=sys.stderr)
        print(f"ready=true\nbuild={build}" if build else "ready=false")
    elif todo == "regret":
        said = regret(github, repo, commit)
        if said:
            print(f"::error::{said}")
            sys.exit(1)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*sys.argv[1:])
