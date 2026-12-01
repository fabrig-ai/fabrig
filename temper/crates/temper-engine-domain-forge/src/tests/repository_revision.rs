//! Repository revisions over the forge world, beside the separate home read.
#![expect(clippy::disallowed_macros, clippy::disallowed_types, reason = "ordinary Rust fake forge fixtures")]

use super::{
    temper_revision::{GOOD, PROJECT, SECOND, WAYS, World, file},
    *,
};
use skein_forge::api::{self, Answer, Error};
use temper_protocol_temper_dir::CI_TOML;

pub(crate) const MAIN: &[u8] = b"main";
pub(crate) const TRUNK: &[u8] = b"trunk";
pub(crate) const GOOD_CI: &[u8] = b"format = 1\n";
pub(crate) const BAD_CI: &[u8] = b"\ngate = []\n";
pub(crate) const REPOSITORIES: [api::Repository; 2] = [REPO, SECOND];
const FIRST_OBSERVATION: u64 = 1;
const FIRST_REVISION: u64 = 1;
const OTHER_PATH: &[u8] = b"README";
const OTHER_FILE: &[u8] = b"an unrelated change";

pub(crate) fn branch(repository: api::Repository) -> &'static [u8] {
    if repository == SECOND { TRUNK } else { MAIN }
}

pub(crate) fn adopted_row(repository: api::Repository, home: bool) -> Repository {
    let mut row = adopted();
    row.provider = repository;
    row.landing = branch(repository).into();
    row.home = home;
    if repository == SECOND {
        row.name = b"second".as_slice().into();
    }
    row
}

pub(crate) fn two_repositories(
    seed: u64,
    main: Vec<skein_fake_forge_domain::api::File>,
    trunk: Vec<skein_fake_forge_domain::api::File>,
) -> World {
    let mut w = World::with_branch(seed, main, MAIN, env());
    w.add_repository(SECOND, TRUNK, trunk);
    w
}

fn add_adoption(w: &mut World, repository: api::Repository, request: Token) {
    let row = adopted_row(repository, repository == REPO);
    fixtures::begin_adoption_for(
        &mut w.d,
        request,
        Adoption { name: row.name, landing: row.landing, home: row.home, role: Role::Adopted, ..fixtures::adoption() },
        repository,
    );
    for answer in [
        Answer::Permission(api::UserPermission {
            user: 7,
            login: b"owner".as_slice().into(),
            permission: api::Permission::Admin,
        }),
        Answer::Branches(Box::new([])),
        Answer::Settings(row.settings),
        Answer::Protection(None),
        Answer::Collaborators { collaborators: Box::new([]), more: false },
    ] {
        fixtures::answer_next(&mut w.d, Ok(answer));
    }
    w.settle();
}

fn row(w: &World, repository: api::Repository) -> &RepositoryRevision {
    w.d.repository_revision(repository).expect("a revision was taken")
}

fn with_second(seed: u64, files: Vec<skein_fake_forge_domain::api::File>) -> World {
    let mut w = two_repositories(seed, vec![], files);
    w.event(Event::Restore { record: Stored::Repository(adopted_row(SECOND, false)) });
    w
}

fn good_second() -> World {
    let mut w = with_second(9, vec![file(CI_TOML, GOOD_CI)]);
    read_second(&mut w);
    w
}

fn read_second(w: &mut World) {
    w.trigger_repository(SECOND, TRUNK, None);
    w.settle();
}

