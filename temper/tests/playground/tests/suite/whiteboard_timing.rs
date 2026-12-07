//! Arrival latency at 1× (temper/docs/design/playground.md, 9).
use super::{BOUND, WHITEBOARD, send_followup};
use skein_fake_person::Find;
use skein_lib::{Time, Wall};
use skein_ui::{Act, Role};
use skein_ui_web::bridge;
use std::{cell::RefCell, collections::BTreeMap};
use temper_client_walk_world::{
    facts,
    web::{Failed, Page},
};
use temper_playground::{
    programs::Harness,
    timing::{self, Mark},
};

#[expect(clippy::disallowed_types, reason = "native elapsed time is sampled by this ignored diagnostic alone")]
use std::time::Instant;

struct Sample {
    #[expect(clippy::disallowed_types, reason = "the diagnostic keeps host time apart from simulated time")]
    since: Instant,
    start: Time,
    last: Time,
    stamps: BTreeMap<String, (std::time::Duration, skein_lib::Duration)>,
}
thread_local! { static SAMPLE: RefCell<Option<Sample>> = const { RefCell::new(None) }; }

fn stamp(name: String, now: Option<Time>) {
    SAMPLE.with_borrow_mut(|sample| {
        let Some(sample) = sample else { return };
        if let Some(now) = now {
            sample.last = now;
        }
        sample
            .stamps
            .entry(name)
            .or_insert_with(|| (sample.since.elapsed(), sample.last.saturating_since(sample.start)));
    });
}

fn mark(mark: Mark, now: Option<Time>) {
    if matches!(mark, Mark::Admitted | Mark::Open | Mark::Running)
        && !SAMPLE.with_borrow(|sample| sample.as_ref().is_some_and(|s| s.stamps.contains_key("LaidEnd")))
    {
        return;
    }
    stamp(format!("{mark:?}"), now);
}

#[expect(clippy::disallowed_types, reason = "only the native timing diagnostic reads the host clock")]
fn measure<H: Harness>(page: &mut Page<H>) -> Result<(), Failed> {
    let try_it = page.wait(&Find::exactly_named(Role::Button, b"Try the playground"), Some(&Act::Press), BOUND)?;
    SAMPLE.replace(Some(Sample {
        since: Instant::now(),
        start: page.now(),
        last: page.now(),
        stamps: BTreeMap::new(),
    }));
    page.act(try_it, Act::Press)?;
    page.wait(&Find::text(b"Landed, last 24 h"), None, BOUND)?;
    stamp("Home".into(), Some(page.now()));
    send_followup(page)?;
    stamp("FollowupSent".into(), Some(page.now()));
    page.until(page.now().saturating_add(BOUND), |_| {
        Ok(SAMPLE.with_borrow(|s| s.as_ref().is_some_and(|s| s.stamps.contains_key("CloneEnded"))).then_some(()))
    })
}

fn report<H: Harness>(name: &str, page: Result<Page<H>, Failed>) {
    let result = page.and_then(|mut page| timing::observed(mark, || measure(&mut page)));
    eprintln!("Whiteboard laid, 1× seed 7 ({name}): {result:?}");
    if let Some(mut sample) = SAMPLE.take() {
        let mut stamps: Vec<_> = std::mem::take(&mut sample.stamps).into_iter().collect();
        stamps.sort_by_key(|(_, (elapsed, _))| *elapsed);
        for (name, (host, world)) in stamps {
            eprintln!("{name} | {host:?} host | {} ns simulated", world.as_nanos());
        }
    }
}

#[test]
#[ignore = "host timing diagnostic; not a timing assertion"]
fn worker_arrival_and_clone() {
    report(
        "worker world",
        Page::worker(bridge::Start { story: b"whiteboard".as_slice().into(), seed: 7, start: Wall::EPOCH }),
    );
}

#[test]
#[ignore = "host timing diagnostic; not a timing assertion"]
fn native_arrival_and_clone() {
    report("native web host", Page::start(facts::whiteboard(), WHITEBOARD.name.as_bytes()));
}
