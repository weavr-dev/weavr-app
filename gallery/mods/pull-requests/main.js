// One request asks for everything, whatever the number of repositories. It goes through `gh`,
// which its owner has logged in: this mod never sees the key.
import { news, question, read, sentence } from "./events.js";

const WORDS = {
  en: { empty: "No open pull request of yours.", first: "Looking at GitHub…", look: "Look now", looked: "Looked", now: "just now", min: "min ago", passed: "Checks passed", failed: "Checks failed", running: "Checks run", draft: "Draft", approved: "Approved", changes: "Changes wanted", noGh: "The GitHub program `gh` is missing. Install it from cli.github.com and run `gh auth login`.", noLogin: "`gh` is not logged in. Run `gh auth login` in a terminal.", failedLook: "GitHub did not answer:" },
  tr: { empty: "Açık pull request'in yok.", first: "GitHub'a bakılıyor…", look: "Şimdi bak", looked: "Bakıldı:", now: "az önce", min: "dk önce", passed: "Kontroller geçti", failed: "Kontroller kaldı", running: "Kontroller sürüyor", draft: "Taslak", approved: "Onaylandı", changes: "Değişiklik istendi", noGh: "GitHub'ın `gh` programı yok. cli.github.com adresinden kurup `gh auth login` çalıştır.", noLogin: "`gh` giriş yapmamış. Bir terminalde `gh auth login` çalıştır.", failedLook: "GitHub yanıt vermedi:" },
};
const OFTEN = 30000;
const SELDOM = 300000;

const words = () => WORDS[weavr.language] ?? WORDS.en;
let open = null;
let trouble = null;
let looked = 0;
let looking = false;
let soon = null;

async function look() {
  if (looking) return;
  looking = true;
  if (soon !== null) clearTimeout(soon);
  try {
    const before = weavr.store.get("seen");
    const since = weavr.store.get("since", new Date(Date.now() - 3600000).toISOString());
    const asked = new Date().toISOString();
    const done = await weavr.exec("gh", ["api", "graphql", "-f", `query=${question(since, weavr.settings().also)}`]);
    if (done.code !== 0) {
      trouble = /auth login|not logged/i.test(done.err) ? words().noLogin : `${words().failedLook} ${done.err.split("\n")[0]}`;
    } else {
      const answer = read(JSON.parse(done.out));
      trouble = null;
      open = answer.open;
      looked = Date.now();
      const { seen, events } = news(before, answer);
      // A minute is asked for twice: GitHub's search learns of a change a little later.
      weavr.store.set("since", new Date(Date.parse(asked) - 60000).toISOString());
      weavr.store.set("seen", seen);
      // The first look only learns how things are.
      if (before) events.forEach(tell);
    }
  } catch (error) {
    trouble = /not found|missing/i.test(error.message) ? words().noGh : `${words().failedLook} ${error.message}`;
  } finally {
    looking = false;
    soon = setTimeout(look, open?.length ? OFTEN : SELDOM);
  }
}

function tell(event) {
  const { tell: me, agent } = weavr.settings();
  if (me) weavr.notify(sentence(event, weavr.language)).catch(() => {});
  // An agent hears only of a repository in which its owner may write.
  if (!agent || !event.write) return;
  const name = event.repository.split("/")[1].toLowerCase();
  const there = weavr.terminals().find((t) => t.agent && t.workspace?.toLowerCase() === name);
  // Only what happened, as in the mod's own repository: no word in the line is chosen by somebody else.
  if (there) weavr.send(there, sentence({ ...event, by: null }, "en")).catch(() => {});
}

const CHECKS = { SUCCESS: ["passed", "working"], FAILURE: ["failed", "danger"], ERROR: ["failed", "danger"], PENDING: ["running", "warning"], EXPECTED: ["running", "warning"] };
const REVIEWS = { APPROVED: ["approved", "working"], CHANGES_REQUESTED: ["changes", "warning"] };

function card(pr) {
  const badge = (known) => known && ui.badge(words()[known[0]], { colour: known[1] });
  return ui.column(
    { gap: 4, pad: 10, back: "raised", border: "line", radius: 6, press: () => weavr.open(pr.address) },
    ui.text(pr.title, { weight: "bold", cut: true }),
    ui.text(`${pr.repository} #${pr.number}`, { size: 11, colour: "muted", cut: true }),
    ui.row({ gap: 5, wrap: true }, pr.draft && ui.badge(words().draft), badge(CHECKS[pr.checks]), badge(REVIEWS[pr.review])),
  );
}

function when() {
  const minutes = Math.floor((Date.now() - looked) / 60000);
  return looked ? `${words().looked} ${minutes < 1 ? words().now : `${minutes} ${words().min}`}` : "";
}

weavr.view(() =>
  ui.column(
    { grow: true },
    ui.scroll(
      { gap: 8, pad: 12 },
      trouble && ui.text(trouble, { colour: "warning" }),
      open === null && !trouble && ui.text(words().first, { colour: "muted" }),
      open?.length === 0 && ui.text(words().empty, { colour: "muted" }),
      (open ?? []).map(card),
    ),
    ui.line(),
    ui.row({ pad: 8, gap: 8 }, ui.text(when(), { size: 11, colour: "muted", grow: true, cut: true }), ui.button(words().look, look, { off: looking })),
  ),
);

weavr.on("command", (command) => command === "look" && look());
weavr.on("settings", look);
look();
setInterval(() => {}, 30000);
