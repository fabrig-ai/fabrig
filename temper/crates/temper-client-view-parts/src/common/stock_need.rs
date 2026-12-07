//! The stock's words, shared by How work runs and Needs you (temper/docs/design/domain/forge/temper-dir-stock.md, 4).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use skein_ui::phrases::Hole;
use temper_client_domain::Domain;

#[must_use]
pub fn name(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    match super::project_name(root.pages().me(root.client()), project) {
        Some(name) => name,
        None => w.say(Word::StockProject, &[Hole::Number(u64::from(project))]),
    }
}

#[must_use]
pub fn line(w: &Words, project: &[u8], commit: Option<&[u8]>, fault: &[u8]) -> Box<[u8]> {
    let at = if let Some(commit) = commit {
        w.say(Word::StockAt, &[Hole::Name(commit.get(..12).unwrap_or(commit).into())])
    } else {
        Box::default()
    };
    w.say(
        Word::StockLine,
        &[Hole::Name(project.into()), Hole::Name(at), Hole::Name(fault.into()), Hole::Name(project.into())],
    )
}

#[must_use]
pub fn question(w: &Words, project: &[u8]) -> Box<[u8]> {
    w.say(Word::StockNeedQuestion, &[Hole::Name(project.into())])
}
