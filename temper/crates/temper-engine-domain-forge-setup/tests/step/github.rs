//! What follows the end of each GitHub run.
use alloc::boxed::Box;
use core::num::NonZeroU64;
use skein_forge::github::document::{Account, AppOwner};
use skein_forge_setup::github::Lacking;
use skein_forge_setup::plan::{Failure, Outcome, Stage, Why};
use skein_lib::Queue;
use temper_engine_domain_forge_setup::github::{
    Effect, Finished, MOST, Mark, OriginFor, done, finished, is_github, kept, stop_words,
};
use temper_engine_domain_forge_setup::runs::Kind;
use temper_engine_domain_forge_vocabulary::{AppWay, PersonAnswer};

const KEPT: Mark = Mark { kept: true };
const LOOSE: Mark = Mark { kept: false };

fn bytes(text: &str) -> Box<[u8]> {
    Box::from(text.as_bytes())
}

fn owner(kind: Account) -> AppOwner {
    AppOwner { id: 42, login: bytes("owner"), kind }
}

fn lacking() -> Box<[Lacking]> {
    Box::new([Lacking::Event { name: bytes("push") }])
}

fn after(kind: Kind, outcome: &Outcome, mark: Mark) -> Box<[Effect]> {
    let mut out = Queue::with_capacity(MOST);
    done(kind, outcome, mark, &mut out);
    out.into_boxed()
}

fn ends(kind: Kind, internal: bool, stopped: bool) -> Box<[Effect]> {
    let mut out = Queue::with_capacity(MOST);
    finished(kind, internal, stopped, &mut out);
    out.into_boxed()
}

fn keeps(kind: Kind, origin: OriginFor) -> Box<[Effect]> {
    let mut out = Queue::with_capacity(MOST);
    kept(kind, origin, &mut out);
    out.into_boxed()
}

fn failure(why: Why) -> Failure {
    Failure { forge: 1, step: Stage::App, subject: bytes("app"), why }
}

#[test]
fn the_github_kinds_are_the_seven() {
    let github =
        [Kind::Manifest, Kind::Convert, Kind::Paste, Kind::Install, Kind::Follow, Kind::Accept, Kind::Reconcile];
    for kind in github {
        assert!(is_github(kind), "{kind:?}");
    }
    for kind in [Kind::Check, Kind::LocalReconcile, Kind::Adopt, Kind::Reachable, Kind::Making, Kind::Access] {
        assert!(!is_github(kind), "{kind:?}");
    }
}

#[test]
fn a_made_app_is_the_persons_when_kept_and_owned_by_a_user() {
    let made = |kind| Outcome::Made { owner: Some(owner(kind)) };
    let person = |answer| Effect::Person(answer);
    let keep = Effect::KeepOrigin(OriginFor::Convert);
    assert_eq!(after(Kind::Convert, &made(Account::User), KEPT), [person(PersonAnswer::Is(42)), keep.clone()].into());
    assert_eq!(
        after(Kind::Convert, &made(Account::Organization), KEPT),
        [person(PersonAnswer::NotTheirs), keep.clone()].into()
    );
    assert_eq!(
        after(Kind::Convert, &made(Account::User), LOOSE),
        [person(PersonAnswer::NotTheirs), keep.clone()].into()
    );
    assert_eq!(
        after(Kind::Convert, &Outcome::Made { owner: None }, KEPT),
        [person(PersonAnswer::NotTheirs), keep].into()
    );
}

#[test]
fn convert_keeps_its_origin_and_nothing_more() {
    let got = after(Kind::Convert, &Outcome::Nothing, KEPT);
    assert_eq!(got, [Effect::KeepOrigin(OriginFor::Convert)].into());
}

#[test]
fn convert_then_runs_the_install_and_follow_records_the_app() {
    // Convert's whole path: its plan ends, the origin is kept, the install plan runs as Follow, its end connects.
    let made = Outcome::Made { owner: Some(owner(Account::User)) };
    assert_eq!(
        after(Kind::Convert, &made, KEPT),
        [Effect::Person(PersonAnswer::Is(42)), Effect::KeepOrigin(OriginFor::Convert)].into()
    );
    assert_eq!(keeps(Kind::Convert, OriginFor::Convert), [Effect::RunInstall].into());
    let install = Outcome::Install { state: bytes("s"), url: bytes("u") };
    assert_eq!(
        after(Kind::Follow, &install, LOOSE),
        [Effect::Finish(Finished::Install { state: bytes("s"), url: bytes("u") })].into()
    );
    assert_eq!(
        ends(Kind::Follow, false, false),
        [Effect::Ended, Effect::AppRecorded(AppWay::Manifest), Effect::Connect].into()
    );
}

#[test]
fn paste_notes_what_lacks_then_keeps_its_origin() {
    let outcome = Outcome::Lacking { lacking: lacking(), owner: Some(owner(Account::User)) };
    assert_eq!(
        after(Kind::Paste, &outcome, KEPT),
        [Effect::Person(PersonAnswer::Is(42)), Effect::Lacking(lacking()), Effect::KeepOrigin(OriginFor::Paste)].into()
    );
    let none = Outcome::Lacking { lacking: Box::new([]), owner: Some(owner(Account::Organization)) };
    assert_eq!(
        after(Kind::Paste, &none, KEPT),
        [Effect::Person(PersonAnswer::NotTheirs), Effect::KeepOrigin(OriginFor::Paste)].into()
    );
    assert_eq!(keeps(Kind::Paste, OriginFor::Paste), [Effect::Finish(Finished::Done)].into());
}

