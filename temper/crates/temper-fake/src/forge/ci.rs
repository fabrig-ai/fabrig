//! Commit checks and their pace (temper/docs/design/protocol/setup/playground.md, 9).
use alloc::boxed::Box;
use jig_protocol_config::{Path, read::Object};
use skein_fake_forge_domain::api;
use skein_json::Document;
use skein_lib::{Duration, List, bytes};
use temper_forge_setup::name::relative;

use super::{CONTEXT, FILES, limits};
use crate::{Refusal, read};

pub(super) type Pace = (Duration, Duration);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ci {
    File {
        path: Box<[u8]>,
        green: Box<[u8]>,
    },
    Declared {
        path: Box<[u8]>,
    },
    Sequence {
        contexts: Box<[Box<[u8]>]>,
        jobs: Box<[Option<(Duration, Duration)>]>,
        cues: Box<[api::ContextCue]>,
        head_pace: Box<[api::HeadPace]>,
    },
}

pub(super) fn pace(o: &mut Object, d: &Document, p: &Path) -> Result<Pace, Refusal> {
    Ok(read::pace_range(o, d, b"ci_ms", p)?.unwrap_or((Duration::ZERO, Duration::ZERO)))
}

pub(super) fn decode(d: &Document, at: u32, p: &Path, seed_tree: bool) -> Result<Option<Ci>, Refusal> {
    if read::is_null(d, at) {
        return Ok(None);
    }
    let mut o = read::object(d, at, p)?;
    if let Some(at) = o.member(d, b"jobs") {
        let rules = o.member(d, b"head_pace");
        read::finish(o, d, p)?;
        return Ok(Some(sequence(d, at, rules, p)?));
    }
    Ok(Some(single(d, o, p, seed_tree)?))
}

// A dispatched workflow takes a cue, not a commit-check sequence.
pub(super) fn workflow_cue(d: &Document, at: u32, p: &Path) -> Result<Option<api::Cue>, Refusal> {
    if read::is_null(d, at) {
        return Ok(None);
    }
    let ci = single(d, read::object(d, at, p)?, p, false)?;
    Ok(checks(Some(&ci)).cue)
}

fn single(d: &Document, mut o: Object, p: &Path, seed_tree: bool) -> Result<Ci, Refusal> {
    let bounds = limits().limits;
    if let Some(at) = o.member(d, b"declared") {
        let field = p.member(b"declared");
        let path = read::text(d, at, bounds.name_bytes, &field)?;
        read::finish(o, d, p)?;
        check_cue_path(&path, &field)?;
        return Ok(Ci::Declared { path });
    }
    let path_at = o.member(d, b"path");
    let green_at = o.member(d, b"green");
    read::finish(o, d, p)?;
    let path_at = path_at.ok_or(read::why(&p.member(b"path"), b"missing"))?;
    let green_at = green_at.ok_or(read::why(&p.member(b"green"), b"missing"))?;
    let path = read::text(d, path_at, bounds.name_bytes, &p.member(b"path"))?;
    let green = read::text(d, green_at, bounds.content_bytes, &p.member(b"green"))?;
    if !relative(&path) {
        return Err(read::why(&p.member(b"path"), b"expected a relative file path with no . or .. component"));
    }
    for (seed, _) in FILES {
        if seed_tree && path.as_ref() == seed {
            return Err(read::why(&p.member(b"path"), b"must not name a seed file"));
        }
    }
    read::nonempty(&green, &p.member(b"green"))?;
    Ok(Ci::File { path, green })
}

