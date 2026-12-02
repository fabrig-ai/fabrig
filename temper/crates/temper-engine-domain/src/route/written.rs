//! Admit a change written from a judged batch (temper/docs/design/domain/forge/change/written.md, 2 and 4).
use super::{Decision, Domain, Env, Limits, forge, forge_route, opened, work};
use crate::WaysBatchRead;
use alloc::boxed::Box;
use skein_lib::{List, Queue, base64, bytes};
use temper_engine_domain_reporting::way_pages::batch::{self, Composed};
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
    offer: Option<&work::CreatingOffer>,
) {
    let project = batch.project;
    let draft = match prepare(domain, env, person, batch) {
        Ok(draft) => draft,
        Err(refusal) => {
            let mut out = Queue::uncapped();
            domain.forge.refuse_ways(
                &crate::translate::environment_forge(env),
                admission.request,
                admission.token,
                admission.retention,
                refusal,
                &mut out,
            );
            forge_route::outputs(domain, env, decision, &mut out);
            return;
        }
    };
    let home = domain.forge.home(project).expect("composed over this project's home");
    let member = opened::build(
        domain,
        env,
        offer,
        home,
        home.landing.clone(),
        forge::OpenBudget::AsAllowed,
        draft.words,
        draft.source,
    );
    opened::submit(domain, env, decision, admission, project, member);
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
