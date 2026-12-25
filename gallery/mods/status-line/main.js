// One line for a glance.
const WORDS = {
  en: { waiting: "waiting", working: "working", done: "finished", go: "Go to the next one", calm: "Nobody waits for you." },
  tr: { waiting: "bekliyor", working: "çalışıyor", done: "bitirdi", go: "Sıradakine git", calm: "Seni bekleyen yok." },
};
const words = () => WORDS[weavr.language] ?? WORDS.en;
const two = (n) => String(n).padStart(2, "0");

weavr.view(() => {
  const all = weavr.terminals().filter((t) => t.agent);
  const count = (...states) => all.filter((t) => states.includes(t.state)).length;
  const one = (state, n) => ui.row({ gap: 5 }, ui.sign(state), ui.text(`${n} ${words()[state]}`, { colour: n ? "text" : "muted" }));
  const needs = count("waiting") + count("done");
  const now = new Date();
  return ui.row(
    { grow: true, gap: 18, pad: 6 },
    one("waiting", count("waiting")),
    one("working", count("working", "background")),
    one("done", count("done")),
    needs ? ui.button(words().go, () => weavr.run("next-waiting")) : ui.text(words().calm, { colour: "muted", cut: true }),
    ui.space(),
    // In a row of its own it keeps its width; beside the others it would be broken in two.
    ui.row({}, ui.text(`${two(now.getHours())}:${two(now.getMinutes())}`, { mono: true, colour: "muted" })),
  );
});

setInterval(() => {}, 5000);
