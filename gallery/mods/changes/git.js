// What git is asked, and how its answers are read. No calls to Weavr here.
//
// git starts programs that a repository names in its own settings, and a repository may come from
// anybody. So every question only reads: nothing is written or fetched, so that no hook runs and
// nobody is called, and the watcher of files and the check of signatures are off. Nobody looks into
// submodules, which have settings of their own.
// One is left that cannot be switched off without knowing its name: a filter, which git runs to
// compare files. `settings` asks for these first, and a repository with its own is not compared.
const CAREFUL = ["--no-optional-locks", "--no-pager", "-c", "core.fsmonitor=false"];
// A git before 2.45 does not know this one. It ends with this code then.
const NO_FETCH = "--no-lazy-fetch";
export const UNKNOWN = 129;
/** So many commits are asked for; there may be more. */
export const MOST = 50;

const ASK = {
  settings: ["config", "--show-scope", "--name-only", "-z", "--get-regexp", "^(filter\\.|lfs\\.extension\\.|extensions\\.partialclone$|remote\\..*\\.(url|promisor|partialclonefilter)$)"],
  files: ["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=normal", "--ignore-submodules=dirty"],
  commits: ["log", "--no-show-signature", "--format=%h %s", "-n", String(MOST), "HEAD", "--not", "--remotes", "--"],
};
export const question = (what, isOld) => [...(isOld ? [] : [NO_FETCH]), ...CAREFUL, ...ASK[what]];

/** Whether there is a server, whether pieces are left there until somebody needs them, and whether
 * the repository names filters of its own. */
export function readSettings(out) {
  const found = { remote: false, partial: false, filters: false };
  const parts = out.split("\0");
  for (let at = 0; at + 1 < parts.length; at += 2) {
    const [scope, name] = [parts[at], parts[at + 1]];
    if (/^(remote|extensions)\..*(promisor|partialclone|partialclonefilter)$/.test(name)) found.partial = true;
    else if (name.startsWith("remote.")) found.remote = true;
    // What the person or their computer chose runs in every repository anyway.
    else if (scope !== "global" && scope !== "system") found.filters = true;
  }
  return found;
}

// How many words stand before the path in a line that begins like this.
const BEFORE = { 1: 8, 2: 9, u: 10, "?": 1 };

export function readFiles(out) {
  const found = { branch: null, commit: null, gone: false, files: [] };
  const lines = out.split("\0");
  for (let at = 0; at < lines.length; at += 1) {
    const line = lines[at];
    const words = line.split(" ");
    if (words[0] === "#") {
      const value = words.slice(2).join(" ");
      if (words[1] === "branch.oid" && value !== "(initial)") found.commit = value.slice(0, 7);
      if (words[1] === "branch.head" && value !== "(detached)") found.branch = value;
      // It followed a branch of the server, and that one is not there any more.
      if (words[1] === "branch.upstream") found.gone = true;
      if (words[1] === "branch.ab") found.gone = false;
      continue;
    }
    const before = BEFORE[words[0]];
    if (!before) continue;
    const what = words[0] === "u" ? "conflict" : words[0] === "?" || words[1].includes("A") ? "new" : words[1].includes("D") ? "deleted" : "changed";
    found.files.push({ path: words.slice(before).join(" "), what });
    // The name it had before.
    if (words[0] === "2") at += 1;
  }
  return found;
}

export const readCommits = (out) => out.split("\n").filter(Boolean);
