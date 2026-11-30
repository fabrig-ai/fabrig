//! Independent observations under delayed answers, failures and restarts.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "ordinary Rust fake forge and observation oracle"
)]

use alloc::collections::BTreeMap;
use skein_forge::api::{Answer, Commit, Error, Read};
use skein_lib::{Rng, Token};
use temper_protocol_temper_dir::CI_TOML;

use crate::{
    Event, RepositoryRevision, Stored,
    tests::{
        repository_revision::{BAD_CI, GOOD_CI, REPOSITORIES, adopted_row, branch, two_repositories},
        temper_revision::file,
    },
};

const SEEDS: u64 = 24;
const STEPS: u32 = 72;
const CHANGED_CI: &[u8] = b"format = 1\n# changed\n";
const ROOT: &[u8] = b".temper";
const FORGEJO_WORKFLOWS: &[u8] = b".forgejo/workflows";
const GITHUB_WORKFLOWS: &[u8] = b".github/workflows";

type Delayed = (Token, usize, Read, Result<Answer, Error>);

enum Judgement {
    Good(Commit, &'static [u8]),
    Refused(Commit),
}

fn judgement(commit: Commit, history: &BTreeMap<Commit, &'static [u8]>) -> Judgement {
    let body = history[&commit];
    if body == BAD_CI { Judgement::Refused(commit) } else { Judgement::Good(commit, body) }
}

fn completed_by_file(
    head: Commit,
    path: &[u8],
    answer: &Result<Answer, Error>,
    history: &BTreeMap<Commit, &'static [u8]>,
) -> Option<Judgement> {
    match path {
        CI_TOML if history[&head] == BAD_CI => Some(Judgement::Refused(head)),
        ROOT | CI_TOML => None, // A parsed CI file still needs workflow evidence.
        FORGEJO_WORKFLOWS => {
            assert_eq!(*answer, Err(Error::Missing), "the fake has no Forgejo workflows");
            None // The forge then tries GitHub's directory.
        }
        GITHUB_WORKFLOWS => {
            assert_eq!(*answer, Err(Error::Missing), "the fake has no GitHub workflows");
            Some(judgement(head, history))
        }
        other => panic!("unexpected observation path {other:?}"),
    }
}

fn check_taken(old: Option<&RepositoryRevision>, new: &RepositoryRevision, expected: Judgement, seed: u64) {
    let number = old.map_or(0, |row| row.number);
    let commit = old.and_then(|row| row.commit);
    let ci = old.and_then(RepositoryRevision::ci);
    assert!(new.observed > old.map_or(0, |row| row.observed), "seed {seed}: observations increase");
    match expected {
        Judgement::Good(head, bytes) => {
            let changed = ci != Some(bytes);
            assert_eq!(new.number, number.checked_add(u64::from(changed)).unwrap(), "seed {seed}");
            assert_eq!(new.commit, if changed { Some(head) } else { commit }, "seed {seed}");
            assert_eq!(new.ci(), Some(bytes), "seed {seed}");
            assert!(new.refused.is_none(), "seed {seed}");
        }
        Judgement::Refused(head) => {
            assert_eq!((new.number, new.commit, new.ci()), (number, commit, ci), "seed {seed}");
            let refused = new.refused.as_ref().expect("the latest observation was refused");
            assert_eq!((refused.commit, refused.observed), (Some(head), new.observed), "seed {seed}");
        }
    }
}

#[test]
fn fuzzy_each_repository_keeps_its_latest_taken_observation() {
    for seed in 0..SEEDS {
        let mut w = two_repositories(seed, vec![file(CI_TOML, GOOD_CI)], vec![file(CI_TOML, CHANGED_CI)]);
        let mut history = BTreeMap::new();
        let mut rng = Rng::new(seed);
        let mut kept: [Option<RepositoryRevision>; 2] = [None, None];
        let mut delayed: Vec<Delayed> = Vec::new();
        for (repository, body) in REPOSITORIES.into_iter().zip([GOOD_CI, CHANGED_CI]) {
            w.event(Event::Restore { record: Stored::Repository(adopted_row(repository, false)) });
            history.insert(w.repository_tip(repository, branch(repository)), body);
            w.trigger_repository(repository, branch(repository), None);
        }
        for _ in 0..STEPS {
            let index = usize::from(rng.chance(500));
            let repository = REPOSITORIES[index];
            let landing = branch(repository);
            let choice = rng.below(10);
            if choice <= 1 {
                let body = [GOOD_CI, BAD_CI, CHANGED_CI][usize::try_from(rng.below(3)).unwrap()];
                let tip = w.push_at(repository, landing, CI_TOML, body);
                history.insert(tip, body);
                w.trigger_repository(repository, landing, Some(tip));
            } else if choice == 2 {
                w.trigger_repository(repository, landing, None);
            } else if choice == 3 {
                let mut stored: Vec<Stored> =
                    REPOSITORIES.into_iter().map(|r| Stored::Repository(adopted_row(r, false))).collect();
                stored.extend(kept.iter().flatten().cloned().map(Stored::RepositoryRevision));
                w.restart_repository_rows(stored);
                delayed.clear(); // The old client belongs to the stopped engine.
                w.settle();
                assert_eq!(w.saved_repositories.len(), REPOSITORIES.len(), "seed {seed}");
                for row in core::mem::take(&mut w.saved_repositories) {
                    let i = usize::from(row.repository == REPOSITORIES[1]);
                    let tip = w.repository_tip(row.repository, branch(row.repository));
                    check_taken(kept[i].as_ref(), &row, judgement(tip, &history), seed);
                    kept[i] = Some(row);
                }
            } else if choice <= 6 && !delayed.is_empty() {
                let selected = usize::try_from(rng.below(skein_lib::len_u64(delayed.len()))).unwrap();
                let (call, i, read, answer) = delayed.swap_remove(selected);
                let mut take = None;
                if let Read::File { head, path, .. } = &read {
                    if choice == 4
                        && let Some(row) = &mut kept[i]
                    {
                        // Stamp above any read during this seed, forcing this answer to be dropped.
                        row.observed = row.observed.checked_add(u64::from(STEPS)).unwrap();
                        w.event(Event::Restore { record: Stored::RepositoryRevision(row.clone()) });
                        w.answer(call, Err(Error::Forbidden));
                    } else if choice == 5 {
                        take = Some(Judgement::Refused(*head));
                        w.answer(call, Err(Error::Forbidden));
                    } else {
                        take = completed_by_file(*head, path, &answer, &history);
                        w.answer(call, answer);
                    }
                } else {
                    w.answer(call, answer);
                }
                if let Some(expected) = take {
                    assert_eq!(w.saved_repositories.len(), 1, "seed {seed}: a final answer to {read:?} saves once");
                    let row = w.saved_repositories.pop().unwrap();
                    assert_eq!(row.repository, REPOSITORIES[i], "seed {seed}");
                    check_taken(kept[i].as_ref(), &row, expected, seed);
                    kept[i] = Some(row);
                }
            } else if let Some((call, subject, read)) = w.next() {
                let i = REPOSITORIES.iter().position(|repo| *repo == subject).unwrap();
                let answer = w.answer_for(subject, &read);
                delayed.push((call, i, read, answer));
            }
            assert!(w.saved_repositories.is_empty(), "seed {seed}: no other answer may change a row");
            for (i, subject) in REPOSITORIES.into_iter().enumerate() {
                assert_eq!(w.d.repository_revision(subject), kept[i].as_ref(), "seed {seed}: {subject:?}");
            }
        }
    }
}
