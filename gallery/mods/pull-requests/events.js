// What GitHub is asked, and what changed since the last time. No calls to Weavr here.
const FACTS = `number title url state isDraft merged updatedAt repository { nameWithOwner viewerPermission }`;
const WRITERS = ["ADMIN", "MAINTAIN", "WRITE"];

// A name of an account or a repository, and nothing that could change the question.
const good = (name) => /^[A-Za-z0-9_.-]+(\/[A-Za-z0-9_.-]+)?$/.test(name);

export function question(since, also = "") {
  const places = also.split(/[\s,]+/).filter(good).slice(0, 10);
  const scope = places.map((name) => (name.includes("/") ? `repo:${name}` : `user:${name}`)).join(" ");
  const changed = `${FACTS} author { login }
    comments(last: 5) { nodes { id createdAt author { login } } }
    reviews(last: 5) { nodes { id createdAt state author { login } } }`;
  const search = (name, words, facts, first) =>
    `${name}: search(type: ISSUE, first: ${first}, query: ${JSON.stringify(words)}) { nodes { ... on PullRequest { ${facts} } } }`;
  return `query { viewer { login }
    ${search("open", "is:pr is:open archived:false author:@me sort:updated", `${FACTS} reviewDecision commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }`, 30)}
    ${search("mine", `is:pr involves:@me updated:>${since}`, changed, 30)}
    ${scope ? search("others", `is:pr ${scope} updated:>${since}`, changed, 30) : ""} }`;
}

const facts = (pr) => ({
  repository: pr.repository.nameWithOwner,
  number: pr.number,
  title: pr.title,
  address: pr.url,
  write: WRITERS.includes(pr.repository.viewerPermission),
});

export function read({ data }) {
  const nodes = (found) => (found?.nodes ?? []).filter((pr) => pr?.number);
  const me = data.viewer.login;
  const changed = new Map();
  for (const pr of [...nodes(data.mine), ...nodes(data.others)]) {
    const said = [
      ...pr.comments.nodes.map((c) => ({ id: c.id, what: "comment", by: c.author?.login })),
      ...pr.reviews.nodes.map((r) => ({ id: r.id, what: r.state === "APPROVED" ? "approved" : r.state === "CHANGES_REQUESTED" ? "changes" : "comment", by: r.author?.login })),
    ];
    // An agent that writes a comment must not wake itself.
    changed.set(pr.url, { ...facts(pr), state: pr.merged ? "merged" : pr.state.toLowerCase(), own: pr.author?.login === me, said: said.filter((one) => one.by !== me) });
  }
  const open = nodes(data.open).map((pr) => ({
    ...facts(pr),
    draft: pr.isDraft,
    review: pr.reviewDecision,
    checks: pr.commits.nodes[0]?.commit.statusCheckRollup?.state ?? null,
  }));
  return { me, open, changed: [...changed.values()] };
}

const MOST = 400;

/** What is new against `before`, and what to compare with the next time. */
export function news(before, { open, changed }) {
  const known = new Map(Object.entries(before ?? {}));
  const events = [];
  const add = (pr, what, by = null) => events.push({ repository: pr.repository, number: pr.number, address: pr.address, write: pr.write, what, by });
  for (const pr of changed) {
    const old = known.get(pr.address);
    if (!old && pr.state === "open" && !pr.own) add(pr, "opened");
    if (pr.state !== "open" && old?.state !== pr.state) add(pr, pr.state);
    for (const one of pr.said) if (!old?.said?.includes(one.id)) add(pr, one.what, one.by);
    known.delete(pr.address);
    known.set(pr.address, { ...old, state: pr.state, said: pr.said.map((one) => one.id) });
  }
  for (const pr of open) {
    const old = known.get(pr.address);
    const failed = pr.checks === "FAILURE" || pr.checks === "ERROR";
    if (failed && old && old.checks !== pr.checks) add(pr, "failed");
    known.set(pr.address, { state: "open", said: [], ...old, checks: pr.checks });
  }
  return { seen: Object.fromEntries([...known].slice(-MOST)), events };
}

const SAYS = {
  en: { opened: "was opened", merged: "was merged", closed: "was closed without merging", comment: "has a new comment", approved: "was approved", changes: "needs changes, says a review", failed: "has failing checks" },
  tr: { opened: "açıldı", merged: "birleşti", closed: "birleşmeden kapandı", comment: "yeni bir yorum aldı", approved: "onaylandı", changes: "için değişiklik istendi", failed: "kontrollerinden kaldı" },
};

export function sentence({ repository, number, what, by }, language) {
  const says = (SAYS[language] ?? SAYS.en)[what];
  const who = by ? ` (${by})` : "";
  return language === "tr" ? `${repository} #${number} ${says}${who}.` : `Pull request ${repository} #${number} ${says}${who}.`;
}
