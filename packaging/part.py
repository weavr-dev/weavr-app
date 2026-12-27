#!/usr/bin/env python3
"""Shares the tests out among machines: prints what `cargo test --workspace` is given for one part.

    cargo test --workspace --locked $(python3 packaging/part.py 1 of 2 windows)

Every part together is every test; a new file below tests/ is in one of them by itself. Most of the
time goes to linking, since each file is a program of its own. So the parts are whole files, and
each machine links only its own. The tests in the documentation are a command of their own in
build.yml, because cargo does not run them beside others.
"""

import json
import subprocess
import sys

# What takes long to run, in seconds on the slowest system. It only has to be about right.
SECONDS = {"fit": 167, "keyboard": 46, "moving": 41, "mods": 29, "talk_side": 27, "sides": 18, "places": 13,
           "sign": 10, "count": 10, "gallery": 9, "engine": 9, "shell": 8, "helpers": 8}
# Where a system is far from that: some files hold no test for a Mac.
ON = {"macos": {"fit": 0, "mods": 0, "keyboard": 93, "moving": 58}}
# What linking one takes: with the window, and without.
WINDOW, PLAIN = 5, 1


def names(metadata, n, of, system=None):
    """The files below tests/ of part `n`: the longest first, each to the part that has least so far."""
    if not 1 <= n <= of:
        sys.exit(f"there is no part {n} of {of}")
    seconds = {**SECONDS, **ON.get(system, {})}
    cost = {}
    for package in metadata["packages"]:
        for target in package["targets"]:
            kind = target["kind"][0]
            if kind in ("example", "bench"):
                sys.exit(f"{target['name']} is of the kind {kind}, which no part runs: add it to packaging/part.py")
            if kind == "test":
                link = WINDOW if package["name"] == "weavr-app" else PLAIN
                cost[target["name"]] = cost.get(target["name"], seconds.get(target["name"], 1)) + link
    parts = [[] for _ in range(of)]
    full = [0] * of
    for name in sorted(cost, key=lambda name: (-cost[name], name)):
        least = full.index(min(full))
        parts[least].append(name)
        full[least] += cost[name]
    return parts[n - 1]


def arguments(metadata, n, of, system=None):
    given = ["--lib", "--bins"] if n == 1 else []
    for name in names(metadata, n, of, system):
        given += ["--test", name]
    return given


if __name__ == "__main__":
    if len(sys.argv) != 5 or sys.argv[2] != "of":
        sys.exit(__doc__)
    said = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], check=True, stdout=subprocess.PIPE)
    print(*arguments(json.loads(said.stdout), int(sys.argv[1]), int(sys.argv[3]), sys.argv[4]))
