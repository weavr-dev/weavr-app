// Every agent as a card, in the order in which they need somebody.
const WORDS = {
  en: { waiting: "Waiting for you", done: "Finished", working: "Working", quiet: "Quiet", none: "No agent is at work.", now: "now", min: "min", h: "h" },
  tr: { waiting: "Seni bekliyor", done: "Bitirdi", working: "Çalışıyor", quiet: "Hareketsiz", none: "Çalışan ajan yok.", now: "şimdi", min: "dk", h: "sa" },
};
const GROUPS = [
  ["waiting", ["waiting"], "warning"],
  ["done", ["done"], "accent"],
  ["working", ["working", "background"], "working"],
  ["quiet", ["quiet"], "muted"],
];

const words = () => WORDS[weavr.language] ?? WORDS.en;

function ago(since) {
  if (!since) return "";
  const minutes = Math.floor((Date.now() - since) / 60000);
  if (minutes < 1) return words().now;
  return minutes < 60 ? `${minutes} ${words().min}` : `${Math.floor(minutes / 60)} ${words().h}`;
}

function card(terminal, colour) {
  return ui.row(
    { gap: 9, pad: 9, back: terminal.current ? "select" : "raised", border: "line", radius: 6, press: () => weavr.go(terminal) },
    ui.sign(terminal.state),
    ui.column(
      { gap: 1, grow: true },
      ui.row(
        { gap: 6 },
        ui.text(terminal.name, { cut: true, grow: true, weight: "bold" }),
        ui.text(ago(terminal.since), { size: 11, colour }),
      ),
      ui.text([terminal.agent, terminal.workspace].filter(Boolean).join(" · "), { size: 11, colour: "muted", cut: true }),
      terminal.about && ui.text(terminal.about, { size: 12, colour: "muted", cut: true }),
    ),
  );
}

weavr.view(() => {
  const all = weavr.terminals();
  const shown = GROUPS.map(([name, states, colour]) => {
    if (name === "quiet" && !weavr.settings().quiet) return null;
    const list = all.filter((t) => states.includes(t.state) && (t.agent || name === "quiet"));
    list.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
    if (!list.length) return null;
    return ui.column(
      { gap: 6 },
      ui.row({ gap: 6 }, ui.text(words()[name], { size: 12, colour }), ui.badge(list.length, { colour })),
      list.map((terminal) => card(terminal, colour)),
    );
  }).filter(Boolean);
  if (!shown.length) return ui.column({ pad: 14 }, ui.text(words().none, { colour: "muted" }));
  return ui.scroll({ gap: 14, pad: 12 }, shown);
});

weavr.on("command", (command) => {
  if (command !== "next") return;
  const waiting = weavr.terminals().filter((t) => t.state === "waiting");
  waiting.sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
  if (waiting.length) weavr.go(waiting[0]);
});

// The minutes on the cards grow although nothing happens.
setInterval(() => {}, 20000);
