//! Compose a judged batch into the words and files of the keyed Save.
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

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::*;
    use crate::way_pages::batch::{draw, prepare, refusal};
    use crate::way_pages::copy::tests::{
        BUILD_WORDS, CHANGE, CHANGE_PATH, REVIEW_WORDS, boxed_files, charter_bases, facts, fixture, stock_change,
    };
    use crate::way_pages::project_ways;
    use core::fmt::Write as _;
    use jig_domain_core_vocabulary::people::Kind;
    use temper_engine_domain_boundary::WaysBatchRead;
    use temper_engine_step_kit::project_charters::{IMPLEMENTER, PROJECT};
    use temper_protocol_ways::batch_ways_toml;

    const REVIEWER: &[u8] = b".temper/charters/reviewer.md";
    const WAYS_TOML: &[u8] = b".temper/ways.toml";
    const ADD: &[u8] = b"Add .temper/ with your ways";
    const EDIT: &[u8] = b"Change how work runs";
    const PERSON: u64 = 7;
    const SPEC_BYTES: u32 = 1 << 20;

    type Files<'a> = &'a [(&'a [u8], &'a [u8])];
    /// The files the home keeps, the files submitted, then the title and each file written, whether its text is
    /// the stock's, or the refusal.
    type Case<'a> = (Files<'a>, Files<'a>, Result<(&'a [u8], Vec<(&'a [u8], bool)>), &'a [u8]>);

    fn compose_over(kept: Files<'_>, offer: &[u8], files: Files<'_>) -> (forge::Domain, Composed) {
        let (forge, _) = fixture(true, Some(kept));
        let batch = WaysBatchRead {
            project: PROJECT,
            offer: Box::new([offer.into()]),
            default: Some(offer.into()),
            files: boxed_files(files),
        };
        let composed = prepare(&forge, batch).expect("a read home").compose(&charter_bases());
        (forge, composed)
    }

    fn own<'a>(ways: &'a [u8], change: &'a [u8]) -> [(&'a [u8], &'a [u8]); 4] {
        [(WAYS_TOML, ways), (CHANGE_PATH, change), (IMPLEMENTER, BUILD_WORDS), (REVIEWER, REVIEW_WORDS)]
    }

    fn texts(faults: &[Box<[u8]>]) -> Vec<alloc::borrow::Cow<'_, str>> {
        faults.iter().map(|fault| String::from_utf8_lossy(fault)).collect()
    }

    #[test]
    fn a_save_writes_the_files_it_changes_under_words_that_name_them() {
        let stock = stock_change();
        let ways = batch_ways_toml(b"", &[CHANGE.into()], Some(CHANGE));
        let held = own(&ways, stock);
        let edited = [stock, b"\n# Project note\n".as_slice()].concat();
        let cases: [Case<'_>; 3] = [
            (&[], &[], Ok((ADD, vec![(IMPLEMENTER, true), (REVIEWER, true), (WAYS_TOML, false), (CHANGE_PATH, true)]))),
            (&held, &[(CHANGE_PATH, &edited)], Ok((EDIT, vec![(CHANGE_PATH, false)]))),
            (&held, &[], Err(b".temper/: the batch changes no file")),
        ];
        for (index, (kept, submitted, expected)) in cases.into_iter().enumerate() {
            let (forge, composed) = compose_over(kept, CHANGE, submitted);
            let commit = String::from_utf8(forge::commit_text(&composed.commit()).into_vec()).expect("hex commit");
            let drafted = draft(&forge, PROJECT, PERSON, &composed, SPEC_BYTES);
            match (expected, drafted) {
                (Ok((title, files)), Ok(drafted)) => {
                    let written = composed.written();
                    assert_eq!(
                        written.iter().map(|file| String::from_utf8_lossy(&file.path)).collect::<Vec<_>>(),
                        files.iter().map(|(path, _)| String::from_utf8_lossy(path)).collect::<Vec<_>>(),
                        "case {index}"
                    );
                    assert_eq!(drafted.title.as_ref(), title, "case {index}");
                    let mut said = format!(
                        "Written by temper from the ways person {PERSON} picked, over the last good .temper/ at {commit}.\n"
                    );
                    for (path, stock) in files {
                        write!(said, "\n- {}", String::from_utf8_lossy(path)).expect("a string takes words");
                        if stock {
                            said.push_str(" (the stock's text)");
                        }
                    }
                    assert_eq!(String::from_utf8_lossy(&drafted.words), said, "case {index}");
                }
                (Err(words), Err(refused)) => {
                    assert_eq!(
                        (texts(&refused.faults), refused.past),
                        (vec![String::from_utf8_lossy(words)], 0),
                        "case {index}"
                    );
                }
                (expected, drafted) => panic!("case {index}: expected {expected:?}, drafted {drafted:?}"),
            }
        }
    }

    #[test]
    fn a_refused_save_gives_the_faults_the_preview_draws() {
        let stock = stock_change();
        let ways = batch_ways_toml(b"", &[CHANGE.into()], Some(CHANGE));
        let held = own(&ways, stock);
        let submitted: [(&[u8], &[u8]); 2] = [(CHANGE_PATH, b"not TOML"), (b".temper/ci.toml", b"outside")];
        let (forge, composed) = compose_over(&held, CHANGE, &submitted);
        let (_, previewed) = compose_over(&held, CHANGE, &submitted);
        let refused = refusal(&forge, &composed).expect("the batch has faults");
        let facts = facts();
        let inputs = project_ways::inputs(&facts, &forge, PROJECT, Kind::Person, &[], None, None);
        let answer = draw(&forge, previewed, &inputs, &facts);
        let [way] = answer.ways.as_ref() else { panic!("one offered way: {answer:?}") };
        let [way_fault] = way.faults.as_ref() else { panic!("the offered way's fault: {:?}", way.faults) };
        let [batch_fault] = answer.faults.as_ref() else { panic!("the fault outside the way: {:?}", answer.faults) };
        assert_eq!(texts(&refused.faults), texts(&[way_fault.clone(), batch_fault.clone()]));
        assert_eq!(refused.past, answer.past);
        let drafted =
            draft(&forge, PROJECT, PERSON, &composed, SPEC_BYTES).expect_err("a refused batch writes nothing");
        assert_eq!(texts(&drafted.faults), texts(&refused.faults));
    }
}
