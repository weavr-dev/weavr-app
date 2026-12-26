// How the time of a day adds up. No calls to Weavr here.

/** After a longer time without a look the computer slept: nobody knows what happened then. */
export const LONGEST = 90000;

const two = (n) => String(n).padStart(2, "0");
export const dayOf = (now) => `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
export const clock = (now) => `${two(now.getHours())}:${two(now.getMinutes())}`;

export const begin = (now) => ({ since: now, agents: {} });

/** What each terminal does now, to be compared with the next time. */
export const states = (terminals) => Object.fromEntries(terminals.filter((t) => t.agent).map((t) => [t.id, t.state]));

/** Adds what happened in these milliseconds. `before`: `states` of the look before this one. */
export function add(day, before, terminals, passed) {
  const time = passed > 0 && passed <= LONGEST ? passed : 0;
  for (const { id, name, workspace, agent, state } of terminals) {
    if (!agent) continue;
    // A terminal that is opened again under its name goes on in the same line.
    const key = JSON.stringify([workspace, name]);
    const one = (day.agents[key] ??= { name, workspace, agent, worked: 0, waited: 0, times: 0, finished: 0 });
    one.agent = agent;
    const was = before[id];
    if (was === "working" || was === "background") one.worked += time;
    if (was === "waiting") one.waited += time;
    if (was && was !== state && state === "waiting") one.times += 1;
    if (was && was !== state && state === "done") one.finished += 1;
  }
  return day;
}

/** Those who did something, the busiest first, and all of them together. */
export function sum(day) {
  const agents = Object.values(day?.agents ?? {}).filter((one) => one.worked || one.waited || one.times || one.finished);
  agents.sort((a, b) => b.worked + b.waited - (a.worked + a.waited));
  const all = (what) => agents.reduce((n, one) => n + one[what], 0);
  return { agents, worked: all("worked"), waited: all("waited"), times: all("times"), longest: Math.max(1, ...agents.flatMap((one) => [one.worked, one.waited])) };
}