fn sequence(d: &Document, at: u32, rules: Option<u32>, p: &Path) -> Result<Ci, Refusal> {
    let bounds = limits().limits;
    let jobs_path = p.member(b"jobs");
    let items = read::bounded_list(d, at, 1, bounds.contexts, &jobs_path)?;
    let mut contexts = List::with_capacity(items.len());
    let mut jobs = List::with_capacity(items.len());
    let mut cues = List::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(&jobs_path, i);
        let mut o = read::object(d, *at, &p)?;
        let context = read::field(&mut o, d, b"context", bounds.name_bytes, &p)?;
        let field = p.member(b"context");
        read::nonempty(&context, &field)?;
        if contexts.as_slice().contains(&context) {
            return Err(read::why(&field, b"must be unique"));
        }
        let job = read::pace_range(&mut o, d, b"ci_ms", &p)?;
        if let Some(at) = o.member(d, b"declared") {
            let field = p.member(b"declared");
            let path = read::text(d, at, bounds.name_bytes, &field)?;
            check_cue_path(&path, &field)?;
            cues.push(api::ContextCue { context: context.clone(), cue: api::Cue::Declared { path } })
                .expect("one cue per job at most");
        }
        read::finish(o, d, &p)?;
        contexts.push(context).expect("bounded jobs");
        jobs.push(job).expect("one pace per job");
    }
    let head_pace = match rules {
        Some(at) => head_pace(d, at, &p.member(b"head_pace"))?,
        None => Box::new([]),
    };
    Ok(Ci::Sequence { contexts: contexts.into_boxed(), jobs: jobs.into_boxed(), cues: cues.into_boxed(), head_pace })
}

fn head_pace(d: &Document, at: u32, p: &Path) -> Result<Box<[api::HeadPace]>, Refusal> {
    let items = read::bounded_list(d, at, 0, api::HEAD_PACES, p)?;
    let mut rules = List::<api::HeadPace>::with_capacity(items.len());
    for (i, at) in items.iter().enumerate() {
        let p = read::index(p, i);
        let mut o = read::object(d, *at, &p)?;
        let path = read::field(&mut o, d, b"path", limits().limits.name_bytes, &p)?;
        let field = p.member(b"path");
        check_cue_path(&path, &field)?;
        for rule in &rules {
            if rule.path == path {
                return Err(read::why(&field, b"must be unique"));
            }
        }
        let (min, max) = read::pace_range(&mut o, d, b"ci_ms", &p)?.ok_or(read::why(&p.member(b"pace"), b"missing"))?;
        read::finish(o, d, &p)?;
        rules.push(api::HeadPace { path, min, max }).expect("bounded head pace rules");
    }
    Ok(rules.into_boxed())
}

pub(super) fn check_cue_path(path: &[u8], p: &Path) -> Result<(), Refusal> {
    if !relative(path) {
        return Err(read::why(p, b"expected a relative file path with no empty, . or .. component"));
    }
    Ok(())
}

#[must_use]
pub fn checks(ci: Option<&Ci>) -> api::Checks {
    checks_paced(ci, 0)
}

/// The same CI with a fixed default verdict latency (temper/docs/design/protocol/setup/playground.md, 9).
#[must_use]
pub fn checks_paced(ci: Option<&Ci>, ci_ms: u32) -> api::Checks {
    let latency = Duration::from_millis(u64::from(ci_ms));
    checks_with(ci, (latency, latency))
}

pub(super) fn checks_with(ci: Option<&Ci>, (latency_min, latency_max): Pace) -> api::Checks {
    let mut checks = api::Checks {
        sequence: None,
        head_pace: Box::new([]),
        cues: Box::new([]),
        contexts: Box::new([]),
        latency_min,
        latency_max,
        silent: 0,
        passes: 1000,
        reruns: 0,
        cue: None,
    };
    checks.cue = match ci {
        Some(Ci::File { path, green }) => Some(api::Cue::File { path: path.clone(), green: green.clone() }),
        Some(Ci::Declared { path }) => Some(api::Cue::Declared { path: path.clone() }),
        Some(Ci::Sequence { contexts, jobs, cues, head_pace }) => {
            checks.contexts.clone_from(contexts);
            checks.sequence = Some(jobs.clone());
            checks.cues.clone_from(cues);
            checks.head_pace.clone_from(head_pace);
            return checks;
        }
        None => None,
    };
    checks.contexts = Box::new([bytes::copy_of(CONTEXT)]);
    checks
}
