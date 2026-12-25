// What the agents did today, counted from the states this mod sees. It sees them only while the
// app is open, and says so.
import { add, begin, clock, dayOf, states, sum } from "./count.js";

const WORDS = {
  en: { today: "Today", calm: "No agent has worked yet.", worked: "Worked", waited: "Waited for you", times: "times", once: "once", finished: (often) => `finished ${often}`, all: "All agents", earlier: "The day before", later: "The day after", since: "Counted only while Weavr is open, since", h: "h", min: "min", less: "less than a minute" },
  tr: { today: "Bugün", calm: "Henüz çalışan ajan olmadı.", worked: "Çalıştı", waited: "Seni bekledi", times: "kez", once: "1 kez", finished: (often) => `${often} bitirdi`, all: "Bütün ajanlar", earlier: "Önceki gün", later: "Sonraki gün", since: "Yalnızca Weavr açıkken sayılır, başlangıç", h: "sa", min: "dk", less: "bir dakikadan az" },
};
const OFTEN = 30000;
const DAYS = 7;

const words = () => WORDS[weavr.language] ?? WORDS.en;
const days = () => weavr.store.keys().filter((key) => /^\d{4}-\d\d-\d\d$/.test(key)).sort();
const today = () => dayOf(new Date());

let now = today();
let day = weavr.store.get(now) ?? begin(Date.now());
let before = states(weavr.terminals());
let looked = Date.now();
/** The day somebody looks at; `null`: today, also after midnight. */
let shown = null;
let kept = "";

function count() {
  const time = Date.now();
  if (now !== today()) {
    keep();
    [now, day] = [today(), begin(time)];
  }
  add(day, before, weavr.terminals(), time - looked);
  [before, looked] = [states(weavr.terminals()), time];
}

function keep() {
  const text = JSON.stringify(day.agents);
  if (text === kept) return;
  kept = text;
  weavr.store.set(now, day);
  days().slice(0, -DAYS).forEach((old) => weavr.store.remove(old));
}

function length(time) {
  const minutes = Math.floor(time / 60000);
  if (minutes < 1) return time ? words().less : `0 ${words().min}`;
  const hours = Math.floor(minutes / 60);
  return [hours && `${hours} ${words().h}`, (minutes % 60 || !hours) && `${minutes % 60} ${words().min}`].filter(Boolean).join(" ");
}

const often = (n) => n > 0 && (n === 1 ? words().once : `${n} ${words().times}`);
const small = (text) => ui.text(text, { size: 12, colour: "muted" });

function lines({ worked, waited, times, finished }, longest) {
  const bar = (time, colour) => longest && ui.bar(time / longest, { colour });
  return [
    small([`${words().worked} ${length(worked)}`, finished > 0 && words().finished(often(finished))].filter(Boolean).join(" · ")),
    bar(worked, "working"),
    small([`${words().waited} ${length(waited)}`, often(times)].filter(Boolean).join(" · ")),
    bar(waited, "warning"),
  ];
}

function card(one, longest) {
  return ui.column(
    { gap: 5, pad: 10, back: "raised", border: "line", radius: 6 },
    ui.text(one.name, { weight: "bold", cut: true }),
    ui.text([one.agent, one.workspace].filter(Boolean).join(" · "), { size: 11, colour: "muted", cut: true }),
    lines(one, longest),
  );
}

function head(which) {
  const all = [...new Set([...days(), now])];
  const at = all.indexOf(which);
  const step = (name, label, to) => to && ui.icon(name, { label, press: () => { shown = to === now ? null : to; } });
  return ui.row(
    { gap: 6 },
    step("back", words().earlier, all[at - 1]),
    ui.text(which === now ? words().today : weavr.language === "tr" ? which.split("-").reverse().join(".") : which, { weight: "bold", grow: true, cut: true }),
    step("right", words().later, all[at + 1]),
  );
}

weavr.view(() => {
  const which = shown && days().includes(shown) ? shown : now;
  const of = which === now ? day : weavr.store.get(which);
  const { agents, longest, ...all } = sum(of);
  return ui.scroll(
    { gap: 10, pad: 12 },
    head(which),
    agents.length > 1 && ui.column({ gap: 3 }, ui.text(words().all, { size: 12, colour: "accent" }), lines(all)),
    !agents.length && ui.text(words().calm, { colour: "muted" }),
    agents.map((one) => card(one, longest)),
    ui.text(`${words().since} ${clock(new Date(of.since))}.`, { size: 11, colour: "muted" }),
  );
});

keep();
weavr.on("terminals", count);
setInterval(() => {
  count();
  keep();
}, OFTEN);
