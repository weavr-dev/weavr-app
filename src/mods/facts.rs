//! What has to be known about a terminal before a line of a mod goes into it (`mods-3` 3.3), from
//! the words of the service.
use weavr_app_model::unseen::Facts;
use weavr_client::{QuestionView, RemoteStatus, Request, Response, StageView};

use crate::link::{Link, Look};

/// From this contract on the service says which terminals are shared live, whoever is there.
const SAYS_WHAT_IS_SHARED: u32 = 13;

/// How a question stands that no agent answers now. A later service may know more: that counts as
/// being answered.
const NOT_BEING_ANSWERED: [&str; 11] =
    ["delivered", "draft", "sending", "ready", "answered", "declined", "discarded", "cancelled", "revoked", "expired", "failed"];

fn facts(
    terminal: &str,
    contract: u32,
    remote: Option<&RemoteStatus>,
    questions: Option<&[QuestionView]>,
    stages: Option<&[StageView]>,
) -> Facts {
    let live = remote.filter(|_| contract >= SAYS_WHAT_IS_SHARED).map(|remote| {
        let shared = remote.shared.iter().filter(|one| one.session_id == terminal && !one.ended).map(|one| &one.login);
        let there = remote.watching.iter().filter(|one| one.session_id == terminal).map(|one| &one.login);
        let mut logins: Vec<String> = Vec::new();
        for login in shared.chain(there) {
            if !logins.contains(login) {
                logins.push(login.clone());
            }
        }
        logins
    });
    let being_answered = |q: &QuestionView| q.session_id == terminal && !NOT_BEING_ANSWERED.contains(&q.status.as_str());
    let asked = questions.map(|questions| questions.iter().any(being_answered));
    let stage = stages.and_then(|stages| stages.iter().find(|one| one.session_id == terminal)?.stage);
    Facts { live, asked, stage }
}

/// As the last look had it.
pub fn known(look: &Look, terminal: &str) -> Facts {
    facts(terminal, look.contract, look.remote.as_ref(), look.questions.as_deref(), look.agents.as_deref())
}

/// As it is now: what the window saw last can be some seconds old (WR-SEC-04).
pub async fn ask(link: &Link, contract: u32, terminal: &str) -> Facts {
    let asked = [Request::RemoteStatus {}, Request::Questions, Request::Stages].map(|request| link.ask(request));
    let (mut remote, mut questions, mut stages) = (None, None, None);
    for answer in asked {
        match answer.await {
            Ok(Ok(Response::Remote(status))) => remote = Some(status),
            Ok(Ok(Response::Questions { questions: all })) => questions = Some(all),
            Ok(Ok(Response::Stages { stages: all })) => stages = Some(all),
            _ => {}
        }
    }
    facts(terminal, contract, remote.as_deref(), questions.as_deref(), stages.as_deref())
}
