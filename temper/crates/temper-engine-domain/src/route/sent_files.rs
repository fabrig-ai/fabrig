//! Party visibility and attempt fencing for sent chat files (temper/docs/design/domain/copies/files.md, 3).
use super::{Decision, Domain, Env, Limits, Work, forge, forge_route};
use jig_domain_contract::requests::PartyKind;
use jig_domain_core::{
    engine::application::{Facts, Read},
    reads::{self, Why},
};
use jig_domain_core_vocabulary::people::{Again, ApplicationScope};
use skein_lib::{Duration, Queue, Token};
use temper_engine_domain_procedures::workspace_claims::files;
use temper_engine_domain_views::documents::scoped_project;

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    request: Token,
    token: Token,
    retention: Duration,
    person: Option<u64>,
    upload: forge::FileUpload,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: super::work::Admission,
    party: u64,
    kind: PartyKind,
    upload: forge::FileUpload,
) {
    if domain.file_uploads.len() == domain.file_uploads.capacity() {
        super::applications::finished(domain, admission.request, Err(Again::Busy));
        return;
    }
    let read = domain.fresh_part();
    let task = upload.task();
    let person = if kind == PartyKind::Person { Some(party) } else { None };
    let pending =
        Pending { request: admission.request, token: admission.token, retention: admission.retention, person, upload };
    // Like task show, this can read a retained ended task. No unfiltered connector
    // context is exposed to the caller, even through the refusal's words.
    if let Some((answer, _)) = super::page_reads::read(domain, env, decision, read, party, reads::Read::Task { task }) {
        visible(domain, env, decision, pending, &answer);
    } else {
        domain.file_uploads.insert(read, pending).expect("bounded file admission reads");
    }
}

pub(super) fn visible(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    pending: Pending,
    answer: &reads::Answer,
) {
    let Pending { request, token, retention, person, upload } = pending;
    if let Err(why) = scoped_project(answer, ApplicationScope::Deployment) {
        if why == Why::Busy {
            super::applications::finished(domain, request, Err(Again::Busy));
        } else {
            let mut out = Queue::uncapped();
            domain.forge.file_task_unread(
                &crate::translate::environment_forge(env),
                request,
                token,
                retention,
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
        }
        return;
    }
    let chat = chat(domain, env, upload.task(), answer);
    domain.work.push(Work::Forge(forge::Event::FileUpload { request, token, retention, person, upload, chat }));
}

fn chat(domain: &mut Domain, env: &Env<Limits>, task: u64, answer: &reads::Answer) -> Option<forge::FileChat> {
    let requester = files::requester(&domain.forge, task, answer)?;
    let facts = super::application::facts(domain, env, Read::TaskContext { task });
    let context = if let Facts::TaskContext(Some(context)) = &facts { Some(context.as_ref()) } else { None };
    Some(files::chat(&domain.forge, env, domain.config.forge_connector, requester, context))
}
