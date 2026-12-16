//! Smith payloads are translated in the worker layer (jig's
//! protocol/channel/owners.md, 1.1 and 1.4). The receiving charter's outputs
//! follow temper/docs/design/domain/agent/charter.md, 5.
use alloc::boxed::Box;
use jig_domain_host as hub;
use jig_protocol_worker_agents::route;
use skein_lib::{List, Reader, Token};
use smith_host_domain as smith;
use temper_protocol_worker_wire::v1::Record;
use temper_worker_domain::{AgentFact, Encodable, Encoded, ReportedFact};

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn fact(owner: Token, fact: AgentFact, limits: &smith_host_protocol::Limits) -> temper_worker_domain::Event {
    let activity = match fact {
        AgentFact::Count(body) => match route::activity(&body, limits) {
            Some(activity) => Some(ReportedFact::Activity(activity)),
            None => None,
        },
        AgentFact::Background { number, description } => {
            Some(ReportedFact::Background(route::background_begun(number, description)))
        }
        AgentFact::BackgroundEnded { number } => Some(ReportedFact::Background(route::background_ended(number))),
    };
    temper_worker_domain::Event::Activity { owner, activity }
}

#[must_use]
pub fn encode(value: Encodable, agent: &crate::settings::Agent) -> Encoded {
    match value {
        Encodable::Part(part) => match route::encode_part(part, &agent.limits, &agent.endpoints) {
            Some(part) => Encoded::Part(part),
            None => Encoded::Undecodable,
        },
        Encodable::Turn(turn) => match route::encode_turn(turn, &agent.limits, &agent.endpoints) {
            Some(turn) => Encoded::Turn(turn),
            None => Encoded::Undecodable,
        },
        Encodable::CallName(name) => match route::encode_call_name(name, &agent.limits) {
            Some(name) => Encoded::CallName(name),
            None => Encoded::Undecodable,
        },
        Encodable::Result(result) => match route::encode_result(result, &agent.limits) {
            Some(result) => Encoded::Result(result),
            None => Encoded::Undecodable,
        },
    }
}

/// Decode the hub start, including its live ask (domain/worker/hosted-runs.md, 1.1, and domain/worker/README.md, 6).
/// Set the receiving agent's effective outputs before fitting the brief.
pub fn decode(
    run: Token,
    source: hub::Start,
    agent: &crate::settings::Agent,
) -> Result<Box<smith::Start>, hub::Undecoded> {
    let mut start =
        route::decode(run, source, &agent.limits, &agent.host_limits, &agent.endpoints, route::Evidence::Reply)?;
    let mut charter = start.charter.into_value();
    fit_output(&mut charter.llm, &agent.bounds.endpoints);
    for model in &mut charter.models {
        fit_output(model, &agent.bounds.endpoints);
    }
    start.charter =
        smith::Charter::new(charter, agent.host_limits.charter_bytes).expect("output does not change ownership");
    Ok(start)
}

fn fit_output(model: &mut smith_domain_run::charter::Llm, endpoints: &[jig_domain_link::EndpointBound]) {
    for endpoint in endpoints {
        if endpoint.endpoint == model.endpoint.0 {
            model.output = model.output.min(endpoint.output);
            break;
        }
    }
}

/// Translate a model record with the very same endpoints as `decode`.
#[must_use]
pub(crate) fn model_decoded(
    agent: Token,
    call: Token,
    model: &[u8],
    bytes: &[u8],
    settings: &crate::settings::Agent,
) -> temper_worker_domain::Event {
    let reply = route::decode_model(model, bytes, &settings.endpoints);
    temper_worker_domain::Event::ModelDecoded { agent, call, reply }
}

/// Resolve call names beside a decoded start; the worker domain keeps only bounded names.
#[must_use]
pub fn decoded(
    owner: Token,
    run: Token,
    source: hub::Start,
    agent: &crate::settings::Agent,
) -> temper_worker_domain::Event {
    let start = decode(run, source, agent);
    let endpoints = match &start {
        Ok(start) => {
            let charter = start.charter.value();
            let count = u32::try_from(charter.models.len())
                .expect("decoded charter models")
                .checked_add(1)
                .expect("main and sub-agent models");
            let mut names = List::with_capacity(count);
            for index in 0..count {
                let llm = charter.model(index).expect("charter model index");
                let name = agent.endpoints.name_for(llm.endpoint.0).expect("decoder resolved the configured endpoint");
                names.push(Box::from(name)).expect("one endpoint per charter LLM");
            }
            names.into_boxed()
        }
        Err(_) => Box::new([]),
    };
    temper_worker_domain::Event::Decoded { agent: owner, start, endpoints }
}