#[test]
fn accept_and_reconcile_reread_installations_before_their_finish() {
    assert_eq!(
        after(Kind::Accept, &Outcome::Nothing, LOOSE),
        [Effect::Installations, Effect::Finish(Finished::Done)].into()
    );
    assert_eq!(
        after(Kind::Reconcile, &Outcome::Nothing, LOOSE),
        [Effect::Installations, Effect::Finish(Finished::Done)].into()
    );
    let outcome = Outcome::Lacking { lacking: lacking(), owner: Some(owner(Account::User)) };
    assert_eq!(
        after(Kind::Reconcile, &outcome, KEPT),
        [
            Effect::Person(PersonAnswer::Is(42)),
            Effect::Installations,
            Effect::Lacking(lacking()),
            Effect::Finish(Finished::Done)
        ]
        .into()
    );
    let none = Outcome::Lacking { lacking: Box::new([]), owner: None };
    assert_eq!(
        after(Kind::Reconcile, &none, KEPT),
        [Effect::Person(PersonAnswer::NotTheirs), Effect::Installations, Effect::Finish(Finished::Done)].into()
    );
}

#[test]
fn a_manifest_holds_its_page_then_finishes() {
    let outcome = Outcome::Manifest { state: bytes("s"), target: bytes("t"), manifest: bytes("m") };
    assert_eq!(
        after(Kind::Manifest, &outcome, LOOSE),
        [
            Effect::HoldPage { state: bytes("s"), target: bytes("t"), manifest: bytes("m") },
            Effect::Finish(Finished::Manifest { state: bytes("s") })
        ]
        .into()
    );
}

#[test]
fn install_and_follow_finish_with_their_link() {
    let outcome = Outcome::Install { state: bytes("s"), url: bytes("u") };
    for kind in [Kind::Install, Kind::Follow] {
        assert_eq!(
            after(kind, &outcome, LOOSE),
            [Effect::Finish(Finished::Install { state: bytes("s"), url: bytes("u") })].into(),
            "{kind:?}"
        );
    }
}

#[test]
fn other_outcomes_finish_done_and_a_lack_is_noted_when_there_is_one() {
    let person = Outcome::Person { id: NonZeroU64::new(3) };
    for outcome in [Outcome::Nothing, Outcome::Made { owner: None }, person] {
        assert_eq!(after(Kind::Install, &outcome, LOOSE), [Effect::Finish(Finished::Done)].into());
    }
    let lack = Outcome::Lacking { lacking: lacking(), owner: Some(owner(Account::User)) };
    assert_eq!(after(Kind::Install, &lack, KEPT), [Effect::Lacking(lacking()), Effect::Finish(Finished::Done)].into());
    let empty = Outcome::Lacking { lacking: Box::new([]), owner: None };
    assert_eq!(after(Kind::Install, &empty, KEPT), [Effect::Finish(Finished::Done)].into());
}

#[test]
fn an_adoptions_tail_is_the_outcomes_alone() {
    assert_eq!(after(Kind::Adopt, &Outcome::Nothing, LOOSE), [Effect::Finish(Finished::Done)].into());
}

#[test]
fn a_finished_run_restores_a_convert_and_tells_its_end() {
    assert_eq!(ends(Kind::Convert, false, false), [Effect::Restore, Effect::Ended].into());
    assert_eq!(ends(Kind::Convert, false, true), [Effect::Restore, Effect::Ended].into());
    assert_eq!(ends(Kind::Install, false, false), [Effect::Ended].into());
    assert_eq!(ends(Kind::Manifest, false, true), [Effect::Ended].into());
}

#[test]
fn an_internal_run_swallows_its_done_but_not_its_stop() {
    assert_eq!(ends(Kind::Install, true, false), [].into());
    assert_eq!(ends(Kind::Install, true, true), [Effect::Ended].into());
    assert_eq!(ends(Kind::Convert, true, false), [Effect::Restore].into());
    assert_eq!(ends(Kind::Follow, true, false), [Effect::AppRecorded(AppWay::Manifest), Effect::Connect].into());
    assert_eq!(
        ends(Kind::Follow, true, true),
        [Effect::Ended, Effect::AppRecorded(AppWay::Manifest), Effect::Connect].into()
    );
}

#[test]
fn a_stop_has_its_own_words_for_three_failures() {
    let words = |kind, why| stop_words(kind, &failure(why));
    assert_eq!(
        words(Kind::Convert, Why::Refused(404)),
        Some(b"setup conversion refused (404): the App may exist on GitHub without temper holding its key".as_slice())
    );
    assert_eq!(
        words(Kind::Paste, Why::KeyForm),
        Some(b"The key isn't a GitHub App private key: paste its .pem file whole.".as_slice())
    );
    assert_eq!(
        words(Kind::Paste, Why::Refused(401)),
        Some(b"GitHub refused the App's id and key (401): check both are the same App's.".as_slice())
    );
    assert_eq!(words(Kind::Convert, Why::Refused(401)), None);
    assert_eq!(words(Kind::Convert, Why::KeyForm), None);
    assert_eq!(words(Kind::Paste, Why::Refused(404)), None);
    assert_eq!(words(Kind::Paste, Why::Refused(500)), None);
    assert_eq!(words(Kind::Install, Why::Refused(404)), None);
    assert_eq!(words(Kind::Reconcile, Why::KeyForm), None);
}

#[test]
fn a_refused_key_ends_its_paste_with_words_and_leaves_the_connection_as_it_was() {
    let refusal = failure(Why::Refused(401));
    assert_eq!(
        stop_words(Kind::Paste, &refusal),
        Some(b"GitHub refused the App's id and key (401): check both are the same App's.".as_slice())
    );
    // A stopped paste only ends: the app is not recorded again and the forge is not connected afresh.
    assert_eq!(ends(Kind::Paste, false, true), [Effect::Ended].into());
}
