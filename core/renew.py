"""Renews the copy of weavr's contract crates in this folder from a local clone.

    python core/renew.py <clone of weavr> [commit, otherwise origin/main]
    python core/renew.py --check <clone of weavr>     is the copy still that commit's?
"""
import pathlib, re, shutil, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent
CRATES = ["types", "client"]
README = """# The core's contract

A copy of two crates of [`weavr`](https://github.com/weavr-dev/weavr) at commit
`{commit}`: `weavr-types` and `weavr-client`, which describe the local channel between the core and its surfaces.

**Do not change them here.** What the app needs from them is asked for in the `weavr` repository. This folder becomes a Git dependency once that repository is public.

`python core/renew.py <clone of weavr>` renews the copy from the clone's `origin/main`; with `--check` it says whether somebody changed it. `Cargo.toml` is that of the `weavr` workspace, cut down to what the two crates inherit.
"""


def git(clone, *words):
    return subprocess.run(["git", "-C", clone, *words], check=True, stdout=subprocess.PIPE).stdout


def cut(workspace, crates):
    """The workspace file with only these crates and the dependencies they inherit."""
    used = set()
    for text in crates:
        used |= set(re.findall(r"^([\w-]+)(?:\.workspace = true|\s*=\s*\{[^}]*\bworkspace = true)", text, re.M))
    members = "[\n" + "".join(f'    "crates/{name}",\n' for name in CRATES) + "]"
    workspace = re.sub(r"^members = \[.*?^\]", "members = " + members, workspace, count=1, flags=re.S | re.M)
    start = workspace.index("[workspace.dependencies]\n") + len("[workspace.dependencies]\n")
    end = workspace.index("\n[", start)
    kept = [line for line in workspace[start:end].splitlines() if line.split(" ")[0] in used]
    return workspace[:start] + "\n".join(kept) + "\n" + workspace[end:]


def copy_of(clone, commit):
    """Every file of the copy, by its path in this folder."""
    paths = [f"crates/{name}" for name in CRATES]
    names = git(clone, "ls-tree", "-r", "-z", "--name-only", commit, *paths).decode().split("\0")
    files = {name: git(clone, "show", f"{commit}:{name}") for name in names if name}
    manifests = [files[f"crates/{name}/Cargo.toml"].decode() for name in CRATES]
    files["Cargo.toml"] = cut(git(clone, "show", f"{commit}:Cargo.toml").decode(), manifests).encode()
    files["README.md"] = README.format(commit=commit).encode()
    return {name: data.replace(b"\r\n", b"\n") for name, data in files.items()}


def main(words):
    check = "--check" in words
    words = [w for w in words if w != "--check"]
    if not words:
        sys.exit(__doc__)
    clone = words[0]
    if check:
        commit = re.search(r"`([0-9a-f]{40})`", (HERE / "README.md").read_text(encoding="utf-8"))[1]
    else:
        commit = git(clone, "rev-parse", (words[1] if len(words) > 1 else "origin/main") + "^{commit}").decode().strip()
    files = copy_of(clone, commit)
    if check:
        here = {p.relative_to(HERE).as_posix() for p in HERE.rglob("*") if p.is_file()} - {"renew.py"}
        wrong = sorted(here ^ files.keys())
        wrong += [n for n, data in files.items() if n in here and (HERE / n).read_bytes().replace(b"\r\n", b"\n") != data]
        sys.exit(f"not as in {commit}: {', '.join(wrong)}" if wrong else print(f"the same as in {commit}"))
    shutil.rmtree(HERE / "crates", ignore_errors=True)
    for name, data in files.items():
        file = HERE / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(data)
    print(f"now at {commit}")


main(sys.argv[1:])
