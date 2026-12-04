//! Startup marks for a project's running names (jig/docs/design/protocol/configuration-engine.md, 1).
use crate::{Path, Problems, What, read};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{
    documents::summary::{AGENT_KIND_MARKS, AgentKindMark},
    people::is_name,
};
use skein_json::{Document, document::Kind};
use skein_lib::{List, Set};

/// Read the deployment's marks, preserving an explicit empty object.
pub fn agent_kind_marks(
    document: &Document,
    at: u32,
    path: &Path,
    problems: &mut Problems,
) -> Option<Box<[AgentKindMark]>> {
    match parse(document, at, path, problems) {
        Ok(marks) => marks,
        Err(what) => {
            problems.push(path.clone(), what);
            None
        }
    }
}

fn parse(
    document: &Document,
    at: u32,
    path: &Path,
    problems: &mut Problems,
) -> Result<Option<Box<[AgentKindMark]>>, What> {
    if document.token(at).ok_or(What::Kind)?.kind != Kind::ObjectStart {
        return Err(What::Kind);
    }
    let mut next = at.checked_add(1).ok_or(What::Bound)?;
    let mut marks = List::with_capacity(AGENT_KIND_MARKS);
    let mut seen = Set::with_capacity(AGENT_KIND_MARKS);
    let mut valid = true;
    for index in 0..=AGENT_KIND_MARKS {
        let token = document.token(next).ok_or(What::Kind)?;
        if token.kind == Kind::ObjectEnd {
            return Ok(if valid { Some(marks.into_boxed()) } else { None });
        }
        if index == AGENT_KIND_MARKS {
            return Err(What::Bound);
        }
        if token.kind != Kind::Key {
            return Err(What::Kind);
        }
        let name = document.text(token).ok_or(What::Kind)?;
        let at = next.checked_add(1).ok_or(What::Bound)?;
        next = read::after(document, at)?;
        let mark = if !is_name(name) || name == b"job" {
            Err(What::Form)
        } else if !seen.insert(name).expect("one key per map entry") {
            Err(What::Duplicate)
        } else {
            read_mark(document, at)
        };
        match mark {
            Ok(mark) => marks.push(AgentKindMark { name: Box::from(name), mark }).expect("bounded map entries"),
            Err(what) => {
                problems.push(path.member(name), what);
                valid = false;
            }
        }
    }
    unreachable!("the last iteration finds the end or refuses the count")
}

fn read_mark(document: &Document, at: u32) -> Result<u8, What> {
    let mark = read::integer(document, at, 5)?;
    if mark == 0 {
        return Err(What::Bound);
    }
    Ok(u8::try_from(mark).expect("mark at most five"))
}