#[test]
fn taken_adoptions_read_their_own_landing_branch() {
    let mut w = two_repositories(3, vec![file(WAYS, GOOD)], vec![file(CI_TOML, GOOD_CI)]);
    let first = Token::new(11);
    let second = Token::new(12);
    add_adoption(&mut w, REPO, first);
    add_adoption(&mut w, SECOND, second);
    assert!(w.d.repository_revision(REPO).is_none());
    assert!(w.d.repository_revision(SECOND).is_none());
    w.taken(REPO, first);
    w.taken(SECOND, second);
    w.settle();
    for (repository, ci) in [(REPO, None), (SECOND, Some(GOOD_CI))] {
        let tip = w.repository_tip(repository, branch(repository));
        let revision = row(&w, repository);
        assert_eq!((revision.number, revision.commit, revision.ci()), (FIRST_REVISION, Some(tip), ci));
        assert_eq!(
            (revision.project, revision.observed, revision.refused.as_ref()),
            (PROJECT, FIRST_OBSERVATION, None)
        );
        assert_eq!(revision.files.len(), usize::from(ci.is_some()));
    }
    let home = w.revision();
    assert_eq!((home.number, home.home, home.method), (FIRST_REVISION, REPO, true));
    assert_eq!(home.files.as_ref(), [DotTemperFile { path: WAYS.into(), bytes: GOOD.into() }]);
    assert_eq!(w.saved.len(), 1);
}

#[test]
fn failed_first_repository_read_is_not_verified_absence() {
    let mut w = with_second(9, vec![]);
    w.trigger_repository(SECOND, TRUNK, None);
    let (call, _, _) = w.next().expect("the landing branch is asked");
    w.answer(call, Err(Error::Forbidden));
    assert_eq!((row(&w, SECOND).number, row(&w, SECOND).ci()), (0, None));
    assert!(row(&w, SECOND).refused.is_some());
    // A forge failure, unlike a tree judgement, is tried again after backoff.
    w.tick(env().limits.client.backoff);
    w.settle();
    assert_eq!((row(&w, SECOND).number, row(&w, SECOND).ci()), (FIRST_REVISION, None));
    assert!(row(&w, SECOND).refused.is_none());
}

#[test]
fn a_fault_refuses_the_tree_until_a_good_read() {
    let mut w = good_second();
    let good = row(&w, SECOND).clone();
    w.push_at(SECOND, TRUNK, WAYS, GOOD);
    let bad = w.push_at(SECOND, TRUNK, CI_TOML, BAD_CI);
    read_second(&mut w);
    let refused = row(&w, SECOND);
    assert_eq!((refused.number, refused.commit, &refused.files), (good.number, good.commit, &good.files));
    assert_eq!(
        refused.refused,
        Some(DotTemperRefusal {
            commit: Some(bad),
            observed: good.observed + 1,
            words: b".temper/ci.toml:2: unknown key `gate` (and 1 more)".as_slice().into(),
        })
    );
    w.tick(env().limits.client.backoff);
    w.settle();
    assert_eq!(row(&w, SECOND).observed, good.observed + 1, "a judged fault does not retry at backoff");

    w.reset(SECOND, TRUNK, good.commit.unwrap());
    let new_commit = w.push_at(SECOND, TRUNK, OTHER_PATH, OTHER_FILE);
    read_second(&mut w);
    assert_eq!(row(&w, SECOND), &RepositoryRevision { observed: good.observed + 2, ..good });
    assert_ne!(row(&w, SECOND).commit, Some(new_commit), "equal bytes keep the revision's commit");
}

#[test]
fn a_ci_revision_refused_for_want_of_a_signer_is_taken_on_its_next_read() {
    let mut w = with_second(9, vec![]);
    read_second(&mut w);
    let last = row(&w, SECOND).clone();
    let tip = w.push_at(SECOND, TRUNK, CI_TOML, GOOD_CI);
    let observed = last.observed + 1;
    w.event(Event::Restore {
        record: Stored::RepositoryRevision(RepositoryRevision {
            observed,
            refused: Some(DotTemperRefusal {
                commit: Some(tip),
                observed,
                words: b".temper/ci.toml: no owner of the project has an account on forge forge.example, so no owner can sign a change of it; its gates and tiers stay the project's settings".as_slice().into(),
            }),
            ..last
        }),
    });
    read_second(&mut w);
    let taken = row(&w, SECOND);
    assert_eq!((taken.number, taken.commit, taken.ci()), (FIRST_REVISION + 1, Some(tip), Some(GOOD_CI)));
    assert_eq!(taken.observed, observed + 1);
    assert!(taken.refused.is_none());
}

