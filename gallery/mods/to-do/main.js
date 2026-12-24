// A list for each workspace, kept between two starts.
const WORDS = {
  en: { add: "What is to be done?", hint: "Something to do, then Enter", give: "Give it to the agent in front", away: "Take it off the list", done: "Done", none: "Nothing on the list of this workspace.", no: "Open a workspace first.", clear: "Take the finished ones off" },
  tr: { add: "Ne yapılacak?", hint: "Yapılacak bir iş, sonra Enter", give: "Öndeki ajana ver", away: "Listeden çıkar", done: "Bitti", none: "Bu çalışma alanının listesi boş.", no: "Önce bir çalışma alanı açın.", clear: "Bitenleri çıkar" },
};
const words = () => WORDS[weavr.language] ?? WORDS.en;

const place = () => weavr.workspace()?.name;
const list = () => weavr.store.get(`list ${place()}`, []);
const keep = (items) => weavr.store.set(`list ${place()}`, items);
// A field is emptied by giving it another name.
let field = 0;

function add(text) {
  const what = text.trim();
  if (!what) return;
  field += 1;
  keep([...list(), { what, done: false }]);
}

function item({ what, done }, at) {
  const change = (how) => () => keep(list().flatMap((one, i) => (i === at ? how(one) : [one])));
  const agent = weavr.terminals().find((t) => t.current && t.agent);
  return ui.row(
    { gap: 4, pad: 4 },
    ui.icon(done ? "back" : "right", { label: words().done, press: change((one) => [{ ...one, done: !one.done }]) }),
    ui.text(what, { grow: true, colour: done ? "muted" : "text" }),
    !done && agent && ui.icon("terminal", { label: words().give, press: () => weavr.send(agent, what).catch(() => {}) }),
    ui.icon("close", { label: words().away, press: change(() => []) }),
  );
}

weavr.view(() => {
  if (!place()) return ui.column({ pad: 14 }, ui.text(words().no, { colour: "muted" }));
  const items = list();
  return ui.column(
    { grow: true, pad: 10, gap: 8 },
    ui.field(`new ${field}`, { label: words().add, hint: words().hint, enter: add }),
    ui.scroll({ gap: 2 }, items.length ? items.map(item) : ui.text(words().none, { colour: "muted" })),
    items.some((one) => one.done) && ui.button(words().clear, () => keep(list().filter((one) => !one.done))),
  );
});
