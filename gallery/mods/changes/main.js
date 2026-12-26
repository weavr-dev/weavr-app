// What only this computer has: files nobody committed, commits nobody pushed.
import { MOST, UNKNOWN, question, readCommits, readFiles, readSettings } from "./git.js";

const WORDS = {
  en: { calm: "Nothing is left lying around.", none: "No workspace yet.", first: "Asking git…", look: "Look now", looked: "Looked", now: "just now", min: "min ago", files: "not committed", commits: "not pushed", details: "What it is", go: "Go there", clean: "in order", without: "without git", detached: "no branch", gone: "Its branch was deleted on the server.", alone: "There is no server: this is the only copy.", filters: "This repository names programs of its own for git to run. They are not started, so its files were not compared.", noGit: "The program `git` is missing. Install it from git-scm.com.", slow: "git took too long here.", away: "This folder cannot be opened.", old: "This git is too old to look here without fetching. Version 2.45 can.", failed: "git could not look here:", more: "more", new: "new", deleted: "deleted", conflict: "conflict", changed: "changed" },
  tr: { calm: "Ortada kalan bir şey yok.", none: "Henüz çalışma alanı yok.", first: "git'e soruluyor…", look: "Şimdi bak", looked: "Bakıldı:", now: "az önce", min: "dk önce", files: "commit edilmedi", commits: "gönderilmedi", details: "Neler olduğu", go: "Oraya git", clean: "düzenli", without: "git'siz", detached: "dal yok", gone: "Dalı sunucuda silinmiş.", alone: "Sunucusu yok: tek kopya bu.", filters: "Bu depo, git'in çalıştıracağı kendi programlarını belirtiyor. Onlar başlatılmadı, bu yüzden dosyaları karşılaştırılmadı.", noGit: "`git` programı yok. git-scm.com adresinden kur.", slow: "git burada çok uzun sürdü.", away: "Bu klasör açılamıyor.", old: "Bu git, sunucudan bir şey indirmeden buraya bakamayacak kadar eski. 2.45 sürümü bakabilir.", failed: "git buraya bakamadı:", more: "tane daha", new: "yeni", deleted: "silindi", conflict: "çakışma", changed: "değişti" },
};
const OFTEN = 300000;
const AT_ONCE = 3;
const FILES = 25;
const COMMITS = 10;

const words = () => WORDS[weavr.language] ?? WORDS.en;
/** By folder: what git said the last time; `null` until it has. */
const known = new Map();
const waits = new Set();
let running = 0;
let looked = 0;
let open = null;
let isOld = false;

function places() {
  const all = new Map(weavr.workspaces().map((one) => [one.folder, one]));
  // A folder where only a terminal is.
  for (const { folder, workspace } of weavr.terminals()) if (folder && !all.has(folder)) all.set(folder, { folder, name: workspace ?? folder });
  return [...all.values()];
}

async function ask(folder) {
  const git = (what) => weavr.exec("git", question(what, isOld), { folder });
  const first = (text) => text.split("\n").find(Boolean) ?? "";
  try {
    let settings = await git("settings");
    if (settings.code === UNKNOWN) {
      isOld = true;
      settings = await git("settings");
    }
    // 1: there is none of them.
    if (settings.code > 1) return { failed: first(settings.err) };
    const { remote, partial, filters } = readSettings(settings.out);
    if (isOld && partial) return { old: true };
    const status = filters ? null : await git("files");
    if (status && status.code !== 0) return /not a git repository|git deposu değil/i.test(status.err) ? { without: true } : { failed: first(status.err) };
    const found = status ? readFiles(status.out) : { files: [], commit: true };
    const log = remote && found.commit ? await git("commits") : null;
    if (log && log.code !== 0 && !filters) return { failed: first(log.err) };
    return { ...found, remote, filters, commits: log?.code === 0 ? readCommits(log.out) : [] };
  } catch (error) {
    if (/was not found/.test(error.message)) return { noGit: true };
    return /too long/.test(error.message) ? { slow: true } : { failed: error.message };
  }
}

async function work() {
  running += 1;
  for (const folder of waits) {
    waits.delete(folder);
    known.set(folder, await ask(folder));
    looked = Date.now();
  }
  running -= 1;
}

function look(folders) {
  for (const folder of folders) {
    waits.add(folder);
    if (!known.has(folder)) known.set(folder, null);
  }
  while (running < AT_ONCE && waits.size) work();
}
const lookAtAll = () => look(places().map((place) => place.folder));

// Something changed most likely when an agent has just stopped.
const works = (terminal) => terminal.state === "working" || terminal.state === "background";
let before = new Map();
function follow() {
  const all = weavr.terminals();
  const stopped = all.filter((t) => t.folder && !works(t) && before.get(t.id));
  before = new Map(all.map((t) => [t.id, works(t)]));
  look([...stopped.map((t) => t.folder), ...places().map((place) => place.folder).filter((folder) => !known.has(folder))]);
}

