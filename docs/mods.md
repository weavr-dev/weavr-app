# Write a mod or a theme

A **mod** is a folder with two files that adds something to the Weavr app: a panel, commands, notices. A **theme** is a folder with one file that changes how the whole window looks; in files it is called a design. Both can be given to others, and you need no tools to write one: a text editor is enough.

- [Your first mod](#your-first-mod)
- [mod.json](#modjson) · [Permissions](#permissions) · [The script](#the-script) · [Parts of a panel](#parts-of-a-panel)
- [Themes](#themes)
- [Give it to others](#give-it-to-others)
- [Limits](#limits)

## Your first mod

Open **Settings → Mods and themes → Installed → Open the folder**. Make a folder there with the name `who-waits`, and these two files in it.

`mod.json`

```json
{
  "format": 1,
  "id": "who-waits",
  "name": "Who waits",
  "about": "The agents that wait for you.",
  "version": "1.0.0",
  "author": "Your name",
  "panel": {"side": "right", "size": 260},
  "permissions": {"terminals": true}
}
```

`main.js`

```js
weavr.view(() => {
  const waiting = weavr.terminals().filter((terminal) => terminal.state === "waiting");
  return ui.scroll(
    { pad: 12, gap: 8 },
    ui.text(`${waiting.length} waiting`, { weight: "bold" }),
    waiting.map((terminal) => ui.button(terminal.name, () => weavr.go(terminal))),
  );
});
```

The mod is on the settings page a moment later. Turn it on, agree to what it may do, and the panel is there. Now change a word in `main.js` and save: the panel follows. If something is wrong, the panel keeps what it showed and names the file and the line.

`console.log(…)` writes to the page of the mod: **Settings** beside its name.

Examples are in [`gallery/mods`](../gallery/mods). They use only what is described here; copy from them.

## mod.json

| Field | |
| --- | --- |
| `format` | `1` |
| `id` | The name of the folder: small letters, digits and `-`, from 2 to 40 signs |
| `name`, `about` | A text, or one for each language: `{"en": "To do", "tr": "Yapılacaklar"}` |
| `version`, `author`, `home` | `home` is an `https://` address. All three can be left out |
| `needs` | The lowest version of the Weavr app it works with, such as `"1.0.12"`. An earlier app says so and does not start the mod. Left out, it works with each |
| `main` | The script to start; `main.js` if left out. It can `import` other scripts of the same folder |
| `panel` | `side`: `left`, `right`, `top`, `bottom`, or `window` for one that opens over the terminals. `size`: its width or height, from 160 to 900 at a side (320 if left out), from 48 to 700 above or below (160), and from 280 to 1200 for `window` (640); a number beyond that becomes the nearest one. A panel at the left, right or bottom can be made small by its owner: two letters of the mod's name stand for it then. One above or below that is not as high as 80 is a line and has all of its width for itself: the app's buttons for a panel are not at its end, and its owner brings them back with a right-click. A mod without a panel leaves this out |
| `commands` | A list of `{"id": "…", "title": "…"}`. They are found with `F1` |
| `permissions` | What it wants to do beyond drawing; see below |
| `settings` | A list of `{"id", "title", "kind", "default"}`. `kind` is `switch`, `text`, or `choice` with `choices`: a list of `{"id", "title"}`. Weavr draws them on the page of the mod |

A field that is not in this table is an error, so that a mistake in writing does not stay unseen.

## Permissions

Whoever turns your mod on reads each of these in words first. Ask only for what you need. If a later version asks for more, the mod stops until its owner agrees. A mod that runs has what its own `mod.json` said when it started and its owner agreed to: what a later version leaves out, it no longer has.

| Permission | What becomes possible |
| --- | --- |
| `"terminals": true` | Names of workspaces and terminals, which agent runs there and what it is doing. Never what is written in a terminal |
| `"folders": true` | Where the workspaces are on this computer |
| `"notify": true` | Notices, always under the name of the mod |
| `"send": true` | A line for an agent. The owner sees every line first, until they choose otherwise for your mod |
| `"act": true` | Starting an agent in a new terminal, with a task. The owner sees every task first, until they choose otherwise for your mod |
| `"net": ["api.example.com"]` | Requests to these servers, over HTTPS only |
| `"run": ["gh"]` | Starting these programs. They can do everything the person can, and the window says so |
| `"logins": true` | Which login Weavr uses and which ones `gh` has, and `gh` for each of them. For the second it needs `"run": ["gh"]` as well |

## The script

A script is JavaScript in a sandbox of its own: there are no files, no network, no `require`, and no page. It has `weavr`, `ui`, `console`, `setTimeout`, `setInterval` (a second or more) and the language itself.

### Look

| | |
| --- | --- |
| `weavr.view(draw)` | `draw` returns the panel. It is called again whenever something changed: a terminal, a setting, a press, an answer, a timer |
| `weavr.terminals()` | A list of `{id, name, workspace, agent, about, state, since, started, shared, current, folder}`. `state` is `waiting`, `working`, `background`, `done` or `quiet`; `agent` is `null` where none runs; `since` and `started` are times in milliseconds; `folder` needs its permission |
| `weavr.workspace()` | The open one, `{name, folder}`, or `null` |
| `weavr.workspaces()` | All of them, `{name, folder}`; needs `folders` |
| `weavr.agents()` | The agents that can be started, `{id, name}`: those that are installed here and take a task. Needs `act`. Empty for a moment after the start of your mod |
| `weavr.login()` | The login of the account that Weavr uses, or `null` without one. Needs `logins` |
| `weavr.may` | `{start, lines}`, each `"no"` without the permission, `"asks"` if the owner sees each one first, or `"unseen"` |
| `weavr.settings()` | The settings of your mod |
| `weavr.language`, `weavr.theme` | `"en"` or `"tr"`; the colours, and `dark` |
| `weavr.on(what, do)` | `what` is `terminals`, `settings`, `login` (`do` gets the new one) or `command` (`do` gets the id of the command). Returns a function that ends it |

### Keep

`weavr.store.get(key, otherwise)`, `set(key, value)`, `remove(key)` and `keys()`. What is kept is there after a restart, up to 1 MB.

### Do

All of these return a promise. It fails with a reason if the mod may not do it.

| | Needs |
| --- | --- |
| `weavr.go(terminal)` shows a terminal | `terminals`, a press |
| `weavr.run(command)` runs one of: `next-waiting`, `next-tab`, `previous-tab`, `commands`, `new-terminal`, `open-project`, `questions`, `settings`, `find`, `toggle-column`, `alone`, `larger-text`, `smaller-text` | a press |
| `weavr.open(address)` opens a web page | a press |
| `weavr.copy(text)` copies | a press |
| `weavr.show()` shows your panel; `weavr.hide()` hides it | a press for `show` |
| `weavr.notify(title, body)`. One within three seconds of the last one is shown when they are over. If more come until then, only the last is shown and the others fail | `notify` |
| `weavr.send(terminal, line)` gives an agent a line. The owner sees it first; it is typed when the agent is free, and given up after ten minutes. The agent gets it as `<wr>line</wr>`, always: it is words for the agent and never one of the agent's own commands, such as those that begin with `!` or `/`. See below | `send` |
| `weavr.start({agent, workspace, name, task})` starts an agent in a new terminal and gives `{id, name}`. The owner sees the task first. The task is given in the same marks. See below | `act` |
| `weavr.fetch(address, {method, headers, body})` gives `{status, ok, headers, text, json()}`. It does not follow to another address | `net` |
| `weavr.exec(program, [arguments], {input, folder, as})` gives `{code, out, err}` | `run` |
| `weavr.logins()` gives `{logins, active}`: the logins that `gh` has at github.com, and the one it uses by itself. It asks GitHub whether they still hold, so ask seldom | `logins`, `run` with `gh` |

"A press" means that the person just pressed something of your mod, or ran one of its commands, not more than three seconds ago. While a new version of your mod loads, a press goes to the version that still runs, and the new one needs a press of its own. The panel of a mod that was stopped takes no press. A mod cannot take the window from somebody who is typing.

**Lines for agents, and new agents.** In the settings of your mod its owner can let its lines go, or its agents start, without seeing each one first. These are two switches, and both are off when a mod is turned on. The same switch stands on the card that shows a line or a start: turned on there, it counts once its owner says yes to that card. Weavr draws it, and of your mod there is only the name. Your mod cannot ask for the switches or turn them on; `weavr.may` says how they stand. Also then:

- A line into a terminal that is shared live with a teammate is shown first, and so is a task for a workspace that is shared with somebody. The same holds where Weavr cannot tell.
- A line waits while the agent works, waits for its owner, or has a question of a teammate, and while its owner types there. A yes of the owner does not change that.
- At most twenty lines go and six agents start unseen in an hour, from all mods together. At most three agents that mods started are open at the same time, seen first or not; one that is finished counts until its terminal is closed. Beyond that a call fails with a reason. Starting or installing a mod again changes nothing about it.
- The owner is told which mod wrote where or started what, and the page of the mod lists its last hundred of them with the first two hundred characters.
- One switch on the page for mods lets all of them ask again.

**Starting an agent.** `agent` is an `id` from `weavr.agents()`. `workspace` is one that Weavr lists: its folder, or its name if only one has it. `task` has 1 to 4000 characters and becomes one line. `name` is for the terminal and can be left out; one that is taken gets a number. No option and no model can be given, and the agent asks its owner for permissions as always. The terminal opens behind what is in front and says in its description which mod started it. You do not hear what the agent answers.

**GitHub.** `gh` can have several logins, and the active one is not always the one that is meant. With `logins` a mod starts it for a certain one: `weavr.exec("gh", ["api", "user"], {as: "deniz"})`, written as in `weavr.logins()`. The active one stays as it is, for other programs of its owner go by it. Say in your panel whose work it shows. Logging in and out and the settings of `gh` belong to its owner: `gh auth`, `gh alias`, `gh extension`, and `gh config` except to read, are refused.

**Words of strangers.** Text from the network can be written by anybody. Do not put it into a line or a task for an agent: an agent may take it for an order. What may go in: the words of the owner, such as a text they wrote in your settings, and values with a plain form that you check, such as a number. What may not: a title, a comment, a description, or a name that somebody else chose, such as that of a branch. Say what happened in your own words, as [`pull-requests`](../gallery/mods/pull-requests) and [`github`](../gallery/mods/github) do.

**Programs that start others.** A program you start in a workspace may start more of them. `git` runs what a repository names in its own settings, and a repository can come from anybody. If you only want to look, switch that off, as [`changes`](../gallery/mods/changes/git.js) does.

## Parts of a panel

A group takes how it looks first, if at all, and then what is in it. A list is taken apart, and `false` or `null` draws nothing, so `waiting && ui.text("…")` works.

| Part | How it can look |
| --- | --- |
| `ui.column(…)`, `ui.row(…)`, `ui.scroll(…)` | `gap`, `pad`, `width`, `height`, `grow`, `wrap`, `align` (`stretch`, `start`, `middle`, `end`), `spread` (`start`, `middle`, `end`, `between`), `back`, `border`, `radius`, `press`, `tip`, `menu`. A column also `order`; see below |
| `ui.text(text, …)`, `ui.badge(text, …)` | `size`, `colour`, `weight: "bold"`, `mono`, `cut` (one line), `grow` |
| `ui.button(text, press, …)` | `main`, `danger`, `off` |
| `ui.icon(name, …)` | `size`, `colour`; with `label` and `press` it is a button. Names: `close`, `split`, `plus`, `find`, `settings`, `right`, `down`, `up`, `column`, `folder`, `people`, `question`, `pin`, `back`, `terminal`, `menu`, `pull-request`, `draft`, `merged`, `branch`, `check`, `cross`, `clock`, `comment`, `tag`, `bolt`, `filter`, `play`, `pause`, `bell`, `bin`. With `label` alone a screen reader says it, and it stands beside the pointer |
| `ui.field(id, …)` | `label`, `hint`, `value`, `change`, `enter`. The two functions get the text. With `wrap: true` a long text is shown in up to eight rows and is scrolled after that. It stays one line: Enter calls `enter`, and a line break that is pasted becomes a space. An app from before `wrap` passes over it and shows one row |
| `ui.switch(label, on, press)` | |
| `ui.choice(id, …)` | One of several. `label`; `value`, the id of the chosen one; `choices`, a list of `{id, title}`; `change`, which gets the id. Without a chosen one it shows the `label`. In a list of more than ten one can type to find. With `many: true` it is several of them; see below. A row can also have `group`, `about`, `state` and `colour` |
| `ui.sign(state)` | The sign of an agent, for `terminal.state` |
| `ui.bar(value, …)` | From 0 to 1; `colour` |
| `ui.ring([{value, label, colour}], …)` | A ring that is cut by its values, from the top the way a clock goes. `size`, from 40 to 200; `text`, a few signs in its middle |
| `ui.bars([{value, label, colour}], …)` | Bars beside each other; the highest value has all of the `height`, from 16 to 200 |
| `ui.line()`, `ui.space()` | |

Colours have names, and they fit every theme: `text`, `muted`, `accent`, `working`, `warning`, `danger`, `border`, `line`, `screen`, `base`, `raised`, `select`, `chosen`, `on-fill`. `"#a4dc6c"` works as well.

**A menu of a part.** `menu` on a group is what the other mouse button offers for it, and with the keyboard on the part the menu key and `Shift+F10`:

```js
ui.column(
  {
    press: () => open(it),
    menu: [
      { title: "Copy the address", press: () => weavr.copy(it.address) },
      { title: "Throw away…", press: () => ask(it), danger: true, off: busy },
    ],
  },
  ui.text(it.title),
);
```

It has at most 20 rows. A row without a `title` is left out, and one that is `off` is seen and does nothing. To choose a row counts as a press of your owner, to open the menu does not. What stands first in the part is the name of the menu. Not everybody finds such a menu, and an app before it passes over `menu`: have each of its rows inside the part as well.

**Several of a list.** With `many`, each row has a box to tick, and the list stays open until its owner leaves it. `value` is a list of ids, and `change` gets the whole new list, in the order of `choices`:

```js
ui.choice("labels", {
  many: true,
  label: "Labels",
  value: chosen,
  choices: [
    { id: "bug", title: "bug", colour: "#d73a4a" },
    { id: "docs", title: "documentation", colour: "accent" },
  ],
  change: (ids) => { chosen = ids; },
});
```

An id in `value` that is no choice is passed over, and `change` does not hand it back: have all that is chosen among the `choices`, also what your source does not name any more. One id alone is a list of one. What your next view has as `value` is what counts, so you may refuse a tick. Set the new value in `change` itself and not after something you wait for: a tick you did not take within about half a second is gone, and the next one builds on your old `value`. An app before 1.0.51 passes over `many`: it lets one choose a single one, and `change` gets its id and not a list. Say `needs`.

**Rows of a choice.** Rows with the same `group` stand together below its name, and rows without one stand before all groups. `about` is a second, muted text. `state` draws the sign of an agent, as `ui.sign`. `colour` is a dot before the title, also where the list is closed; the title keeps its own colour. GitHub gives the colours of labels without the `#`: put it before them. Who types to find something finds it by title, `about` and `group`.

```js
ui.choice("who", {
  label: "Who does it",
  value: who,
  choices: [
    { id: "any", title: "Any agent" },
    ...weavr.terminals().map((one) => ({ id: one.id, title: one.name, group: one.workspace, about: one.agent, state: one.state })),
  ],
  change: (id) => { who = id; },
});
```

**Another order.** With `order` on a column, Weavr draws a handle before each thing in it. Its owner drags it to another place, or goes to the handle and presses `Alt+Up` or `Alt+Down`:

```js
ui.column(
  { gap: 6, order: (from, to) => { steps.splice(to, 0, ...steps.splice(from, 1)); } },
  steps.map((step) => ui.text(step)),
);
```

`from` and `to` count what is drawn in the column, from 0, and `to` is where the thing stands afterwards. `false` and `null` draw nothing and do not count. So give the things that can be moved a column of their own. It counts as a press. What is put back in its place calls nothing, and one thing alone has no handle. If your view has another number of things there meanwhile, or the one in hand begins with other words, it is let go and nothing is called: do not begin it with a text that changes by itself. A row and a scroll pass over `order`, and so does an app before 1.0.51: keep another way there, or say `needs`.

**Pictures.** A ring and bars say every `label` with its `value` to a screen reader and beside the pointer. Not everybody can tell the colours apart, and nobody should have to point to understand: write the numbers that matter beside the picture.

```js
ui.row(
  { gap: 12 },
  ui.ring([
    { value: 5, label: "Passed", colour: "working" },
    { value: 1, label: "Failed", colour: "danger" },
  ], { size: 56, text: "5/6" }),
  ui.column({ gap: 4 }, ui.text("5 passed"), ui.text("1 failed", { colour: "danger" })),
);
```

**A Weavr that does not know a part or an icon** draws nothing in its place and names it once on the page of the mod in the settings, so a mod for a newer one goes on in an older one. That is also what happens to a name with a mistake in it: look there if something is missing. `"ring" in ui` says whether there is such a part. If your mod is of no use without it, say so with `needs`. Apps before 1.0.12 know neither: a new part stops the mod, and they refuse a `mod.json` with `needs` in it as one they cannot read.

## Themes

A theme is `design.json` in a folder of its own, in `designs` beside `mods`. Everything but `format`, `id` and `name` can be left out, and what is left out stays as it is in Weavr.

```json
{
  "format": 1,
  "id": "evening",
  "name": {"en": "Evening", "tr": "Akşam"},
  "about": "Warm and dark.",
  "look": "dark",
  "colours": {
    "dark": {"screen": "#14100c", "base": "#1a1510", "raised": "#211a13", "select": "#2e2519", "chosen": "#382d1f", "accent": "#f0b060", "on-fill": "#1a1006"}
  },
  "font": "Cascadia Code",
  "column": {"width": 240, "shown": true},
  "panes": {"gap": 6, "radius": 8},
  "panels": [{"mod": "agent-board", "side": "right", "size": 300}]
}
```

| Field | |
| --- | --- |
| `look` | `dark` or `light`; left out, it follows Windows |
| `colours` | For `dark` and for `light`: the names above, `tab`, and `ansi`, a list of the sixteen colours of a terminal |
| `font` | The font of the terminals, if it is installed |
| `column` | The list of terminals: its `width`, and whether it is `shown` |
| `panes` | The `gap` between panes, up to 32, and the `radius` of their corners, up to 24 |
| `panels` | Which mods stand where. A mod you name is not turned on by that: its owner does it |

A colour that makes text hard to read is not used, and the settings page names it. The signs that protect somebody, such as the one for a shared terminal, cannot be hidden.

A theme can bring the mods it needs, in a folder `mods` of its own. Where it names one that is not there, Weavr says so and shows what the gallery has with that `id`.

## Give it to others

You need nobody's permission to be in the gallery:

1. Put the files in a public GitHub repository, with `mod.json` or `design.json` at its root.
2. Give the repository the topic `weavr-mod`, or `weavr-theme` for a theme: on its page on GitHub, the wheel beside **About**.

After a while it is on [weavr.dev](https://weavr.dev) and in the app, under **Settings → Mods and themes → Browse**. A fork or an archived repository is not listed, and Weavr can take something off the list.

Shown are the `name` (up to 60 characters), the `about` (up to 400, as plain text) and the `version` from your file, what a mod may do, and from GitHub the name of your account, the repository, its stars, its licence and the day of the last change. The `author` in the file is not shown there: anybody can write any name. From computers whose user said yes to the daily count, Weavr's server learns once a day that a mod of the gallery is on, each mod on its own and without an identifier.

The page of an entry in the app also shows your `README.md`, below what the app says itself: first its beginning, as far as its first picture if that comes soon, and the rest when somebody asks for it. So put a picture of what people get near the top.

- Shown are headings, lists, tables, quotes, code, links and pictures. A README with HTML in it is not shown.
- Pictures are PNG files in your repository, up to 12 of them, each up to 1 MB and 4000 × 4000. The words you give a picture are read to people who cannot see it. Instead of any other picture its words are shown.
- A long README ends after 400 paragraphs, list entries and the like, or 200 KB.

**Nobody at Weavr has looked at an entry unless it says so,** and the app writes that on each one. Even where somebody has, it is no promise that it is safe. What protects people is that a mod is off until they have read what it may do.

People install one commit, the one in the list. When you push another, they are offered it as a newer version, whatever `version` says, and nothing is replaced until they press. Their settings and what the mod kept stay. If it asks for more than before, it stops until they agree.

Your `id` belongs to you only in your own repository. Somebody else can use the same one, and then people see both with their owners.

Without the gallery it works too: at the end of **Installed** one writes `account/repository`, or `account/repository/folder` if there are several, and `@` with a tag or a branch for a certain one. A folder on the computer works as well.

## Limits

| | |
| --- | --- |
| Answering something that happened | half a second; for starting, two |
| Memory | 32 MB |
| Errors in a row | the third one stops the mod |
| One panel | 3000 parts, and each part of a ring and each bar is one |
| `ui.choice`, `ui.ring`, `ui.bars` | 200 choices, with `many` as well, 12 parts, 60 bars; more are an error, so that no picture leaves something out unseen |
| A request | 20 seconds; a program 30 seconds; 2 MB of answer |
| Lines and new agents | 8 that wait at once. Without being seen first 20 lines and 6 agents an hour, and 3 agents open, from all mods together |
| A folder | 400 files, 20 MB |

A mod that breaks one of these is stopped and says why. The terminals and the other mods notice nothing.
