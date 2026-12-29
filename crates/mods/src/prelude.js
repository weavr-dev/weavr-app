// What a script finds: `weavr`, `ui`, `console` and timers. The app checks every call again, so
// nothing here has to hold a mod back.
(function (host, start) {
  "use strict";
  const { parse, stringify } = JSON;
  const MOST_CALLS = 64;
  const LEAST_TIME = 1000;

  let world = start.world;
  let settings = start.settings;
  const kept = new Map(Object.entries(start.store));
  const hears = { terminals: [], command: [], settings: [], login: [] };
  const waits = new Map();
  let calls = 0;
  let draw = null;

  // ---- asking the app ----

  function call(name, about) {
    return new Promise((yes, no) => {
      if (waits.size >= MOST_CALLS) {
        throw new Error(`more than ${MOST_CALLS} calls wait for an answer`);
      }
      const id = ++calls;
      waits.set(id, [yes, no]);
      host.call(id, name, stringify(about ?? null));
    });
  }

  function words(value) {
    return typeof value === "string" ? value : value instanceof Error ? `${value.name}: ${value.message}` : stringify(value) ?? String(value);
  }

  const said = (...what) => host.said(what.map(words).join(" "));

  const copy = (value) => (value === undefined ? undefined : parse(stringify(value)));

  const weavr = {
    get language() { return world.language; },
    get theme() { return copy(world.theme); },
    get may() { return copy(world.may) ?? { start: "no", lines: "no" }; },
    view(how) {
      if (typeof how !== "function") throw new TypeError("weavr.view takes a function that returns parts of `ui`");
      draw = how;
    },
    on(what, how) {
      const list = hears[what];
      if (!list) throw new TypeError(`weavr.on: \`${what}\` is none of ${Object.keys(hears).join(", ")}`);
      if (typeof how !== "function") throw new TypeError("weavr.on takes a function");
      list.push(how);
      return () => { const at = list.indexOf(how); if (at >= 0) list.splice(at, 1); };
    },
    terminals() {
      if (!world.terminals) throw new Error("the permission `terminals` is missing");
      return copy(world.terminals);
    },
    workspace: () => copy(world.workspace) ?? null,
    workspaces() {
      if (!world.workspaces) throw new Error("the permission `folders` is missing");
      return copy(world.workspaces);
    },
    agents() {
      if (!world.agents) throw new Error("the permission `act` is missing");
      return copy(world.agents);
    },
    login() {
      if (world.login === undefined) throw new Error("the permission `logins` is missing");
      return world.login;
    },
    logins: () => call("logins"),
    settings: () => copy(settings),
    store: Object.freeze({
      get: (key, otherwise = null) => (kept.has(String(key)) ? copy(kept.get(String(key))) : otherwise),
      set(key, value) {
        kept.set(String(key), copy(value ?? null));
        return call("keep", { key: String(key), value: value ?? null });
      },
      remove(key) {
        kept.delete(String(key));
        return call("keep", { key: String(key) });
      },
      keys: () => [...kept.keys()],
    }),
    go: (terminal) => call("go", { terminal: String(terminal?.id ?? terminal) }),
    run: (command) => call("run", { command: String(command) }),
    open: (address) => call("open", { address: String(address) }),
    copy: (text) => call("copy", { text: String(text) }),
    show: () => call("show"),
    hide: () => call("hide"),
    notify: (title, body = "") => call("notify", { title: String(title), body: String(body) }),
    send: (terminal, line) => call("send", { terminal: String(terminal?.id ?? terminal), line: String(line) }),
    start: ({ agent, workspace, name, task } = {}) =>
      call("start", { agent: agent?.id ?? agent, workspace: workspace?.folder ?? workspace?.name ?? workspace, name, task }),
    async fetch(address, { method = "GET", headers = {}, body = null } = {}) {
      const text = body === null || typeof body === "string" ? body : stringify(body);
      const answer = await call("fetch", { address: String(address), method: String(method), headers, body: text });
      return { ...answer, ok: answer.status >= 200 && answer.status < 300, json: () => parse(answer.text) };
    },
    exec: (program, args = [], { input = null, folder = null, as = null } = {}) =>
      call("exec", { program: String(program), args: args.map(String), input, folder, as }),
  };

  // ---- parts ----

  const parts = (of) => of.flat(9);
  const isPart = (value) => value !== null && typeof value === "object" && !Array.isArray(value) && !("is" in value);
  // The first thing given may say how the group looks; everything else is in it.
  const group = (is) => (...of) => (isPart(of[0]) ? { ...of[0], is, of: parts(of.slice(1)) } : { is, of: parts(of) });
  const column = group("column");
  // A press brings one value, and an order is two.
  const inOrder = (how) => (typeof how?.order === "function" ? { ...how, order: ([from, to]) => how.order(from, to) } : how);
  const ui = {
    column: (how, ...of) => column(isPart(how) ? inOrder(how) : how, ...of),
    row: group("row"),
    scroll: group("scroll"),
    text: (text, how = {}) => ({ ...how, is: "text", text: String(text ?? "") }),
    badge: (text, how = {}) => ({ ...how, is: "badge", text: String(text ?? "") }),
    button: (text, press, how = {}) => ({ ...how, is: "button", text: String(text ?? ""), press }),
    icon: (name, how = {}) => ({ ...how, is: "icon", name }),
    sign: (state) => ({ is: "sign", state: state ?? "quiet" }),
    bar: (value, how = {}) => ({ ...how, is: "bar", value }),
    field: (id, how = {}) => ({ ...how, is: "field", id: String(id) }),
    switch: (label, on, press) => ({ is: "switch", label, on: Boolean(on), press }),
    choice: (id, how = {}) => ({ ...how, is: "choice", id: String(id) }),
    ring: (parts, how = {}) => ({ ...how, is: "ring", parts }),
    bars: (bars, how = {}) => ({ ...how, is: "bars", bars }),
    line: () => ({ is: "line" }),
    space: () => ({ is: "space" }),
  };
  // A part that only a later Weavr has draws nothing here; the app names it to the author.
  const orNothing = {
    get: (of, name) => (name in of || typeof name !== "string" ? of[name] : () => ({ is: name })),
  };

  // Every function in a view gets a number, and a press comes back with it. A press on what was
  // shown a moment ago still finds its function, and so does one in a menu that is still open. One
  // that is pressed several times before anybody saw what came of the first finds it each time.
  let shown = null;
  let first = 1;
  let does = new Map();
  let did = new Map();
  let ofMenu = new Map();
  let again = new Map();

  function view() {
    if (!draw) return undefined;
    const tree = draw() ?? null;
    let found = [];
    const numbered = (from) => {
      found = [];
      return stringify(tree, (_, value) => (typeof value === "function" ? from + found.push(value) - 1 : value)) ?? "null";
    };
    const shape = numbered(0);
    const changed = shape !== shown;
    if (changed) {
      shown = shape;
      did = does;
      first += does.size;
      does = new Map();
    }
    // The same picture still gets its new functions: they know what the old ones did not.
    found.forEach((how, at) => does.set(first + at, how));
    return changed ? numbered(first) : undefined;
  }

  // ---- time ----

  let clock = 0;
  let timers = [];
  let timer = 0;
  const later = (every) => (how, time = 0, ...values) => {
    if (typeof how !== "function") throw new TypeError("a timer takes a function");
    const wait = Math.max(LEAST_TIME, Number(time) || 0);
    timers.push({ id: ++timer, at: clock + wait, every: every ? wait : 0, how: () => how(...values) });
    return timer;
  };
  const stop = (id) => { timers = timers.filter((one) => one.id !== id); };

  // ---- hearing from the app ----

  function hear(now, what, about) {
    clock = now;
    const [a, b, c] = parse(about);
    switch (what) {
      case "world": {
        const before = stringify(world.terminals) + stringify(world.workspace);
        const login = world.login;
        world = a;
        if (stringify(world.terminals) + stringify(world.workspace) !== before) hears.terminals.forEach((how) => how(copy(world.terminals)));
        if (world.login !== login) hears.login.forEach((how) => how(world.login));
        break;
      }
      case "settings":
        settings = a;
        hears.settings.forEach((how) => how(copy(settings)));
        break;
      case "command":
        hears.command.forEach((how) => how(a));
        break;
      case "press": {
        const how = does.get(a) ?? did.get(a) ?? ofMenu.get(a) ?? again.get(a);
        again = new Map([[a, how]]);
        return how?.(b);
      }
      case "menu":
        ofMenu = new Map([...did, ...does]);
        break;
      case "answer": {
        const wait = waits.get(a);
        waits.delete(a);
        if (wait) b ? wait[0](c) : wait[1](new Error(c));
        break;
      }
    }
  }

  function tick(now) {
    clock = now;
    const due = timers.filter((one) => one.at <= now);
    timers = timers.filter((one) => one.at > now || one.every);
    for (const one of due) one.at = now + one.every;
    for (const one of due) one.how();
  }

  const nextTime = () => (timers.length ? Math.min(...timers.map((one) => one.at)) : -1);

  const refused = new Map();
  const refuse = (promise, why, handled) => void (handled ? refused.delete(promise) : refused.set(promise, why));
  function lost() {
    const [why] = refused.values();
    const any = refused.size > 0;
    refused.clear();
    if (any) throw why instanceof Error ? why : new Error(words(why));
  }

  Object.assign(globalThis, {
    weavr: Object.freeze(weavr),
    ui: new Proxy(Object.freeze(ui), orNothing),
    console: Object.freeze({ log: said, info: said, warn: said, error: said, debug: said }),
    setTimeout: later(false),
    setInterval: later(true),
    clearTimeout: stop,
    clearInterval: stop,
  });
  return { hear, view, tick, nextTime, refuse, lost };
});
