// Sentences that agents are given again and again. Whoever keeps them sees each one again before
// it goes.
const WORDS = {
  en: { to: "To", front: "The agent in front", change: "Choose the agent", nobody: "No agent is at work.", add: "A new sentence", hint: "A sentence, then Enter", away: "Take it out to change it", none: "No sentence yet. Write one below.", sent: "Given to", notSent: "It was not given to", first: ["Run all tests and tell me which ones fail.", "Tell me in three sentences what you did and what is still open.", "Look at your last change again as a strict reviewer and tell me what you find."] },
  tr: { to: "Kime:", front: "Öndeki ajan", change: "Ajanı seç", nobody: "Çalışan ajan yok.", add: "Yeni cümle", hint: "Bir cümle, sonra Enter", away: "Değiştirmek için çıkar", none: "Henüz cümle yok. Aşağıya bir tane yaz.", sent: "Verildi:", notSent: "Verilmedi:", first: ["Bütün testleri çalıştır ve hangileri kalıyor söyle.", "Ne yaptığını ve neyin açık kaldığını üç cümleyle anlat.", "Son değişikliğine sıkı bir denetçi gibi yeniden bak ve ne bulduğunu söyle."] },
};
const words = () => WORDS[weavr.language] ?? WORDS.en;

const list = () => weavr.store.get("sentences") ?? words().first;
const keep = (sentences) => weavr.store.set("sentences", sentences);
// A field gets a new content by getting another name.
let field = 0;
let begun = "";
/** The id of the chosen terminal; `null`: whoever is in front. */
let chosen = null;
let choosing = false;
let outcome = null;

const agents = () => weavr.terminals().filter((t) => t.agent);
// Nobody else gets what was meant for a chosen one that is gone.
const target = (all) => all.find((t) => (chosen ? t.id === chosen : t.current));

function write(text, rest = list()) {
  field += 1;
  begun = text;
  return keep(rest);
}

function add(text) {
  const sentence = text.trim();
  if (sentence) write("", [...list().filter((one) => one !== sentence), sentence]);
}

async function give(sentence, terminal) {
  outcome = null;
  try {
    await weavr.send(terminal, sentence);
    outcome = `${words().sent} ${terminal.name}`;
  } catch {
    outcome = `${words().notSent} ${terminal.name}`;
  }
}

function choice(all) {
  const one = (id, name, about, state) =>
    ui.row(
      { gap: 7, pad: 5, radius: 4, back: id === chosen ? "select" : "base", press: () => { chosen = id; choosing = false; } },
      state && ui.sign(state),
      ui.column({ grow: true }, ui.text(name, { size: 12, cut: true }), about && ui.text(about, { size: 11, colour: "muted", cut: true })),
    );
  const about = (t) => [t.agent, t.workspace].filter(Boolean).join(" · ");
  return ui.column({ gap: 2 }, one(null, words().front), all.map((t) => one(t.id, t.name, about(t), t.state)));
}

weavr.view(() => {
  const all = agents();
  const to = target(all);
  const name = to ? `${words().to} ${to.name}` : all.length ? words().change : words().nobody;
  const sentences = list();
  return ui.column(
    { grow: true, pad: 10, gap: 8 },
    ui.row(
      { gap: 6, pad: 6, back: "raised", border: "line", radius: 6, tip: words().change, press: () => { choosing = !choosing; } },
      ui.text(name, { size: 12, cut: true, grow: true, colour: to ? "text" : "warning" }),
      ui.icon(choosing ? "up" : "down"),
    ),
    ui.scroll(
      { gap: 6 },
      choosing && choice(all),
      !sentences.length && ui.text(words().none, { colour: "muted" }),
      sentences.map((sentence) =>
        ui.row(
          { gap: 4 },
          ui.column(
            { grow: true, pad: 8, back: "raised", border: "line", radius: 6, press: () => { to ? give(sentence, to) : (choosing = true); } },
            ui.text(sentence, { size: 12 }),
          ),
          ui.icon("close", { label: `${words().away}: ${sentence}`, press: () => write(sentence, list().filter((one) => one !== sentence)) }),
        ),
      ),
    ),
    outcome && ui.text(outcome, { size: 11, colour: "muted", cut: true }),
    ui.field(`new ${field}`, { label: words().add, hint: words().hint, value: begun, enter: add }),
  );
});
