//! Admit a change written from a judged batch (temper/docs/design/domain/forge/change/written.md, 2 and 4).
use super::{Decision, Domain, Env, Limits, forge, forge_route, people, tasks, work};
use crate::WaysBatchRead;
use alloc::boxed::Box;
use jig_domain_contract::requests::PartyFacts;
use skein_lib::{List, Queue, base64, bytes};
use temper_engine_domain_reporting::way_pages::batch::{self, Composed};
use temper_engine_domain_settings::work::resolution::{Selection, StartRecipe};
use temper_engine_domain_ways::work::{self as ways_work, offers::landing_exit};
use temper_protocol_worker_wire::{
    encode_written_parameter,
    v1::{self, Record},
};

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    person: u64,
    batch: WaysBatchRead,
    facts: &PartyFacts,
) {
    let project = batch.project;
    let draft = match prepare(domain, env, person, batch) {
        Ok(draft) => draft,
        Err(why) => return refuse(domain, env, decision, admission, why),
    };
    let catalog = match work::catalog(domain, project) {
        Ok(catalog) => catalog,
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    let way = match landing_exit(&catalog) {
        Ok(Some(way)) => way,
        Ok(None) => {
            let forge_route::OpenedInput::Written(parameter) = draft.source.input else {
                unreachable!("prepared Save has written files")
            };
            return super::publication::admitted(domain, env, decision, admission, project, parameter, facts);
        }
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    let selection = Selection {
        person,
        start: StartRecipe::Way(way),
        origin: catalog.origin(),
        grant: None,
        roster: facts.roster.as_ref(),
    };
    let member = match make(domain, env, decision, project, &selection, facts.creating_offer.as_deref(), draft) {
        Ok(member) => member,
        Err(work::Refusal::Core(why)) => {
            submit(domain, env, decision, admission, project, Err(forge::ApplicationOutcome::CoreRefused(why)));
            return;
        }
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    if let Some(why) = member_room(&member, env.limits.tasks.spec_bytes) {
        return refuse(domain, env, decision, admission, why);
    }
    let member = match ways_work::party(member.delegate, member.symbols) {
        Ok(member) => Ok(member),
        Err(work::Refusal::Core(why)) => Err(forge::ApplicationOutcome::CoreRefused(why)),
        Err(why) => return refuse(domain, env, decision, admission, way_fault(why)),
    };
    submit(domain, env, decision, admission, project, member);
}

fn submit(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    project: u32,
    member: Result<people::Member, forge::ApplicationOutcome>,
) {
    let work::Admission { request, token, retention } = admission;
    let outcome = match &member {
        Ok(_) => None,
        Err(outcome) => Some(outcome.clone()),
    };
    let mut out = Queue::uncapped();
    let ready =
        domain.forge.opening(&crate::translate::environment_forge(env), request, token, retention, outcome, &mut out);
    forge_route::outputs(domain, env, decision, &mut out);
    if ready {
        let intent = jig_domain_contract::requests::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create {
                batch: jig_domain_contract::ops::Batch::People(Box::new([member.expect("prepared opening")])),
            },
        );
        super::forge_up(
            domain,
            jig_domain_contract::Up::Requests(jig_domain_contract::requests::Up::Part { request, intent }),
        );
    }
}

fn make(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    selection: &Selection<'_>,
    offer: Option<&work::CreatingOffer>,
    draft: Draft,
) -> Result<work::Member, work::Refusal> {
    if let Err(why) = work::creating_offer(offer) {
        return Err(work::Refusal::Core(why));
    }
    let call = ways_work::creation(project, draft.words);
    let resolved = work::resolution(domain, env, decision, project, selection, &call.values)?;
    let home = domain.forge.home(project).expect("composed over this project's home");
    let values =
        work::Making { call: &call, requester: work::Requester::Person(selection.person), offer, caller: None };
    let source = temper_engine_domain_procedures::work_members::HandedChange {
        repository: home.clone(),
        input: draft.source.input,
        title: Some(draft.source.title),
        holder: None,
    };
    let mut member = temper_engine_domain_procedures::work_members::resolved_root(
        work::members::inputs(domain),
        env,
        values,
        resolved,
        Some(source),
    )?;
    let terms = &mut member.delegate.authority;
    if !terms.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::WRITE_KIND)) {
        return Err(lacking(people::Lack::TaskKind { executor: None }));
    }
    if terms.delegation.tasks == 0 {
        return Err(lacking(people::Lack::Tasks { left: 0 }));
    }
    if terms.delegation.depth == 0 {
        return Err(lacking(people::Lack::Depth { most: 0 }));
    }
    if !home.kinds.open || !home.kinds.push {
        return Err(lacking(people::Lack::ResourceAccess));
    }
    let grants = temper_engine_domain_procedures::change::change_grants(
        domain.config.forge_connector,
        env,
        home,
        &terms.grants,
        false,
        true,
    )
    .or(Err(lacking(people::Lack::Shape)))?;
    let (mut push, mut branch) = (false, false);
    for grant in &grants {
        push |= grant.kind == 2;
        branch |= grant.kind == 9;
    }
    if !push {
        return Err(lacking(people::Lack::Grant { kind: 2 }));
    }
    if !branch {
        return Err(lacking(people::Lack::Grant { kind: 9 }));
    }
    terms.grants = grants;
    Ok(member)
}

fn lacking(lacking: people::Lack) -> work::Refusal {
    work::Refusal::Core(people::Refusal::Authority { proposable: None, lacking })
}