#[test]
fn a_tree_without_ci_is_good_despite_stray_ways() {
    let mut w = with_second(9, vec![file(b".temper/ways.toml", b"stray ways")]);
    read_second(&mut w);
    let revision = row(&w, SECOND);
    assert_eq!((revision.number, revision.ci(), revision.refused.as_ref()), (FIRST_REVISION, None, None));
    assert!(revision.files.is_empty());
}

#[test]
fn a_cut_root_listing_cannot_verify_ci_absence() {
    let mut w = good_second();
    let last = row(&w, SECOND).clone();
    let tip = w.repository_tip(SECOND, TRUNK);
    w.trigger_repository(SECOND, TRUNK, Some(tip));
    let (call, _, _) = w.next().expect("the root listing");
    w.answer(
        call,
        Ok(Answer::Directory { head: tip, path: b".temper".as_slice().into(), entries: Box::new([]), truncated: true }),
    );
    let row = row(&w, SECOND);
    assert_eq!((row.number, row.commit, &row.files), (last.number, last.commit, &last.files));
    assert_eq!(row.refused.as_ref().unwrap().words.as_ref(), b".temper: past what temper reads, 65,536 bytes");
}

#[test]
fn relevant_landing_comparisons_reread_the_repository() {
    enum Comparison {
        Files { path: &'static [u8], words: &'static [u8] },
        Unknown,
        Behind,
    }
    for (comparison, count) in [
        (Comparison::Files { path: CI_TOML, words: b"format = 1\n# changed\n" }, 1),
        (Comparison::Files { path: OTHER_PATH, words: OTHER_FILE }, 0),
        (Comparison::Unknown, 1),
        (Comparison::Behind, 1),
    ] {
        let mut w = good_second();
        w.clear_reads();
        let first = w.repository_tip(SECOND, TRUNK);
        let (path, words) = match comparison {
            Comparison::Files { path, words } => (path, words),
            Comparison::Unknown | Comparison::Behind => (OTHER_PATH, OTHER_FILE),
        };
        let second = w.push_at(SECOND, TRUNK, path, words);
        let (before, after) = if let Comparison::Behind = comparison {
            w.reset(SECOND, TRUNK, first);
            (second, first)
        } else {
            (first, second)
        };
        let name = crate::tiers::name(SECOND, TRUNK);
        w.d.heads.insert(name.clone(), BranchHead { name, commit: before, owned: false }).unwrap();
        w.observe(SECOND, TRUNK, after);
        if let Comparison::Unknown = comparison {
            let (call, _, _) = w.next().expect("a landing comparison");
            w.answer(call, Err(Error::Refused));
        }
        w.settle();
        assert_eq!(w.repository_roots(SECOND), count);
        assert_eq!(w.repository_roots(REPO), 0);
    }
}

#[test]
fn a_repository_with_ci_polls_its_landing_branch() {
    let mut w = good_second();
    let changed = b"format = 1\n# changed outside temper\n";
    let new_tip = w.push_at(SECOND, TRUNK, CI_TOML, changed);
    w.tick(env().limits.client.poll);
    w.settle();
    let latest = row(&w, SECOND);
    assert_eq!((latest.number, latest.commit, latest.ci()), (2, Some(new_tip), Some(changed.as_slice())));
}

#[test]
fn repository_triggers_coalesce_at_the_newest_tip() {
    let mut w = good_second();
    let last = row(&w, SECOND).clone();
    w.clear_reads();
    let (call, result) = pending_tree(&mut w);
    let latest = w.push_at(SECOND, TRUNK, CI_TOML, b"format = 1\n# newest\n");
    w.trigger_repository(SECOND, TRUNK, last.commit);
    w.trigger_repository(SECOND, TRUNK, last.commit);
    w.answer(call, result);
    w.settle();
    assert_eq!(w.repository_roots(SECOND), 2);
    let taken = row(&w, SECOND);
    assert_eq!((taken.number, taken.commit, taken.observed), (last.number + 1, Some(latest), last.observed + 2));
}

