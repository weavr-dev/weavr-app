// What GitHub is asked, and what waits for the person in its answers. No calls to Weavr here.
const MOST = 30;
/** A default branch that nobody touched for so long is no news. */
const RECENT = 30 * 24 * 3600 * 1000;

export function question() {
  const search = (name, words, facts) =>
    `${name}: search(type: ISSUE, first: ${MOST}, query: ${JSON.stringify(words)}) { issueCount nodes { ${facts} } }`;
  const facts = "number title repository { nameWithOwner } author { login }";
  return `query {
    ${search("reviews", "is:pr is:open archived:false review-requested:@me sort:updated", `... on PullRequest { ${facts} isDraft }`)}
    ${search("issues", "is:issue is:open archived:false assignee:@me sort:updated", `... on Issue { ${facts} }`)}
    viewer { login repositories(first: 15, isArchived: false, affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER], ownerAffiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER], orderBy: {field: PUSHED_AT, direction: DESC}) {
      nodes { nameWithOwner defaultBranchRef { name target { ... on Commit { oid committedDate author { user { login } } statusCheckRollup { state } } } } } } } }`;
}

export const NEWS = `notifications?per_page=${MOST}`;

// Names go into addresses and into lines for agents, so nothing else may be in them.
const good = (name) => /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(name ?? "");
const short = (title) => (title.length > 140 ? `${title.slice(0, 139)}…` : title);
const page = (repository, rest) => `https://github.com/${repository}/${rest}`;

/** `null` where GitHub did not say: with some logins it keeps a part of the answer back. */
export function readWaiting({ data }, now) {
  const found = (kind, asked, path) =>
    asked && {
      all: asked.issueCount,
      list: asked.nodes
        .filter((one) => Number.isInteger(one?.number) && good(one.repository?.nameWithOwner))
        .map(({ number, title, repository: { nameWithOwner: repository }, author, isDraft }) => ({
          kind, repository, number, title: short(title), by: author?.login ?? null, draft: isDraft === true, address: page(repository, `${path}/${number}`),
        })),
    };
  const failed = (data?.viewer?.repositories?.nodes ?? []).flatMap((one) => {
    const { name, target } = one?.defaultBranchRef ?? {};
    const state = target?.statusCheckRollup?.state;
    const own = target?.author?.user?.login === data.viewer.login && now - Date.parse(target.committedDate) < RECENT;
    if (!own || (state !== "FAILURE" && state !== "ERROR") || !good(one.nameWithOwner) || !/^[0-9a-f]{7,64}$/.test(target.oid)) return [];
    return [{ kind: "failed", repository: one.nameWithOwner, branch: name, commit: target.oid.slice(0, 7), address: page(one.nameWithOwner, `commit/${target.oid}/checks`) }];
  });
  return {
    reviews: found("review", data?.reviews, "pull") ?? null,
    issues: found("issue", data?.issues, "issues") ?? null,
    failed: data?.viewer ? { all: failed.length, list: failed } : null,
  };
}

const PAGES = { PullRequest: "pull", Issue: "issues" };
const LISTS = { Discussion: "discussions", Release: "releases", CheckSuite: "actions", WorkflowRun: "actions" };

export function readNews(notifications) {
  const list = notifications
    .filter((one) => one?.subject && good(one.repository?.full_name))
    .map(({ subject, repository: { full_name: repository } }) => {
      // The address in it is for programs, and some have none.
      const last = String(subject.url ?? "").split("/").pop();
      const number = PAGES[subject.type] && /^\d+$/.test(last) ? Number(last) : null;
      const commit = subject.type === "Commit" && /^[0-9a-f]{7,64}$/.test(last) ? last : null;
      const rest = number ? `${PAGES[subject.type]}/${number}` : commit ? `commit/${commit}` : (LISTS[subject.type] ?? "");
      return { kind: "news", repository, number, title: short(subject.title), address: page(repository, rest) };
    });
  return { all: list.length, list, more: notifications.length >= MOST };
}

/** Without what stands in one of the other lists already. */
export function onlyNew(news, others) {
  const there = new Set(others.flatMap((found) => found?.list ?? []).map((one) => one.address));
  const list = news.list.filter((one) => !there.has(one.address));
  return { ...news, all: list.length, list };
}

// In our own words: a title, a branch or a comment can be written by anybody, and an agent may
// take it for a task. Each line asks for an answer and for nothing to be changed.
const LINES = {
  en: {
    review: (one) => `Look at pull request ${one.repository} #${one.number} and tell me what you would change. Write nothing on GitHub. ${one.address}`,
    issue: (one) => `Look at issue ${one.repository} #${one.number}, which is mine to solve, and tell me how you would do it. Change nothing yet. ${one.address}`,
    failed: (one) => `The checks of commit ${one.commit} in ${one.repository} failed. Find out why and tell me. Change nothing yet. ${one.address}`,
    news: (one) => `There is something new on ${one.repository} #${one.number}. Tell me in short what it is about. Write nothing on GitHub. ${one.address}`,
  },
  tr: {
    review: (one) => `${one.repository} #${one.number} numaralı pull request'e bak, neyi değiştirirdin söyle. GitHub'a bir şey yazma. ${one.address}`,
    issue: (one) => `${one.repository} #${one.number} numaralı issue bana atandı. Bak ve nasıl çözerdin söyle. Henüz bir şey değiştirme. ${one.address}`,
    failed: (one) => `${one.repository} deposunda ${one.commit} commit'inin kontrolleri başarısız oldu. Nedenini bul ve söyle. Henüz bir şey değiştirme. ${one.address}`,
    news: (one) => `${one.repository} #${one.number} üzerinde yeni bir şey var. Ne hakkında olduğunu kısaca söyle. GitHub'a bir şey yazma. ${one.address}`,
  },
};

/** `null` where there is nothing an agent could look at. */
export function line(one, language) {
  return one.number || one.commit ? (LINES[language] ?? LINES.en)[one.kind](one) : null;
}