fn way_fault(why: work::Refusal) -> forge::WaysRefusal {
    fault(ways_work::bounded_text(
        ways_work::tool_refusal_words(why),
        skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.ways_refused_faults_item),
    ))
}

fn refuse(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    admission: work::Admission,
    why: forge::WaysRefusal,
) {
    let mut out = Queue::uncapped();
    domain.forge.refuse_ways(
        &crate::translate::environment_forge(env),
        admission.request,
        admission.token,
        admission.retention,
        why,
        &mut out,
    );
    forge_route::outputs(domain, env, decision, &mut out);
}

fn member_room(member: &work::Member, bound: u32) -> Option<forge::WaysRefusal> {
    let spec = &member.delegate.spec;
    let mut other = skein_lib::len_u64(spec.words.len());
    let mut files = 0;
    for parameter in &spec.parameters {
        match parameter {
            tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, value } => {
                files = skein_lib::len_u64(value.len());
            }
            tasks::Parameter::Bytes { value, .. } => other = other.saturating_add(skein_lib::len_u64(value.len())),
            tasks::Parameter::Resource { .. } | tasks::Parameter::Number { .. } => {}
        }
    }
    let available = u64::from(bound).saturating_sub(other);
    if files > available { Some(room(files, available)) } else { None }
}

struct Draft {
    words: Box<[u8]>,
    source: forge_route::OpenedSource,
}

fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    person: u64,
    batch: WaysBatchRead,
) -> Result<Draft, forge::WaysRefusal> {
    let project = batch.project;
    let composed = match super::ways::batch::compose(domain, env, batch) {
        Ok(composed) => composed,
        Err(answer) => return Err(forge::WaysRefusal { faults: answer.faults, past: answer.past }),
    };
    if let Some(refusal) = batch::refusal(&domain.forge, &composed) {
        return Err(refusal);
    }
    let files = composed.written();
    if files.is_empty() {
        return Err(fault(b".temper/: the batch changes no file".as_slice().into()));
    }
    let title: &[u8] = if composed.first() { b"Add .temper/ with your ways" } else { b"Change how work runs" };
    let words = words(person, &composed, &files);
    let mut write = List::uncapped();
    for file in files {
        write.push(v1::WriteFile { path: file.path, text: file.bytes }).expect("one entry per written file");
    }
    let request = v1::WriteRequest { message: title.into(), files: write };
    let home = domain.forge.home(project).expect("composed over this project's home");
    let other = words.len().saturating_add(title.len()).saturating_add(home.landing.len());
    let member_room = u64::from(env.limits.tasks.spec_bytes).saturating_sub(skein_lib::len_u64(other));
    let parameter = parameter(&request, member_room)?;
    Ok(Draft {
        words,
        source: forge_route::OpenedSource { title: title.into(), input: forge_route::OpenedInput::Written(parameter) },
    })
}

fn parameter(request: &v1::WriteRequest, member_room: u64) -> Result<Box<[u8]>, forge::WaysRefusal> {
    let Ok(size) = request.measure(&v1::CEILINGS) else {
        return Err(fault(b".temper/: the files to write exceed the write request's file bounds".as_slice().into()));
    };
    let limit = forge::jobs::write_request_room();
    if size > limit {
        return Err(room(u64::from(size), u64::from(limit)));
    }
    let encoded = u64::from(base64::encoded_len(base64::Alphabet::Standard, size).expect("bounded write request"));
    if encoded > member_room {
        return Err(room(encoded, member_room));
    }
    Ok(encode_written_parameter(request))
}

fn fault(line: Box<[u8]>) -> forge::WaysRefusal {
    forge::WaysRefusal { faults: Box::new([line]), past: 0 }
}

fn room(size: u64, limit: u64) -> forge::WaysRefusal {
    fault(bytes::concat(&[
        b".temper/: the files to write hold ",
        &forge_route::decimal(size),
        b" bytes, past the ",
        &forge_route::decimal(limit),
        b" one change carries",
    ]))
}

fn words(person: u64, composed: &Composed, files: &[forge::DotTemperFile]) -> Box<[u8]> {
    use forge::routing::append;
    let mut words = List::uncapped();
    append(&mut words, b"Written by temper from the ways person ");
    append(&mut words, &forge_route::decimal(person));
    append(&mut words, b" picked, over the last good .temper/ at ");
    append(&mut words, &forge::commit_text(&composed.commit()));
    append(&mut words, b".\n");
    for file in files {
        append(&mut words, b"\n- ");
        append(&mut words, &file.path);
        if composed.stock(&file.path) {
            append(&mut words, b" (the stock's text)");
        }
    }
    words.into_boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_member_bound_counts_base64_not_the_worker_bytes() {
        let request = v1::WriteRequest {
            message: b"Change how work runs".as_slice().into(),
            files: List::from_boxed(Box::new([v1::WriteFile {
                path: b".temper/ways.toml".as_slice().into(),
                text: b"offer = []\n".as_slice().into(),
            }])),
        };
        let encoded = encode_written_parameter(&request);
        let exact = skein_lib::len_u64(encoded.len());
        assert_eq!(parameter(&request, exact).expect("exact encoded room"), encoded);
        let smaller = exact.checked_sub(1).expect("a nonempty request");
        let refused = parameter(&request, smaller).expect_err("one byte past the member room");
        assert_eq!(refused.faults, room(exact, smaller).faults);
        assert_eq!(refused.past, 0);
    }
}
