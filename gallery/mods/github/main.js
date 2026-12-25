// What waits for the person on GitHub. It is asked through `gh`, which its owner has logged in:
// this mod never sees the key, and it only reads.
import { NEWS, line, onlyNew, question, readNews, readWaiting } from "./github.js";

const WORDS = {
  en: { reviews: "Reviews asked of you", failed: "Main branches that fail after your commit", issues: "Issues for you", news: "Unread notifications", checks: "The last checks failed", draft: "Draft", more: "All on GitHub", calm: "Nothing waits for you.", own: "Your own pull requests are in the mod “Pull requests”.", first: "Asking GitHub…", look: "Look now", looked: "Looked", now: "just now", min: "min ago", give: "Give it to an agent", which: "Which agent? You see the line before it goes.", nobody: "No agent is at work.", given: "Given to", notGiven: "It was not given to", noGh: "The GitHub program `gh` is missing. Install it from cli.github.com and run `gh auth login`.", noLogin: "`gh` is not logged in. Run `gh auth login` in a terminal.", noNet: "GitHub cannot be reached.", noAnswer: "GitHub did not answer:", part: "GitHub kept a part back. This is not everything.", noNews: "Notifications cannot be read with this login." },
  tr: { reviews: "Senden istenen incelemeler", failed: "Commit'inden sonra bozulan ana dallar", issues: "Sana atanan issue'lar", news: "Okunmamış bildirimler", checks: "Son kontroller başarısız", draft: "Taslak", more: "Hepsi GitHub'da", calm: "Seni bekleyen bir şey yok.", own: "Kendi pull request'lerin “Pull request'ler” modunda.", first: "GitHub'a soruluyor…", look: "Şimdi bak", looked: "Bakıldı:", now: "az önce", min: "dk önce", give: "Bir ajana ver", which: "Hangi ajan? Satırı gitmeden önce görürsün.", nobody: "Çalışan ajan yok.", given: "Verildi:", notGiven: "Verilmedi:", noGh: "GitHub'ın `gh` programı yok. cli.github.com adresinden kurup `gh auth login` çalıştır.", noLogin: "`gh` giriş yapmamış. Bir terminalde `gh auth login` çalıştır.", noNet: "GitHub'a ulaşılamıyor.", noAnswer: "GitHub yanıt vermedi:", part: "GitHub bir kısmını vermedi. Bu, hepsi değil.", noNews: "Bildirimler bu girişle okunamıyor." },
};
const SECTIONS = [
  ["reviews", "accent", "https://github.com/pulls/review-requested"],
  ["failed", "danger", null],
  ["issues", "accent", "https://github.com/issues/assigned"],
  ["news", "muted", "https://github.com/notifications"],
];
const OFTEN = 120000;

const words = () => WORDS[weavr.language] ?? WORDS.en;
let found = null;
let trouble = null;
let notes = [];
let looked = 0;
let looking = false;
let soon = null;
/** The address of the entry somebody gives away, and what came of the last one. */
let picking = null;
let outcome = null;

/** What went wrong, by the name of its words, and what `gh` said if there are none for it. */
function wrong(said) {
  if (/auth login|not logged|HTTP 401/i.test(said)) return ["noLogin"];
  if (/error connecting|no such host|dial tcp|timeout|network/i.test(said)) return ["noNet"];
  return ["noAnswer", said.split("\n").find(Boolean) ?? ""];
}

async function look() {
  if (looking) return;
  looking = true;
  outcome = null;
  if (soon !== null) clearTimeout(soon);
  const wantsNews = weavr.settings().news;
  try {
    const [waiting, news] = await Promise.all([
      weavr.exec("gh", ["api", "graphql", "-f", `query=${question()}`]),
      // Some logins may not read these: the rest is still shown.
      wantsNews ? weavr.exec("gh", ["api", NEWS]).catch(() => null) : null,
    ]);
    // With a part of the answer missing `gh` fails as well, and still says the rest.
    const answer = waiting.out.trim().startsWith("{") ? JSON.parse(waiting.out) : {};
    if (!answer.data) {
      trouble = wrong(waiting.err);
      return;
    }
    const next = readWaiting(answer, Date.now());
    const heard = news?.code === 0 ? readNews(JSON.parse(news.out)) : null;
    const all = Object.values(next);
    found = { ...next, news: heard && onlyNew(heard, all) };
    notes = [all.includes(null) || waiting.code !== 0 ? "part" : null, wantsNews && !heard ? "noNews" : null].filter(Boolean);
    trouble = null;
    looked = Date.now();
  } catch (error) {
    trouble = /was not found/.test(error.message) ? ["noGh"] : wrong(error.message);
  } finally {
    looking = false;
    soon = setTimeout(look, OFTEN);
  }
}

