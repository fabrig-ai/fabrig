//! Fit a Save's files and authority to the write job.
use crate::work_members::Member;
use alloc::boxed::Box;
use jig_domain_core::{people, tasks};
use skein_lib::{Env, List, base64, bytes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_ways::work::{self, Refusal};
use temper_protocol_worker_wire::{
    encode_written_parameter,
    v1::{self, Record},
};

pub fn restrict(
    connector: u16,
    env: &Env<Limits>,
    home: &forge::Repository,
    member: &mut Member,
) -> Result<(), Refusal> {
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
    let grants = crate::change::change_grants(connector, env, home, &terms.grants, false, true)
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
    Ok(())
}

fn lacking(lacking: people::Lack) -> Refusal {
    Refusal::Core(people::Refusal::Authority { proposable: None, lacking })
}

#[must_use]
pub fn way_fault(why: Refusal) -> forge::WaysRefusal {
    fault(work::bounded_text(
        work::tool_refusal_words(why),
        skein_lib::usize_of(temper_client_protocol_wire::v1::CEILINGS.ways_refused_faults_item),
    ))
}

#[must_use]
pub fn member_room(member: &Member, bound: u32) -> Option<forge::WaysRefusal> {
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

pub fn encode(
    title: &[u8],
    files: Box<[forge::DotTemperFile]>,
    member_room: u64,
) -> Result<Box<[u8]>, forge::WaysRefusal> {
    let mut write = List::uncapped();
    for file in files {
        write.push(v1::WriteFile { path: file.path, text: file.bytes }).expect("one entry per written file");
    }
    let request = v1::WriteRequest { message: title.into(), files: write };
    parameter(&request, member_room)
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

#[must_use]
pub fn fault(line: Box<[u8]>) -> forge::WaysRefusal {
    forge::WaysRefusal { faults: Box::new([line]), past: 0 }
}

fn room(size: u64, limit: u64) -> forge::WaysRefusal {
    fault(bytes::concat(&[
        b".temper/: the files to write hold ",
        &forge::routing::decimal(size),
        b" bytes, past the ",
        &forge::routing::decimal(limit),
        b" one change carries",
    ]))
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with strings and vectors"
)]
mod tests {
    use super::*;

    fn request(files: usize, text: usize) -> v1::WriteRequest {
        let files = (0..files).map(|number| v1::WriteFile {
            path: format!(".temper/ways/variant-{number}.toml").into_bytes().into(),
            text: vec![b' '; text].into(),
        });
        v1::WriteRequest {
            message: b"Change how work runs".as_slice().into(),
            files: List::from_boxed(files.collect()),
        }
    }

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

    #[test]
    fn files_past_the_write_job_or_the_members_room_are_refused_in_bytes() {
        let text =
            usize::try_from(temper_client_protocol_wire::v1::CEILINGS.batch_file_text).expect("a file bound") - 1;
        let limit = u64::from(forge::jobs::write_request_room());
        // How many files, each at the client's bound, and the room the member has: refused by the write job's room
        // (true, counted in the worker's bytes), by the member's (false, in base64 text), or not at all.
        for (files, member, refused_by) in
            [(1, u64::MAX, None), (7, u64::MAX, None), (8, u64::MAX, Some(true)), (1, 100, Some(false))]
        {
            let request = request(files, text);
            let size = request.measure(&v1::CEILINGS).expect("files within the worker's bounds");
            let answer = parameter(&request, member);
            let Some(by_job) = refused_by else {
                assert!(u64::from(size) <= limit && answer.is_ok(), "{files} files: {size} of {limit}");
                continue;
            };
            let expected = if by_job { room_words(u64::from(size), limit) } else { room_words(encoded(size), member) };
            let refused = answer.expect_err("past the room");
            assert_eq!((refused.faults, refused.past), (expected.faults, 0), "{files} files, room {member}");
        }
    }

    fn encoded(size: u32) -> u64 {
        u64::from(base64::encoded_len(base64::Alphabet::Standard, size).expect("bounded write request"))
    }

    fn room_words(size: u64, limit: u64) -> forge::WaysRefusal {
        let words = format!(".temper/: the files to write hold {size} bytes, past the {limit} one change carries");
        fault(words.into_bytes().into())
    }
}
