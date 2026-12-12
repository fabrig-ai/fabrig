//! Whole-line answers for `read_ci what=tests` (temper/docs/design/domain/after-landing.md, 9).
use super::{HostAnswer, Problem, Text, forge_error};
use alloc::boxed::Box;
use skein_forge::api::Error;
use skein_lib::{Decimal, List, Writer};
use temper_engine_domain_forge::test_results::{Answer, ArtifactRefusal, Entry, Evidence, Results, TestObservation};

const CUT: &[u8] = b"Its artifact was cut at the read's bound: a test past the cut is not observed.";
const OMITTED: &[u8] = b" more lines not shown.";

pub(super) fn render(answer: &Answer, cap: usize) -> HostAnswer {
    let mut lines = List::uncapped();
    let error = match answer {
        Answer::IdTooLong { limit } => {
            let digits = Decimal::of(u64::from(*limit));
            lines
                .push(line(&[
                    b"Invalid host call: tests is out of range; each id is at most ",
                    digits.as_bytes(),
                    b" bytes.",
                ]))
                .expect("one refusal line");
            true
        }
        Answer::NoLanding(commit) => {
            let commit = temper_engine_domain::commit_text(commit);
            lines
                .push(line(&[b"The landing log holds no landing at ", &commit, b": no tier's outcome is kept for it."]))
                .expect("one absence line");
            false
        }
        Answer::Results(results) => {
            results_lines(results, &mut lines);
            false
        }
    };
    HostAnswer::new(fit(lines.as_slice(), cap), error).expect("bounded UTF-8 test outcomes")
}

fn results_lines(results: &Results, lines: &mut List<Option<Box<[u8]>>>) {
    for entry in &results.entries {
        lines.push(heading(entry).ok()).expect("one heading per tier");
        let observed = if let Evidence::Artifact(artifact) = &entry.evidence
            && let Some(Ok(enumeration)) = &artifact.observed
        {
            Some(enumeration)
        } else {
            None
        };
        for (at, id) in results.tests.iter().enumerate() {
            let observation = match observed {
                Some(enumeration) => *enumeration.tests.get(at).expect("one observation per id"),
                None => TestObservation::NotListed,
            };
            let prefix: &[u8] = match observation {
                TestObservation::Passed => b"passed: ",
                TestObservation::Failed => b"failed: ",
                TestObservation::Skipped => b"skipped: ",
                TestObservation::NotListed => b"not observed: ",
            };
            lines.push(line(&[prefix, id])).expect("one line per requested id");
        }
        if let Some(enumeration) = observed
            && !enumeration.complete
        {
            lines.push(Some(Box::from(CUT))).expect("one cut line per tier");
        }
    }
}

fn heading(entry: &Entry) -> Result<Box<[u8]>, Problem> {
    let mut text = Text::new();
    metadata(&mut text, &entry.tier)?;
    match &entry.evidence {
        Evidence::Artifact(artifact) => {
            let run = &artifact.whole.run;
            match artifact.observed.as_ref().expect("every artifact read has answered") {
                Ok(_) => {
                    text.add(b" run ")?;
                    text.number(artifact.run)?;
                    text.add(b", its whole run: forge run ")?;
                    text.number(run.number)?;
                    text.add(b" ")?;
                    metadata(&mut text, &run.url)?;
                    text.add(b", run id ")?;
                    text.number(run.id)?;
                    text.add(b", at ")?;
                    text.commit(&artifact.whole.commit)?;
                    text.add(b", artifact ")?;
                    metadata(&mut text, &artifact.name)?;
                    text.add(b":")?;
                }
                Err(refusal) => {
                    text.add(b": no observed result: ")?;
                    if *refusal == ArtifactRefusal::Forge(Error::Missing) {
                        text.add(b"the forge no longer has artifact ")?;
                        metadata(&mut text, &artifact.name)?;
                        text.add(b" of forge run ")?;
                        text.number(run.number)?;
                        text.add(b", or never had it.")?;
                    } else {
                        text.add(b"artifact ")?;
                        metadata(&mut text, &artifact.name)?;
                        match refusal {
                            ArtifactRefusal::NotJunit => text.add(b" is no JUnit report temper reads.")?,
                            ArtifactRefusal::Forge(error) => {
                                text.add(b" could not be read: ")?;
                                forge_error(&mut text, *error)?;
                                text.add(b".")?;
                            }
                        }
                    }
                }
            }
        }
        Evidence::Verifying | Evidence::NoWhole(_) | Evidence::NotConfigured | Evidence::NoJunit => {
            text.add(b": no observed result: ")?;
            match &entry.evidence {
                Evidence::Verifying => text.add(b"it has not judged this landing yet.")?,
                Evidence::NoWhole(run) => {
                    text.add(b"run ")?;
                    text.number(*run)?;
                    text.add(b" keeps no whole run.")?;
                }
                Evidence::NotConfigured => text.add(b"it is no longer configured.")?,
                Evidence::NoJunit => text.add(b"it names no JUnit results.")?,
                Evidence::Artifact(_) => unreachable!("artifact headings name their source"),
            }
        }
    }
    Ok(text.finish(false)?.into_parts().0)
}

fn metadata(text: &mut Text, words: &[u8]) -> Result<(), Problem> {
    let mut from = 0;
    for (at, byte) in words.iter().enumerate() {
        if *byte == b'\n' {
            text.add(words.get(from..at).expect("whole metadata segment"))?;
            text.add(b"\\x0a")?;
            from = at.checked_add(1).expect("within metadata");
        }
    }
    text.add(words.get(from..).expect("last metadata segment"))
}

fn line(parts: &[&[u8]]) -> Option<Box<[u8]>> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len())?;
    }
    if length > HostAnswer::CAPACITY {
        return None;
    }
    let mut line = Writer::new(length);
    for part in parts {
        line.put(part).expect("measured test result line");
    }
    Some(line.finish())
}

fn fit(lines: &[Option<Box<[u8]>>], cap: usize) -> Box<[u8]> {
    let mut size = 0_usize;
    let mut kept = 0_usize;
    let mut room_used = 0_usize;
    for n in 0..=lines.len() {
        let lost = lines.len().saturating_sub(n);
        let suffix = if lost == 0 {
            0
        } else {
            let digits = Decimal::of(skein_lib::len_u64(lost));
            usize::from(n != 0).saturating_add(digits.as_bytes().len()).saturating_add(OMITTED.len())
        };
        if size.saturating_add(suffix) <= cap {
            kept = n;
            room_used = size.saturating_add(suffix);
        }
        let Some(Some(line)) = lines.get(n) else { break };
        size = size.saturating_add(usize::from(n != 0)).saturating_add(line.len());
        if size > cap {
            break;
        }
    }
    let mut out = Writer::new(room_used);
    if room_used != 0 {
        for (at, line) in lines.iter().take(kept).enumerate() {
            if at != 0 {
                out.put(b"\n").expect("measured separator");
            }
            out.put(line.as_deref().expect("only whole lines fit")).expect("measured line");
        }
        if kept < lines.len() {
            if kept != 0 {
                out.put(b"\n").expect("measured separator");
            }
            let lost = Decimal::of(skein_lib::len_u64(lines.len().saturating_sub(kept)));
            out.put(lost.as_bytes()).expect("measured omitted count");
            out.put(OMITTED).expect("measured omitted line");
        }
    }
    out.finish()
}
