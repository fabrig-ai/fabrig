//! The waiting inbox is conserved across independently ordered chat and worker acts.
use crate::forge_routes::work::copies::sent_files::{Story, files, received};
use jig_domain_core::test_access;
use skein_lib::{Duration, Rng};
use std::collections::{BTreeMap, BTreeSet};
use temper_engine_domain_forge::{FileAnswer, WaitingFileRecord};
use temper_engine_domain_world::forge_routes::Until;
use temper_protocol_worker_wire::v1 as wire;

const NAMES: [&[u8]; 3] = [b"a.txt", b"b.txt", b"c.txt"];
const CONTENT: &[u8] = b"a report";
const WRONG: &[u8] = b"a rebutt";
const STEPS: u64 = 48;
const SEEDS: u64 = 8;

#[derive(Default)]
struct Removed {
    close: bool,
    bad_digest: Option<u64>,
    replaced_incoming: Option<u64>,
}

fn bounds(story: &Story, after: &[WaitingFileRecord]) {
    let limits = &story.world.env.limits.forge;
    // While replacing, one name can have both an incoming and a whole row.
    let mut sizes: BTreeMap<&[u8], u32> = BTreeMap::new();
    for row in after {
        let size = sizes.entry(&row.name).or_default();
        *size = (*size).max(row.size);
        assert!(row.received <= row.size && row.size <= limits.chat_file_bytes);
    }
    assert!(sizes.len() <= usize::try_from(limits.chat_waiting_files).expect("waiting count fits usize"));
    assert!(sizes.values().sum::<u32>() <= limits.chat_waiting_bytes);
}

#[test]
fn shuffled_file_requests_only_consume_bounded_waiting_files_for_live_tells() {
    let mut covered = [false; 10];
    for seed in 0..SEEDS {
        let mut rng = Rng::new(seed);
        let mut story = Story::new(seed.is_multiple_of(2));
        let task = story.run.task;
        let mut retired = None;
        let mut told = BTreeSet::new();
        let limit = STEPS - rng.below(STEPS / 2);
        for step in 0..=limit {
            let before = files(&story.world, task);
            let mut removed = Removed::default();
            let active = run_is_active(&story);
            let action = if step == limit { 8 } else { rng.below(8) };
            match action {
                0 => {
                    covered[0] = true;
                    let name = NAMES[usize::try_from(rng.below(NAMES.len() as u64)).expect("name index fits usize")];
                    let content = if rng.below(2) == 0 { b"".as_slice() } else { CONTENT };
                    if matches!(story.start(name, content), FileAnswer::Sent { .. }) {
                        removed.replaced_incoming = before
                            .iter()
                            .find(|row| row.name.as_ref() == name && row.admitted.is_none())
                            .map(|row| row.number);
                    }
                }
                1 => {
                    if let Some(row) = before.iter().find(|row| row.admitted.is_none()) {
                        covered[1] = true;
                        let content = if rng.below(4) == 0 { WRONG } else { CONTENT };
                        let answer = story.piece(row.number, 0, content);
                        if content == WRONG
                            && matches!(answer, FileAnswer::Refused(words) if words.ends_with(b"bytes don't match its SHA-256"))
                        {
                            removed.bad_digest = Some(row.number);
                        }
                    }
                }
                2 if active => {
                    covered[2] = true;
                    let number = before.last().map_or(1, |row| row.number);
                    story.fetch(number, 0);
                }
                3 if active => {
                    covered[3] = true;
                    let numbers: Vec<_> = before.iter().map(|row| row.number).collect();
                    if story.received(&numbers) == Some(wire::Answer::Kept) {
                        let assigned = &story.run.workspace.files.as_ref().expect("copy files item").waiting;
                        for row in &before {
                            if row.admitted.is_some() && assigned.iter().any(|file| file.number == row.number) {
                                covered[9] = true;
                                told.insert((row.number, story.run.attempt));
                            }
                        }
                    }
                }
                4 if retired.is_some() => {
                    covered[4] = true;
                    let numbers: Vec<_> = before.iter().map(|row| row.number).collect();
                    let answer = received(&mut story.world, retired.as_ref().expect("a retired attempt"), &numbers);
                    assert!(matches!(answer, Some(wire::Answer::Unadmitted(_))), "seed {seed}, stale tell at {step}");
                }
                5 if active => {
                    covered[5] = true;
                    if rng.below(2) == 0 {
                        story.fail_prepare();
                        story.world.jump(Duration::from_secs(1)); // The scripted retry's ceiling.
                    } else {
                        story.world.scripted_read_inbox(&story.run);
                        story.park();
                    }
                }
                6 => {
                    covered[6] = true;
                    let age = u64::from(story.world.env.limits.forge.chat_incoming_seconds);
                    story.world.jump(Duration::from_secs(age));
                }
                7 => {
                    covered[7] = true;
                    story.world.until(Until::Ready);
                    story.world.restart_same();
                    story.world.until(Until::Ready);
                    story.world.sign_in();
                }
                8 => {
                    covered[8] = true;
                    removed.close = true;
                    story.close_chat();
                }
                _ => {}
            }
            story.world.until(Until::Ready);
            follow_latest_assignment(&mut story, &mut retired);
            conserved(&story, &before, &told, &removed, (seed, step, action));
        }
        story.close();
    }
    assert_eq!(covered, [true; 10], "the seeds reach each kind of act, including a tell that names an assigned file");
}

fn run_is_active(story: &Story) -> bool {
    test_access::core(story.world.root.test_engine())
        .tasks
        .task(story.run.task)
        .is_some_and(|row| row.run().is_some() && row.attempt == story.run.attempt)
}

fn follow_latest_assignment(story: &mut Story, retired: &mut Option<temper_engine_domain::Assignment>) {
    let task = story.run.task;
    if let Some(newer) =
        story.world.assigned.iter().rev().find(|run| run.task == task && run.attempt > story.run.attempt)
    {
        *retired = Some(std::mem::replace(&mut story.run, newer.clone()).assignment);
    }
}

fn conserved(
    story: &Story,
    before: &[WaitingFileRecord],
    told: &BTreeSet<(u64, u64)>,
    removed: &Removed,
    sample: (u64, u64, u64),
) {
    let task = story.run.task;
    let after = files(&story.world, task);
    bounds(story, &after);
    let sent = story.world.root.forge().copy(task).map_or(&[][..], |copy| copy.sent.as_ref());
    for row in sent {
        assert!(told.contains(&(row.number, row.attempt)), "{sample:?}: no live tell named {row:?}");
    }
    let ttl = Duration::from_secs(u64::from(story.world.env.limits.forge.chat_incoming_seconds));
    for old in before.iter().filter(|old| !after.iter().any(|file| file.number == old.number)) {
        let replaced =
            after.iter().any(|file| file.number > old.number && file.name == old.name && file.admitted.is_some());
        let timed_out = old.admitted.is_none() && story.world.env.wall.as_nanos() >= old.started + ttl.as_nanos();
        assert!(
            removed.close
                || replaced
                || removed.replaced_incoming == Some(old.number)
                || timed_out
                || removed.bad_digest == Some(old.number)
                || sent.iter().any(|row| row.number == old.number),
            "{sample:?}: lost {old:?}"
        );
    }
    if removed.close {
        assert!(after.is_empty(), "the closed chat leaves no waiting files");
    }
}