fn pending_tree(w: &mut World) -> (Token, Result<Answer, Error>) {
    let tip = w.repository_tip(SECOND, TRUNK);
    w.trigger_repository(SECOND, TRUNK, Some(tip));
    let (call, repository, read) = w.next().expect("reading the root listing");
    (call, w.answer_for(repository, &read))
}

#[test]
fn an_answer_older_than_the_stored_observation_is_dropped() {
    let mut w = good_second();
    let (call, _) = pending_tree(&mut w);
    let newer = RepositoryRevision { observed: 83, ..row(&w, SECOND).clone() };
    w.event(Event::Restore { record: Stored::RepositoryRevision(newer.clone()) });
    w.saved_repositories.clear();
    w.answer(call, Err(Error::Refused));
    w.settle();
    assert_eq!(row(&w, SECOND), &newer);
    assert_eq!(w.saved_repositories, []);
}

#[test]
fn releasing_a_repository_erases_its_row_and_drops_answers() {
    let mut w = good_second();
    let (call, _) = pending_tree(&mut w);
    w.event(Event::ForgetAdoption { repository: SECOND, restore: None });
    w.saved_repositories.clear();
    w.answer(call, Err(Error::Refused));
    w.settle();
    assert!(w.d.repository_revision(SECOND).is_none());
    assert!(w.erased.contains(&Key::RepositoryRevision { forge: SECOND.forge, repository: SECOND.repository }));
    assert_eq!(w.saved_repositories, []);
}

#[test]
fn a_repository_no_longer_writable_keeps_its_row_unread() {
    let mut w = good_second();
    let (call, _) = pending_tree(&mut w);
    let mut read_only = adopted_row(SECOND, false);
    read_only.kinds.push = false;
    w.event(Event::Restore { record: Stored::Repository(read_only) });
    let last = row(&w, SECOND).clone();
    w.clear_reads();
    w.answer(call, Err(Error::Refused));
    read_second(&mut w);
    assert_eq!(w.repository_roots(SECOND), 0);
    assert_eq!(row(&w, SECOND), &last);
}

#[test]
fn releasing_the_project_erases_its_retained_context_revision() {
    let mut w = good_second();
    let mut shared = adopted_row(SECOND, false);
    shared.role = Role::Context;
    shared.contexts = Box::new([PROJECT + 1]);
    w.event(Event::Restore { record: Stored::Repository(shared) });
    w.event(Event::Ask(contract::Ask::Lifecycle(contract::lifecycle::Ask::ReleaseProject { project: PROJECT })));
    w.settle();
    assert_eq!(w.d.repository(SECOND).unwrap().project, PROJECT + 1);
    assert!(w.d.repository_revision(SECOND).is_none());
    assert!(w.erased.contains(&Key::RepositoryRevision { forge: SECOND.forge, repository: SECOND.repository }));
}

#[test]
fn restart_reads_each_tip_once_after_the_stored_stamp() {
    let mut w = two_repositories(12, vec![], vec![file(CI_TOML, GOOD_CI)]);
    let before = RepositoryRevision {
        repository: SECOND,
        project: PROJECT,
        number: 7,
        commit: Some(w.repository_tip(SECOND, TRUNK)),
        files: Box::new([DotTemperFile { path: CI_TOML.into(), bytes: GOOD_CI.into() }]),
        observed: 83,
        refused: None,
    };
    w.restart_repository_rows(vec![
        Stored::Repository(adopted_row(REPO, true)),
        Stored::Repository(adopted_row(SECOND, false)),
        Stored::RepositoryRevision(before.clone()),
    ]);
    w.settle();
    assert_eq!(w.repository_roots(SECOND), 1);
    assert_eq!(w.repository_roots(REPO), 2, "one home read and one repository read");
    assert_eq!(row(&w, REPO).observed, FIRST_OBSERVATION);
    assert_eq!(row(&w, SECOND), &RepositoryRevision { observed: before.observed + 1, ..before });
}
