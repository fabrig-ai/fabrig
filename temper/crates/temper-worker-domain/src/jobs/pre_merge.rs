//! Route the merge job's preparatory hook and add its first result member (protocol/tooling.md, 4.3).
use alloc::boxed::Box;
use jig_domain_link::JobKind;
use skein_json::writer::{Encoder, Limits};
use skein_lib::{Env, Id, Queue, Token, Writer};

use crate::checkout::{PreMerge, PreMergeNote};
use crate::{Domain, PreMergeJob, Request, tooling};

const HOOK: &[u8] = b".temper/hooks/pre-merge";
const MEMBER: &[u8] = b"pre-merge";

pub(crate) fn request(
    domain: &Domain,
    env: &Env<crate::Limits>,
    client: Token,
    hold: Token,
    op: PreMerge,
    out: &mut Queue<Request>,
) {
    let workspace = domain.workspaces.get(Id::from_token(client)).expect("a hook belongs to a preparing workspace");
    let hosting = domain.host.hosting(workspace.run).expect("a hook belongs to a hosted job");
    let job = domain.job_specs.get(&(hosting.run, hosting.attempt)).expect("merge job's staged spec");
    let kind = domain.job_evidence.get(&(hosting.run, hosting.attempt)).expect("job evidence").kind;
    let most = domain.tooling.result_bound(kind).expect("admitted hook job kind");
    let prepare = kind == JobKind(1);
    out.push(Request::PreMerge {
        job: PreMergeJob {
            hold,
            owner: workspace.run,
            run: hosting.run,
            attempt: hosting.attempt,
            ceiling: job.ceiling,
            deadline: if prepare { job.attempt_deadline.saturating_since(env.now) } else { job.deadline },
            prepare,
            most,
        },
        op,
    });
}

pub(crate) fn note(domain: &mut Domain, client: Token, note: PreMergeNote, out: &mut Queue<Request>) {
    let workspace = domain.workspaces.get(Id::from_token(client)).expect("a hook belongs to a preparing workspace");
    let hosting = domain.host.hosting(workspace.run).expect("a hook belongs to a hosted job");
    let (text, stderr) = match note {
        PreMergeNote::Said { text, stderr } => (text, stderr),
        PreMergeNote::TreesDidNotMerge { stderr } => (tooling::hook_failure(HOOK, b"its trees did not merge"), stderr),
    };
    let job = domain.job_specs.get_mut(&(hosting.run, hosting.attempt)).expect("merge job's staged spec");
    let prepare = job.own.is_some();
    if !prepare {
        job.pre_merge = Some(text.clone());
    }
    out.push(Request::PreMergeNote { run: hosting.run, attempt: hosting.attempt, prepare, text, stderr });
}

pub(super) fn with_note(domain: &Domain, owner: Token, result: Box<[u8]>) -> Box<[u8]> {
    let Some(hosting) = domain.host.hosting(owner) else { return result };
    let Some(job) = domain.job_specs.get(&(hosting.run, hosting.attempt)) else { return result };
    let Some(text) = &job.pre_merge else { return result };
    let most = domain.tooling.result_bound(JobKind(3)).expect("a note belongs to an admitted merge kind");
    match insert(&result, text, most) {
        Some(with_note) => with_note,
        None => result,
    }
}

fn insert(result: &[u8], text: &[u8], most: u32) -> Option<Box<[u8]>> {
    // The command's result stays opaque. Only the opening brace, and whether it
    // needs a comma after the new member, matter; all original bytes are kept.
    let trimmed = result.trim_ascii_start();
    let after_brace = trimmed.strip_prefix(b"{")?;
    let start = result.len().checked_sub(after_brace.len())?;
    let comma: &[u8] = if after_brace.trim_ascii_start().first() == Some(&b'}') { b"" } else { b"," };
    let room = skein_lib::usize_of(most).checked_sub(result.len())?.checked_sub(comma.len())?;
    // The encoder's braces are not copied; allow them in its budget.
    let limits = Limits { length: u32::try_from(room.checked_add(2)?).ok()?, depth: 1 };
    let member = bounded_member(text, limits)?;
    let member = member.strip_prefix(b"{")?.strip_suffix(b"}")?;
    let mut output = Writer::new(result.len().checked_add(member.len())?.checked_add(comma.len())?);
    for part in [result.get(..start)?, member, comma, result.get(start..)?] {
        output.put(part).expect("measured merge result");
    }
    Some(output.finish())
}

fn bounded_member(text: &[u8], limits: Limits) -> Option<Box<[u8]>> {
    if let Some(member) = encode_member(text, b"", limits) {
        return Some(member);
    }
    // Walk back over characters, never cutting a UTF-8 character or an escape.
    let end = text.len().min(skein_lib::usize_of(limits.length));
    for end in (0..=end).rev() {
        if let Some(byte) = text.get(end)
            && byte & 0xc0 == 0x80
        {
            continue;
        }
        if let Some(member) = encode_member(text.get(..end)?, b"...", limits) {
            return Some(member);
        }
    }
    None
}

fn encode_member(text: &[u8], suffix: &[u8], limits: Limits) -> Option<Box<[u8]>> {
    let mut measure = Encoder::measure(&limits);
    member(&mut measure, text, suffix);
    let length = measure.measured().ok()?;
    let mut out = Encoder::write(length, &limits);
    member(&mut out, text, suffix);
    Some(out.finish())
}

fn member(out: &mut Encoder, text: &[u8], suffix: &[u8]) {
    out.object_start();
    out.key(MEMBER);
    out.string_parts(&[text, suffix]);
    out.object_end();
}