#[must_use]
pub fn process(event: smith_host_protocol::ProcessEvent) -> Option<temper_worker_domain::Event> {
    match route::process(event)? {
        route::Processed::Live { agent, piece } => Some(temper_worker_domain::Event::Live { agent, piece }),
        route::Processed::Process(event) => Some(temper_worker_domain::Event::Process(event)),
    }
}

/// Workspace items named by the assignment, decoded before entering the root.
pub fn items(
    assignment: &hub::Assignment,
    parts: &[jig_protocol_worker_wire::Part],
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Result<translate::Assigned, temper_worker_domain::wire::ItemsRefusal> {
    let Some(workspace) = &assignment.assignment.workspace else {
        return Ok(translate::workspace(None));
    };
    let bytes = part(workspace.items, parts).ok_or(temper_worker_domain::wire::ItemsRefusal::Invalid)?;
    let mut reader = Reader::new(bytes);
    if let Some(version) = reader.u16()
        && version != temper_protocol_worker_wire::wire::VERSION
    {
        return Err(temper_worker_domain::wire::ItemsRefusal::Version(hub::Mismatch {
            wire: Box::from(temper_protocol_worker_wire::wire::FAMILY.as_bytes()),
            version,
            worker_version: temper_protocol_worker_wire::wire::VERSION,
        }));
    }
    let mut reader = Reader::new(bytes);
    let items = temper_protocol_worker_wire::v1::Items::decode(limits, &mut reader)
        .or(Err(temper_worker_domain::wire::ItemsRefusal::Invalid))?;
    if !reader.is_empty() {
        return Err(temper_worker_domain::wire::ItemsRefusal::Invalid);
    }
    let confined = items.confined;
    Ok(translate::items_to_domain(items, confined))
}
/// The hello names the most recent bases within the wire's list bound (protocol/channel.md, 2).
pub(crate) fn hello_bases(kept: Box<[temper_worker_domain::checkout::bases::Kept]>) -> Box<[u8]> {
    use temper_protocol_worker_wire::v1::{Base, Bases, CEILINGS};
    let mut bases = List::with_capacity(CEILINGS.bases_bases);
    for base in kept.into_iter().take(skein_lib::usize_of(CEILINGS.bases_bases)) {
        bases.push(Base { remote: base.remote, head: base.head.raw() }).expect("one row per advertised base");
    }
    Bases { bases }.encode(&CEILINGS).expect("kept bases fit the worker wire")
}

/// A job's workspace uses the run's items family (temper/docs/design/domain/worker/jobs.md).
pub fn job_items(
    job: &hub::JobAssignment,
    parts: &[jig_protocol_worker_wire::Part],
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Result<temper_worker_domain::wire::Workspace, temper_worker_domain::wire::Undecodable> {
    let Some(workspace) = &job.workspace else {
        return Ok(translate::workspace(None));
    };
    let bytes = part(workspace.items, parts).ok_or(temper_worker_domain::wire::Undecodable)?;
    let items = temper_protocol_worker_wire::v1::Items::decode(limits, &mut Reader::new(bytes))
        .or(Err(temper_worker_domain::wire::Undecodable))?;
    Ok(translate::items_to_domain(items, false))
}
/// Encode the worker's definite publication receipt.
#[must_use]
pub fn publication(publication: temper_worker_domain::wire::Publication) -> Box<[u8]> {
    use temper_protocol_worker_wire::{encode_publish_ways_result, v1};
    use temper_worker_domain::wire::Publication;
    let outcome = match publication {
        Publication::Pushed { commit } => v1::Publication::Pushed(v1::Commit { commit }),
        Publication::Exists => v1::Publication::Exists,
    };
    encode_publish_ways_result(&v1::PublishWaysResult { outcome })
}

/// Decode the job's spec at the protocol boundary (temper/docs/design/protocol/tooling.md, 2).
pub fn job_spec(
    kind: jig_domain_link::JobKind,
    bytes: &[u8],
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Result<temper_worker_domain::wire::JobSpec, temper_worker_domain::wire::Undecodable> {
    use temper_protocol_worker_wire as payload;
    use temper_worker_domain::{tooling, wire};
    let writes = kind == tooling::WRITE_KIND || kind == tooling::PUBLISH_WAYS_KIND;
    if writes && skein_lib::len_u64(bytes.len()) > u64::from(payload::WRITE_SPEC_BYTES) {
        return Err(wire::Undecodable);
    }
    let trial = kind == tooling::TRIAL_KIND;
    let land = kind == tooling::LAND_KIND;
    let warm = kind == jig_domain_link::JobKind(tooling::WARM_KIND);
    if (trial && skein_lib::len_u64(bytes.len()) > u64::from(payload::TRIAL_SPEC_BYTES))
        || (land && skein_lib::len_u64(bytes.len()) > u64::from(payload::LAND_SPEC_BYTES))
        || (warm && skein_lib::len_u64(bytes.len()) > u64::from(payload::WARM_SPEC_BYTES))
    {
        return Err(wire::Undecodable);
    }
    let mut reader = Reader::new(bytes);
    let spec = payload::v1::JobSpec::decode(limits, &mut reader).or(Err(wire::Undecodable))?;
    if (trial || warm) && !reader.is_empty() {
        return Err(wire::Undecodable);
    }
    let request = if land { Some(payload::decode_land_request(&spec, limits).ok_or(wire::Undecodable)?) } else { None };
    let mut spec = translate::job_spec_to_domain(spec);
    if kind == tooling::FINISH_KIND {
        let mut reader = Reader::new(&spec.request);
        let ask = payload::v1::FinishRequest::decode(limits, &mut reader).or(Err(wire::Undecodable))?;
        if !reader.is_empty() {
            return Err(wire::Undecodable);
        }
        spec.finish = Some(wire::FinishRequest { hook: ask.hook, push: ask.push });
    } else if trial {
        let mut reader = Reader::new(&spec.request);
        let request = payload::v1::TrialRequest::decode(limits, &mut reader).or(Err(wire::Undecodable))?;
        if !reader.is_empty() {
            return Err(wire::Undecodable);
        }
        spec.trial = Some(Box::new(translate::trial_request_to_domain(request)));
        spec.request = Box::new([]);
    } else if warm {
        let mut reader = Reader::new(&spec.request);
        let request = payload::v1::WarmRequest::decode(limits, &mut reader).or(Err(wire::Undecodable))?;
        if !reader.is_empty() {
            return Err(wire::Undecodable);
        }
        spec.warm = Some(Box::new(wire::WarmRequest {
            repository: request.repository,
            branch: request.branch,
            head: request.head,
        }));
        spec.request = Box::new([]);
    } else if let Some(request) = request {
        spec.land = Some(Box::new(land_request(request)));
        spec.request = Box::new([]);
    } else if writes {
        let request = payload::decode_write_request(&spec.request).ok_or(wire::Undecodable)?;
        let mut files = List::with_capacity(request.files.len());
        for file in request.files.into_boxed() {
            files
                .push(temper_worker_domain::checkout::write::File { path: file.path, text: file.text })
                .expect("one file per request entry");
        }
        spec.write = Some(Box::new(temper_worker_domain::checkout::write::Request {
            message: request.message,
            files: files.into_boxed(),
        }));
        spec.request = Box::new([]);
    }
    Ok(spec)
}

#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
fn land_request(request: temper_protocol_worker_wire::v1::LandRequest) -> temper_worker_domain::wire::LandRequest {
    use temper_protocol_worker_wire::v1;
    use temper_worker_domain::{
        checkout::{CandidateMember, git::Commit},
        wire,
    };
    let land = match request.land {
        v1::Land::Member(member) => wire::Land::Member {
            member: CandidateMember {
                number: member.change,
                head: Commit::new(member.head),
                message: member.message,
                squash_message: member.squash,
                squash: member.combine == v1::LandCombine::Squash,
                head_trailers: member.head_trailers,
            },
            upstream: if let Some(upstream) = member.upstream { Some(Commit::new(upstream)) } else { None },
        },
        v1::Land::Commit(commit) => wire::Land::Commit { commit: Commit::new(commit.commit) },
    };
    wire::LandRequest { branch: request.branch, tip: Commit::new(request.tip), land }
}

/// Encode a kind-10 answer, keeping as many whole conflict paths as fit.
#[must_use]
pub fn land_answer(
    answer: temper_worker_domain::wire::LandAnswer,
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Option<Box<[u8]>> {
    use temper_protocol_worker_wire::{LAND_RESULT_BYTES, v1};
    use temper_worker_domain::wire::LandAnswer;
    let bound = skein_lib::usize_of(LAND_RESULT_BYTES);
    let record = match answer {
        LandAnswer::Landed { commit } => v1::LandAnswer::Landed(v1::Commit { commit }),
        LandAnswer::Conflict { files } => v1::LandAnswer::Conflict(whole_paths(files, limits, bound)?),
        LandAnswer::Stale { tip } => v1::LandAnswer::Stale(v1::LandStale { tip }),
    };
    let bytes = record.encode(limits).ok()?;
    if bytes.len() <= bound { Some(bytes) } else { None }
}

/// Encode a kind-9 result within its declaration.
#[must_use]
pub fn trial_result(
    result: &temper_worker_domain::wire::TrialResult,
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Option<Box<[u8]>> {
    let bytes = translate::trial_result_to_record(result).encode(limits).ok()?;
    if skein_lib::len_u64(bytes.len()) > u64::from(temper_protocol_worker_wire::TRIAL_RESULT_BYTES) {
        return None;
    }
    Some(bytes)
}

/// Encode a kind-11 result within its declaration.
#[must_use]
pub fn warm_result(
    end: temper_worker_domain::wire::WarmEnd,
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Option<Box<[u8]>> {
    use temper_protocol_worker_wire::{WARM_RESULT_BYTES, v1};
    use temper_worker_domain::wire::WarmEnd;
    let end = match end {
        WarmEnd::Warmed { head } => v1::WarmEnd::Warmed(v1::WarmedHead { head }),
        WarmEnd::NoHook => v1::WarmEnd::NoHook,
    };
    let bytes = v1::WarmResult { end }.encode(limits).ok()?;
    if skein_lib::len_u64(bytes.len()) > u64::from(WARM_RESULT_BYTES) {
        return None;
    }
    Some(bytes)
}

/// Encode a finish answer within its declaration, keeping whole changed paths.
#[must_use]
pub fn finish_answer(
    answer: temper_worker_domain::wire::FinishAnswer,
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Option<Box<[u8]>> {
    use temper_protocol_worker_wire::v1;
    use temper_worker_domain::wire::FinishAnswer;
    let bound = usize::try_from(crate::worker_settings::FINISH_RESULT_BYTES).ok()?;
    let record = match answer {
        FinishAnswer::Passed { commit } => v1::FinishAnswer::Passed(v1::Pushed { commit }),
        FinishAnswer::Refused { output, cut } => {
            let start = output.len().saturating_sub(skein_lib::usize_of(limits.diagnostic_output));
            let output = v1::Diagnostic {
                output: output.get(start..)?.into(),
                cut: cut.saturating_add(u64::try_from(start).ok()?),
            };
            v1::FinishAnswer::Refused(output)
        }
        FinishAnswer::Changed { files } => v1::FinishAnswer::Changed(whole_paths(files, limits, bound)?),
        FinishAnswer::Stale => v1::FinishAnswer::Stale,
    };
    let bytes = record.encode(limits).ok()?;
    if bytes.len() <= bound { Some(bytes) } else { None }
}

fn whole_paths(
    files: Box<[Box<[u8]>]>,
    limits: &temper_protocol_worker_wire::v1::Limits,
    bound: usize,
) -> Option<temper_protocol_worker_wire::v1::Files> {
    // The answer tag and list count take five bytes; each path starts with its length.
    let mut left = bound.checked_sub(5)?;
    let mut fits = List::with_capacity(limits.files_files);
    for path in files {
        let size = path.len().checked_add(4)?;
        if size > left || fits.len() == fits.capacity() || path.len() > skein_lib::usize_of(limits.files_files_item) {
            break;
        }
        left = left.checked_sub(size)?;
        fits.push(path).expect("room for a whole path");
    }
    if fits.is_empty() { None } else { Some(temper_protocol_worker_wire::v1::Files { files: fits }) }
}

fn part(token: Token, parts: &[jig_protocol_worker_wire::Part]) -> Option<&[u8]> {
    for part in parts {
        if part.token == token {
            return Some(&part.bytes);
        }
    }
    None
}

/// An application's granted value, decoded and checked once before being kept.
#[must_use]
pub fn identity(
    value: &skein_lib::Secret,
    limits: &temper_protocol_worker_wire::v1::Limits,
) -> Option<crate::identities::Value> {
    let mut reader = Reader::new(value.expose());
    let identity = temper_protocol_worker_wire::v1::Identity::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    translate::value(&identity)
}

/// Parts only under tokens an answer names; refusals have no application parts.
#[must_use]
pub fn answer_parts(
    answer: &hub::RunAnswer,
    work: &temper_worker_domain::wire::Work,
    preparation: Option<&temper_worker_domain::wire::Preparation>,
) -> Box<[jig_protocol_worker_wire::Part]> {
    let (names, resource) = match &answer.ending {
        hub::Ending::Refused(_) => return Box::new([]),
        hub::Ending::Ended { work, .. } | hub::Ending::Parked { work } => (work, None),
        hub::Ending::Failed { failure, work, .. } => {
            let resource = match failure {
                hub::Failure::Unprepared(hub::Preparation::Permanent { resource }) => *resource,
                hub::Failure::Unprepared(hub::Preparation::Transient)
                | hub::Failure::Run(_)
                | hub::Failure::Agent(_)
                | hub::Failure::Cancelled(_) => None,
            };
            (work, resource)
        }
    };
    resource_parts(names, resource, work, preparation)
}

/// Encode a job's application parts under precisely the tokens its ending names.
#[must_use]
pub(crate) fn job_answer_parts(
    answer: &hub::JobEnding,
    work: &temper_worker_domain::wire::Work,
    preparation: Option<&temper_worker_domain::wire::Preparation>,
) -> Box<[jig_protocol_worker_wire::Part]> {
    let (names, resource) = match answer {
        hub::JobEnding::Refused(_) => return Box::new([]),
        hub::JobEnding::Finished { work, .. } => (work, None),
        hub::JobEnding::Failed { failure, work, .. } => (
            work,
            match failure {
                hub::JobFailure::Unprepared(hub::Preparation::Permanent { resource }) => *resource,
                hub::JobFailure::Unprepared(hub::Preparation::Transient)
                | hub::JobFailure::Failed
                | hub::JobFailure::Deadline
                | hub::JobFailure::Result
                | hub::JobFailure::Unstarted
                | hub::JobFailure::Undelivered(_)
                | hub::JobFailure::Cancelled(_) => None,
            },
        ),
    };
    resource_parts(names, resource, work, preparation)
}

fn resource_parts(
    names: &hub::Work,
    resource: Option<Token>,
    work: &temper_worker_domain::wire::Work,
    preparation: Option<&temper_worker_domain::wire::Preparation>,
) -> Box<[jig_protocol_worker_wire::Part]> {
    use jig_protocol_worker_wire::Part;
    use temper_protocol_worker_wire as payload;
    let mut parts = List::with_capacity(3);
    let (left, saved) = translate::work(work);
    if let Some(token) = names.left {
        parts.push(Part { token, bytes: payload::left(&left) }).expect("three parts");
    }
    if let Some(token) = names.saved
        && let Some(saved) = saved
    {
        parts.push(Part { token, bytes: payload::saved(&saved) }).expect("three parts");
    }
    if let Some(token) = resource
        && let Some(preparation) = preparation
        && let Some(preparation) = translate::preparation(preparation)
    {
        parts.push(Part { token, bytes: payload::preparation(&preparation) }).expect("three parts");
    }
    parts.into_boxed()
}

/// Fit a prepared start within the receiving run and admitted charter bounds.
/// Directories carry the resolved host paths that the agent will receive.
#[must_use]
pub fn fit_start(mut start: smith::Start, limits: &smith_domain_run::Limits, charter_bytes: u64) -> smith::Start {
    let workspace = if start.directories.is_empty() {
        None
    } else {
        let mut directories =
            List::with_capacity(u32::try_from(start.directories.len()).expect("admitted directories"));
        for directory in &start.directories {
            directories
                .push(smith_domain_run::Directory {
                    name: directory.name.clone(),
                    host: directory.host.clone(),
                    root: directory.root,
                    writable: directory.writable,
                    git: directory.git,
                    conflicts: directory.conflicts.clone(),
                    results: None,
                    hooks: directory.hooks.clone(),
                })
                .expect("one entry per prepared directory");
        }
        Some(smith_domain_run::Workspace { directories: directories.into_boxed() })
    };
    let mut charter = start.charter.into_value();
    temper_protocol_brief::fit_brief(&mut charter, workspace.as_ref(), limits);
    start.charter =
        smith::Charter::new(charter, charter_bytes).expect("fitted charter within the admitted ownership bound");
    start
}

/// The worker payload translations used by composition readers.
pub use crate::worker::translate;