const lies = (found) => found.files?.length > 0 || found.commits?.length > 0;
const note = (text, colour = "muted") => ui.text(text, { size: 11, colour });

function details({ files, commits }) {
  const more = (all, shown) => all.length > shown && note(`${all.length - shown} ${words().more}`);
  return [
    files.slice(0, FILES).map(({ path, what }) => {
      const at = path.replace(/\/$/, "").lastIndexOf("/") + 1;
      return ui.column(
        ui.row({ gap: 6 }, ui.text(path.slice(at), { size: 12, cut: true, grow: true }), note(words()[what], what === "conflict" ? "danger" : "muted")),
        at > 0 && ui.text(path.slice(0, at), { size: 11, colour: "muted", cut: true }),
      );
    }),
    more(files, FILES),
    files.length > 0 && commits.length > 0 && ui.line(),
    commits.slice(0, COMMITS).map((commit) => ui.text(commit, { size: 12, cut: true })),
    more(commits, COMMITS),
  ];
}

function card({ name, folder }, found, here) {
  const isOpen = open === folder;
  const { files = [], commits = [], branch, commit, gone, remote, filters, slow, failed, noGit, old } = found;
  const badge = (all, what, colour) => all.length > 0 && ui.badge(`${all.length}${what === "commits" && all.length === MOST ? "+" : ""} ${words()[what]}`, { colour });
  return ui.column(
    { gap: 5, pad: 10, back: "raised", border: "line", radius: 6 },
    ui.row(
      { gap: 6 },
      ui.text(name, { weight: "bold", cut: true, grow: true }),
      lies(found) && ui.icon(isOpen ? "up" : "down", { label: `${words().details}: ${name}`, press: () => { open = isOpen ? null : folder; } }),
    ),
    found.files && !filters && ui.text(branch ?? `${words().detached} (${commit})`, { size: 11, colour: "muted", cut: true }),
    ui.row({ gap: 5, wrap: true }, badge(files, "files", "warning"), badge(commits, "commits", "accent")),
    commits.length > 0 && gone && note(words().gone),
    files.length > 0 && !remote && note(words().alone),
    filters && note(words().filters),
    slow && note(words().slow, "warning"),
    old && note(words().old, "warning"),
    noGit && note(words().away, "warning"),
    failed && note(`${words().failed} ${failed}`, "warning"),
    here.map((terminal) =>
      ui.row(
        { gap: 7, pad: 4, radius: 4, tip: words().go, press: () => weavr.go(terminal) },
        ui.sign(terminal.state),
        ui.text(terminal.name, { size: 12, cut: true, grow: true }),
      ),
    ),
    isOpen && lies(found) && [ui.line(), details(found)],
  );
}

function footer(all) {
  const count = (of, what) => of.length > 0 && `${of.length} ${what}`;
  const minutes = Math.floor((Date.now() - looked) / 60000);
  const when = looked && `${words().looked} ${minutes < 1 ? words().now : `${minutes} ${words().min}`}`;
  const inOrder = all.filter((found) => found.files);
  return [count(inOrder, words().clean), count(all.filter((found) => found.without), words().without), when].filter(Boolean).join(" · ");
}

weavr.view(() => {
  const all = places().map((place) => [place, known.get(place.folder)]);
  const answered = all.filter(([, found]) => found);
  const noGit = answered.length > 0 && answered.every(([, found]) => found.noGit);
  // Where git answered elsewhere, it is the folder that is missing.
  const shows = (found) => lies(found) || found.filters || found.slow || found.failed || found.old || (found.noGit && !noGit);
  const shown = answered.filter(([, found]) => shows(found));
  const terminals = weavr.terminals();
  const calm = !all.length ? words().none : answered.length < all.length ? words().first : words().calm;
  return ui.column(
    { grow: true },
    ui.scroll(
      { gap: 8, pad: 12 },
      noGit && ui.text(words().noGit, { colour: "warning" }),
      !noGit && !shown.length && ui.text(calm, { colour: "muted" }),
      shown.map(([place, found]) => card(place, found, terminals.filter((t) => t.folder === place.folder))),
    ),
    ui.line(),
    ui.row(
      { pad: 8, gap: 8 },
      ui.text(footer(answered.map(([, found]) => found).filter((found) => !shows(found))), { size: 11, colour: "muted", grow: true }),
      ui.button(words().look, lookAtAll, { off: running > 0 }),
    ),
  );
});

weavr.on("command", (command) => command === "look" && lookAtAll());
weavr.on("terminals", follow);
follow();
setInterval(lookAtAll, OFTEN);
setInterval(() => {}, 30000);