async function give(one, terminal) {
  picking = null;
  outcome = null;
  try {
    await weavr.send(terminal, line(one, weavr.language));
    outcome = ["given", terminal.name];
  } catch {
    outcome = ["notGiven", terminal.name];
  }
}

const small = (text, colour = "muted") => ui.text(text, { size: 11, colour });

/** Those that work in a workspace named like the repository come first. */
function agents({ repository }) {
  const name = repository.split("/")[1].toLowerCase();
  const near = (terminal) => (terminal.workspace?.toLowerCase() === name ? 0 : 1);
  return weavr.terminals().filter((t) => t.agent).sort((a, b) => near(a) - near(b));
}

function choice(one) {
  const all = agents(one);
  return [
    ui.line(),
    small(all.length ? words().which : words().nobody),
    all.map((terminal) =>
      ui.row(
        { gap: 7, pad: 4, radius: 4, press: () => give(one, terminal) },
        ui.sign(terminal.state),
        ui.column(
          { grow: true },
          ui.text(terminal.name, { size: 12, cut: true }),
          ui.text([terminal.agent, terminal.workspace].filter(Boolean).join(" · "), { size: 11, colour: "muted", cut: true }),
        ),
      ),
    ),
  ];
}

function card(one) {
  const isPicked = picking === one.address;
  const where = one.number ? `${one.repository} #${one.number}` : [one.repository, one.branch].filter(Boolean).join(" · ");
  return ui.column(
    { gap: 4, pad: 10, back: "raised", border: "line", radius: 6, press: () => weavr.open(one.address) },
    ui.row(
      { gap: 6, align: "start" },
      ui.text(one.title ?? words().checks, { weight: "bold", grow: true }),
      line(one, "en") && ui.icon("terminal", { label: `${words().give}: ${where}`, press: () => { picking = isPicked ? null : one.address; } }),
    ),
    ui.text([where, one.by].filter(Boolean).join(" · "), { size: 11, colour: "muted", cut: true }),
    one.draft && ui.row(ui.badge(words().draft)),
    isPicked && choice(one),
  );
}

function section([name, colour, address]) {
  const { all, list, more } = found?.[name] ?? {};
  if (!list?.length) return null;
  return ui.column(
    { gap: 6 },
    ui.row({ gap: 6 }, ui.text(words()[name], { size: 12, colour }), ui.badge(more ? `${all}+` : all, { colour })),
    list.map(card),
    (more || all > list.length) && address && ui.row(ui.button(words().more, () => weavr.open(address))),
  );
}

function footer() {
  if (outcome) return `${words()[outcome[0]]} ${outcome[1]}`;
  const minutes = Math.floor((Date.now() - looked) / 60000);
  return looked ? `${words().looked} ${minutes < 1 ? words().now : `${minutes} ${words().min}`}` : "";
}

weavr.view(() => {
  const shown = SECTIONS.map(section).filter(Boolean);
  return ui.column(
    { grow: true },
    ui.scroll(
      { gap: 14, pad: 12 },
      trouble && ui.text([words()[trouble[0]], trouble[1]].filter(Boolean).join(" "), { colour: "warning" }),
      found && notes.map((name) => small(words()[name], "warning")),
      !found && !trouble && ui.text(words().first, { colour: "muted" }),
      found && !shown.length && ui.column({ gap: 4 }, ui.text(words().calm, { colour: "muted" }), small(words().own)),
      shown,
    ),
    ui.line(),
    ui.row({ pad: 8, gap: 8 }, ui.text(footer(), { size: 11, colour: "muted", grow: true, cut: true }), ui.button(words().look, look, { off: looking })),
  );
});

weavr.on("command", (command) => command === "look" && look());
weavr.on("settings", look);
look();
setInterval(() => {}, 30000);
