//! Refused role-file acts, told to the project's owners (temper/docs/design/domain/forge/role-files.md, 9).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use skein_ui::phrases::Hole;
use temper_client_domain::forge::approvals::{RoleFileAct, RoleFileNeed};

#[must_use]
pub fn line(w: &Words, row: &RoleFileNeed) -> Box<[u8]> {
    let form = match row.act {
        RoleFileAct::Start => Word::RoleFileDidNotStart,
        RoleFileAct::Change => Word::RoleFileDidNotChange,
        RoleFileAct::End => Word::RoleFileDidNotEnd,
    };
    let commit = row.commit.get(..12).unwrap_or(&row.commit);
    let words = row.words.trim_ascii();
    let why = words.strip_suffix(b".").unwrap_or(words);
    w.say(form, &[Hole::Name(row.path.clone()), Hole::Name(commit.into()), Hole::Name(why.into())])
}
