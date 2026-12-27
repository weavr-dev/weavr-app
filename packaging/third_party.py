"""Writes the licences of everything that is built into Weavr's programs.

    python packaging/third_party.py [--for <system>] <out file> <Cargo.toml>[#program,program] ...

A program holds other packages on another system; without `--for` (as rustc writes them) it is Windows.
Packages that only run while building or testing are left out, and with names after the # also
what only the other programs of a workspace use. The texts come from the packages themselves;
for a package that holds none, the standard text of its licence stands in.
"""
import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
APACHE = pathlib.Path(__file__).parent.parent / "LICENSE"
MIT = """MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def metadata(manifest, target):
    command = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", target, "--manifest-path", manifest]
    return json.loads(subprocess.run(command, check=True, capture_output=True).stdout)


def built_in(meta, programs):
    """Everything reached from the programs without a build or test dependency."""
    names = {p["id"]: p["name"] for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [m for m in meta["workspace_members"] if not programs or names[m] in programs]
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [p for p in meta["packages"] if p["id"] in seen and p["source"]]


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = ("license", "licence", "copying", "notice", "unlicense")
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(names)]
    found = [f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for f in files]
    return found or [standard(package)]


def standard(package):
    licence = package["license"] or ""
    if "Apache-2.0" in licence:
        return APACHE.read_text(encoding="utf-8").strip()
    if "MIT" in licence:
        return MIT.format(holders=", ".join(package["authors"]) or f"the {package['name']} developers")
    sys.exit(f"{package['name']} holds no text for its licence ({licence})")


def main(target, out, *manifests):
    packages = {}
    for manifest in manifests:
        path, _, programs = manifest.partition("#")
        found = built_in(metadata(path, target), [n for n in programs.split(",") if n])
        packages.update({(p["name"], p["version"]): p for p in found})
    if not packages:
        sys.exit("no packages found")
    same = {}
    lines = ["Weavr is built with the following packages. Their licences are below.", ""]
    for (name, version), package in sorted(packages.items()):
        licence = package["license"] or "see the text"
        lines.append(f"{name} {version} - {licence} - {package['repository'] or 'https://crates.io/crates/' + name}")
        for text in texts(package):
            same.setdefault(text, []).append(f"{name} {version}")
    for text, users in same.items():
        lines += ["", "=" * 80, ", ".join(users), "-" * 80, text]
    pathlib.Path(out).write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(packages)} packages, {len(same)} different texts")


if __name__ == "__main__":
    words = sys.argv[1:]
    system = TARGET
    if words[:1] == ["--for"]:
        system, words = words[1], words[2:]
    if len(words) < 2:
        sys.exit(__doc__)
    main(system, *words)
