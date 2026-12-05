//! Compose a judged batch into the words and files of the keyed Save
//! (temper/docs/design/domain/forge/change/written.md, 4–4.1).
use super::{Composed, forge, refusal};
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_procedures::written;

#[derive(Debug)]
pub struct Draft {
    pub words: Box<[u8]>,
    pub title: Box<[u8]>,
    pub parameter: Box<[u8]>,
}

pub fn draft(
    forge: &forge::Domain,
    project: u32,
    person: u64,
    composed: &Composed,
    spec_bytes: u32,
) -> Result<Draft, forge::WaysRefusal> {
    if let Some(refusal) = refusal(forge, composed) {
        return Err(refusal);
    }
    let files = composed.written();
    if files.is_empty() {
        return Err(written::fault(b".temper/: the batch changes no file".as_slice().into()));
    }
    let title: &[u8] = if composed.first() { b"Add .temper/ with your ways" } else { b"Change how work runs" };
    let words = words(person, composed, &files);
    let home = forge.home(project).expect("composed over this project's home");
    let other = words.len().saturating_add(title.len()).saturating_add(home.landing.len());
    let member_room = u64::from(spec_bytes).saturating_sub(skein_lib::len_u64(other));
    let parameter = written::encode(title, files, member_room)?;
    Ok(Draft { words, title: title.into(), parameter })
}

fn words(person: u64, composed: &Composed, files: &[forge::DotTemperFile]) -> Box<[u8]> {
    use forge::routing::append;
    let mut words = List::uncapped();
    append(&mut words, b"Written by temper from the ways person ");
    append(&mut words, &forge::routing::decimal(person));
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
