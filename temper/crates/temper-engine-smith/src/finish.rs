//! Concrete Smith turn and terminal metadata become the root's opaque turn
//! and typed task ending (jig's domain/engine/executors-transcripts.md, 1, and domain/engine/executors.md, 4; jig's
//! domain/tasks/lifecycle.md, 7). The boundary caller supplies encoded turn bytes and
//! the worker's settled pushed resource evidence; this crate does not encode
//! history or inspect git.

use alloc::boxed::Box;
use jig_domain_core::tasks;
use jig_domain_host as host;
use skein_lib::List;
use smith_domain as smith;
use smith_domain_run as run;

use crate::Problem;

/// Connector identity established by the worker's push and root's forge route.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChangeResource {
    pub connector: u16,
    pub kind: u16,
    pub resource: u64,
}

/// One root terminal body plus the Smith activation's cumulative charge.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Terminal {
    pub cumulative: u64,
    pub turns: u32,
    pub end: tasks::End,
    pub bound: Option<tasks::RunBound>,
    pub cut: tasks::CutDescriptions,
}

/// Translate a Smith turn envelope, keeping its concrete record opaque to
/// Temper. The protocol adapter supplies the bounded encoded bytes.
pub fn turn(request: smith::Request, transcript: Box<[u8]>) -> Result<host::Turn, Problem> {
    match request {
        smith::Request::Turn { number, read, spent, opens_window, .. } => Ok(host::Turn {
            opens_window,
            // The hub attaches the refusals it keeps (jig's `domain/hosts/hub.md`, 4).
            refused: Box::new([]),
            turn: number,
            spent: spent.units,
            read,
            body: transcript,
        }),
        smith::Request::Part { .. }
        | smith::Request::Waiting { .. }
        | smith::Request::HostCall { .. }
        | smith::Request::WithdrawHost { .. }
        | smith::Request::Admitted { .. }
        | smith::Request::Answer { .. }
        | smith::Request::MessageRefused { .. }
        | smith::Request::Long { .. }
        | smith::Request::LongDone { .. }
        | smith::Request::Background { .. }
        | smith::Request::BackgroundEnded { .. }
        | smith::Request::Save { .. }
        | smith::Request::Deliver { .. }
        | smith::Request::Unauthorized { .. }
        | smith::Request::Usage { .. }
        | smith::Request::Limited { .. }
        | smith::Request::Refused { .. }
        | smith::Request::Lower(..) => Err(Problem::Type(b"request")),
    }
}

fn terminal(cumulative: u64, turns: u32, end: tasks::End) -> Terminal {
    Terminal { cumulative, turns, end, bound: None, cut: Box::new([]) }
}

/// Translate Smith's terminal after its turns. A successful change also
/// needs the resource the worker and forge route settled, not a guess from
/// the LLM's fields.
pub fn result(answer: run::Answer, change: Option<ChangeResource>) -> Result<Terminal, Problem> {
    match answer {
        run::Answer::Parked { spent, turns, .. } => Ok(terminal(spent.units, turns, tasks::End::Parked)),
        run::Answer::Refused(refusal) => match refusal {
            run::Refusal::Busy => Ok(terminal(0, 0, tasks::End::Refused)),
            run::Refusal::Invalid(_) => Ok(terminal(0, 0, tasks::End::Failed(tasks::Class::Permanent))),
        },
        run::Answer::Failed { failure, spent, turns } => {
            let class = match failure {
                run::RunFailure::Transcript(_) | run::RunFailure::Stale => tasks::Class::Transient,
                run::RunFailure::Model(_) | run::RunFailure::Budget { .. } | run::RunFailure::Policy(_) => {
                    tasks::Class::Run
                }
                run::RunFailure::Cancelled => tasks::Class::Agent,
            };
            Ok(terminal(spent.units, turns, tasks::End::Failed(class)))
        }
        run::Answer::Accepted { outcome, spent, turns } => {
            let result = match outcome {
                run::outcome::Declared::Report(report) => {
                    tasks::TaskResult::Report { raised: Box::new([]), words: report.text }
                }
                run::outcome::Declared::Failure(failure) => tasks::TaskResult::Failure { reason: failure.reason },
                run::outcome::Declared::Verdict(verdict) if verdict.name.as_ref() == b"no_change" => {
                    if !verdict.items.is_empty() || !verdict.fields.is_empty() || change.is_some() {
                        return Err(Problem::Type(b"no_change"));
                    }
                    tasks::TaskResult::NoChange { raised: Box::new([]), words: verdict.text }
                }
                run::outcome::Declared::Verdict(verdict) => {
                    if change.is_some() {
                        return Err(Problem::Type(b"verdict"));
                    }
                    if !verdict.items.is_empty() {
                        return Err(Problem::Type(b"items"));
                    }
                    let Ok(code) = u32::try_from(crate::decimal(&verdict.name, b"name")?) else {
                        return Err(Problem::Range(b"name"));
                    };
                    let Ok(count) = u32::try_from(verdict.fields.len()) else { return Err(Problem::TooLarge) };
                    let mut fields = List::with_capacity(count);
                    for field in verdict.fields {
                        let Ok(()) = fields.push(tasks::ResultField { name: field.name, value: field.value }) else {
                            return Err(Problem::TooLarge);
                        };
                    }
                    tasks::TaskResult::Verdict {
                        raised: Box::new([]),
                        code,
                        fields: fields.into_boxed(),
                        words: verdict.text,
                    }
                }
                run::outcome::Declared::Change(declared) => change_result(declared, change)?,
            };
            Ok(terminal(spent.units, turns, tasks::End::Finished { result, cancel_delegates: false }))
        }
    }
}

fn change_result(declared: run::outcome::Change, change: Option<ChangeResource>) -> Result<tasks::TaskResult, Problem> {
    let resource = change.ok_or(Problem::Missing(b"resource"))?;
    let mut title = None;
    let mut words = None;
    for field in declared.fields {
        match field.name.as_ref() {
            b"body" => words = Some(field.value),
            b"title" => title = Some(field.value),
            _ => return Err(Problem::Type(b"fields")),
        }
    }
    Ok(tasks::TaskResult::Change {
        raised: Box::new([]),
        connector: resource.connector,
        kind: resource.kind,
        resource: resource.resource,
        title: tasks::ChangeTitle::new(title.ok_or(Problem::Missing(b"title"))?),
        words: words.ok_or(Problem::Missing(b"body"))?,
    })
}
