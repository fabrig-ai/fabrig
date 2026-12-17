//! A run's copies of a base and an update's moves of it, in order (domain/worker/bases.md, 4.1;
//! domain/worker/checkouts-prepare.md, 1.1).

use super::*;
use crate::bases::{self, Copies, Kept, Operation, WarmHook, WarmSpec, Warmed};

const LIMITS3: Limits = Limits { workspaces: 3, preparations: 3, ..LIMITS };
const OLD: u8 = 11;
const NEW: u8 = 12;

fn based_spec(key: &[u8]) -> Spec {
    Spec { bases: true, ..spec(key, Box::new([repository(b"b", false)])) }
}

/// A harness whose cache holds the base of `b` at `commit(OLD)`, as a start leaves it.
fn based() -> Harness {
    let mut h = Harness::new(LIMITS3);
    let kept = Kept { remote: remote(b"b"), head: commit(OLD), when: 1 };
    h.domain.restore_bases(Box::new([kept]), Copies::Clone);
    h
}

/// The heads of the bases the cache holds.
fn heads(h: &Harness) -> Box<[Commit]> {
    let mut heads = List::uncapped();
    for kept in &*h.domain.bases() {
        heads.push(kept.head).expect("room for each base");
    }
    heads.into_boxed()
}

fn warm_spec(head: u8) -> WarmSpec {
    WarmSpec { remote: remote(b"b"), git: None, identity: 0, account: None, head: commit(head) }
}

/// A prepare of `key` whose `CopyBase` is in flight: its hold.
fn copying(h: &mut Harness, client: u64, key: &[u8]) -> Token {
    let (hold, make) = h.begin(client, based_spec(key));
    assert_eq!(make.kind(), Kind::Make);
    let copy = h.next(hold, Done::Succeeded);
    let Op::CopyBase { head, by, .. } = copy else { panic!("{copy:?}") };
    assert_eq!((head, by), (commit(OLD), Copies::Clone));
    hold
}

/// A prepare of `key` that has made its workspace and asks nothing: its copy waits.
fn waiting(h: &mut Harness, client: u64, key: &[u8]) -> Token {
    let (hold, make) = h.begin(client, based_spec(key));
    assert_eq!(make.kind(), Kind::Make);
    h.none(Event::Done { owner: hold, done: Done::Succeeded });
    hold
}

/// An update to `head`, admitted and looking: its hold.
fn looking(h: &mut Harness, client: u64, head: u8) -> Token {
    let requests = h.step(Event::Warm { client: Token::new(client), spec: warm_spec(head) });
    let [Request::Held { hold, .. }, Request::Io { op: Op::Base { operation, .. }, .. }] = requests.as_slice() else {
        panic!("admitted, and looking: {requests:?}")
    };
    assert_eq!(base_name(operation), "look");
    *hold
}

/// An update to `head` that is ready for its hook, the base `OLD`'s copy in `warming`.
fn ready_update(h: &mut Harness, client: u64, head: u8) -> Token {
    let hold = looking(h, client, head);
    let after_look = h.next(hold, Done::Base(bases::Done::Looked { hook: true }));
    let Op::Base { operation, .. } = &after_look else { panic!("{after_look:?}") };
    assert_eq!(base_name(operation), "copy");
    h.next(hold, Done::Succeeded);
    h.next(hold, Done::Succeeded);
    let ready = h.step(Event::Done { owner: hold, done: Done::Succeeded });
    assert_eq!(answered(&ready), Some("Ready"), "{ready:?}");
    hold
}

/// An update to `head` whose look finds no hook: its hold, and what the domain asks, which is
/// its `Retire` unless a copy of the base is in flight.
fn without_hook(h: &mut Harness, client: u64, head: u8) -> (Token, List<Request>) {
    let hold = looking(h, client, head);
    let asked = h.step(Event::Done { owner: hold, done: Done::Base(bases::Done::Looked { hook: false }) });
    (hold, asked)
}

/// The update's hook passed and its check found nothing: what the domain asks next.
fn checked(h: &mut Harness, hold: Token) -> List<Request> {
    let check = h.one(Event::Place { hold, hook: WarmHook::Passed });
    let Request::Io { op: Op::Base { operation, .. }, .. } = &check else { panic!("{check:?}") };
    assert_eq!(base_name(operation), "check");
    h.step(Event::Done { owner: hold, done: Done::Base(bases::Done::Checked { files: Box::new([]), cut: false }) })
}

fn place_of(head: u8) -> Operation {
    Operation::Place { remote: remote(b"b"), head: commit(head), when: 0 }
}

/// The operations the requests ask of `hold`'s base, in order.
fn base_asked(requests: &List<Request>, hold: Token) -> List<&Operation> {
    let mut asked = List::uncapped();
    for request in requests {
        if let Request::Io { owner, op: Op::Base { operation, .. }, .. } = request
            && *owner == hold
        {
            asked.push(&**operation).expect("room for each operation");
        }
    }
    asked
}

/// The kinds of the operations the requests ask of a workspace hold.
fn workspace_asked(requests: &List<Request>, hold: Token) -> List<Kind> {
    let mut asked = List::uncapped();
    for request in requests {
        if let Request::Io { owner, op, .. } = request
            && *owner == hold
        {
            asked.push(op.kind()).expect("room for each operation");
        }
    }
    asked
}

/// The head the one copy the requests ask of `hold` is of.
fn copy_asked(requests: &List<Request>, hold: Token) -> Commit {
    let mut found = None;
    for request in requests {
        if let Request::Io { owner, op: Op::CopyBase { head, .. }, .. } = request
            && *owner == hold
        {
            assert!(found.replace(*head).is_none(), "one copy: {requests:?}");
        }
    }
    found.expect("a copy asked")
}

/// What an update answered in `requests`, named: its `Warmed` or its `Placed`.
fn answered(requests: &List<Request>) -> Option<&'static str> {
    for request in requests {
        match request {
            Request::Warmed { warmed, .. } => {
                return Some(match warmed {
                    Warmed::Ready { .. } => "Ready",
                    Warmed::NoHook { .. } => "NoHook",
                    Warmed::Refused { .. } => "Refused",
                    Warmed::Failed { .. } => "Failed",
                    Warmed::Aborted { .. } => "Aborted",
                });
            }
            Request::Placed { placed, .. } => {
                return Some(match placed {
                    bases::Placed::Warmed { .. } => "Placed",
                    bases::Placed::Discarded { .. } => "Discarded",
                    bases::Placed::Differs { .. } => "Differs",
                    bases::Placed::Failed { .. } => "PlaceFailed",
                    bases::Placed::Aborted { .. } => "PlaceAborted",
                });
            }
            Request::Io { .. }
            | Request::Held { .. }
            | Request::Prepared { .. }
            | Request::CopyFailed { .. }
            | Request::DependencyLanded { .. }
            | Request::CheckOfferWay { .. }
            | Request::AdmitPush { .. }
            | Request::TellDocuments { .. }
            | Request::AskFiles { .. }
            | Request::FilesHanded { .. }
            | Request::WithdrawAdmission { .. }
            | Request::Results { .. }
            | Request::ResultsEnd { .. }
            | Request::Pushed { .. }
            | Request::Saved { .. }
            | Request::Released { .. }
            | Request::PreMerge { .. }
            | Request::PreMergeNote { .. }
            | Request::Cancel { .. } => {}
        }
    }
    None
}

fn base_name(operation: &Operation) -> &'static str {
    match operation {
        Operation::Look { .. } => "look",
        Operation::Copy { .. } => "copy",
        Operation::Make { .. } => "make",
        Operation::CheckOut { .. } => "check out",
        Operation::Contents { .. } => "contents",
        Operation::Check { .. } => "check",
        Operation::Pack { .. } => "pack",
        Operation::Place { .. } => "place",
        Operation::Discard => "discard",
        Operation::Retire => "retire",
    }
}

/// The copy-failed lines in `requests`, by client.
fn told(requests: &List<Request>) -> List<(Token, &[u8])> {
    let mut told = List::uncapped();
    for request in requests {
        if let Request::CopyFailed { client, detail } = request {
            told.push((*client, &**detail)).expect("room for each line");
        }
    }
    told
}

#[test]
fn a_place_waits_for_the_copy_in_flight_and_is_asked_once_it_has_ended() {
    let mut h = based();
    let copy_hold = copying(&mut h, 1, b"w1");
    let update = ready_update(&mut h, 2, NEW);
    let asked = checked(&mut h, update);
    assert!(asked.is_empty(), "no Place while a copy reads the base: {asked:?}");
    assert_eq!(&*heads(&h), &[commit(OLD)]);
    let ended = h.step(Event::Done { owner: copy_hold, done: Done::Succeeded });
    assert_eq!(base_asked(&ended, update).as_slice(), &[&place_of(NEW)], "the Place follows the copy's end");
    assert_eq!(workspace_asked(&ended, copy_hold).as_slice(), &[Kind::Fetch], "and the copy's hold goes on");
}

#[test]
fn a_retire_waits_for_the_copy_in_flight_and_is_asked_once_it_has_ended() {
    let mut h = based();
    let copy_hold = copying(&mut h, 1, b"w1");
    let (update, asked) = without_hook(&mut h, 2, NEW);
    assert!(asked.is_empty(), "no Retire while a copy reads the base: {asked:?}");
    assert_eq!(&*heads(&h), &[commit(OLD)], "the head without the hook has not retired it yet");
    let ended = h.step(Event::Done { owner: copy_hold, done: Done::Succeeded });
    assert_eq!(base_asked(&ended, update).as_slice(), &[&Operation::Retire]);
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("NoHook"), "{ended:?}");
    assert!(heads(&h).is_empty());
}

#[test]
fn a_copy_asked_while_a_place_runs_waits_and_copies_the_new_base_at_its_new_head() {
    let mut h = based();
    let update = ready_update(&mut h, 1, NEW);
    assert_eq!(base_asked(&checked(&mut h, update), update).as_slice(), &[&place_of(NEW)], "no copy reads: it runs");
    let copier = waiting(&mut h, 2, b"w1");
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("Placed"));
    assert_eq!(copy_asked(&ended, copier), commit(NEW), "the copy is of the base then in place");
    assert_eq!(&*heads(&h), &[commit(NEW)]);
}

#[test]
fn a_copy_asked_while_a_place_waits_waits_too_though_copies_are_in_flight() {
    let mut h = based();
    let first = copying(&mut h, 1, b"w1");
    let update = ready_update(&mut h, 2, NEW);
    assert!(checked(&mut h, update).is_empty());
    let second = waiting(&mut h, 3, b"w2");
    let ended = h.step(Event::Done { owner: first, done: Done::Succeeded });
    assert_eq!(base_asked(&ended, update).as_slice(), &[&place_of(NEW)]);
    assert!(workspace_asked(&ended, second).is_empty(), "the second copy passes no waiting move: {ended:?}");
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(copy_asked(&ended, second), commit(NEW));
}

#[test]
fn a_copy_asked_while_a_retire_waits_or_runs_finds_the_base_gone_and_is_cloned() {
    let mut h = based();
    let (update, asked) = without_hook(&mut h, 1, NEW);
    assert_eq!(base_asked(&asked, update).as_slice(), &[&Operation::Retire], "no copy reads: the Retire runs");
    let copier = waiting(&mut h, 2, b"w1");
    assert_eq!(&*heads(&h), &[commit(OLD)]);
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("NoHook"));
    assert_eq!(workspace_asked(&ended, copier).as_slice(), &[Kind::Clone], "the repository is left to a clone");
    assert!(told(&ended).is_empty(), "and nothing is told");
}

#[test]
fn a_failed_place_leaves_the_repository_to_a_clone_once_its_retire_has_ended() {
    let mut h = based();
    let update = ready_update(&mut h, 1, NEW);
    assert_eq!(base_asked(&checked(&mut h, update), update).as_slice(), &[&place_of(NEW)]);
    let copier = waiting(&mut h, 2, b"w1");
    let retiring = h.step(Event::Done { owner: update, done: failed(Fault::Broken) });
    assert_eq!(base_asked(&retiring, update).as_slice(), &[&Operation::Retire]);
    assert!(workspace_asked(&retiring, copier).is_empty(), "the moves have not ended");
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("PlaceFailed"));
    assert_eq!(workspace_asked(&ended, copier).as_slice(), &[Kind::Clone]);
    assert!(heads(&h).is_empty());
}

#[test]
fn a_waiting_copy_whose_hold_is_aborted_ends_aborted_at_once() {
    let mut h = based();
    let update = ready_update(&mut h, 1, NEW);
    assert_eq!(base_asked(&checked(&mut h, update), update).as_slice(), &[&place_of(NEW)]);
    let copier = waiting(&mut h, 2, b"w1");
    let aborted = h.one(Event::Abort { hold: copier });
    assert_eq!(prepared(aborted), Prepared::Aborted);
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("Placed"));
    assert!(workspace_asked(&ended, copier).is_empty(), "nothing is asked of the aborted hold: {ended:?}");
}

#[test]
fn a_waiting_update_aborted_is_discarded_with_its_base_as_it_was_and_the_copies_go_on() {
    let mut h = based();
    let first = copying(&mut h, 1, b"w1");
    let update = ready_update(&mut h, 2, NEW);
    assert!(checked(&mut h, update).is_empty());
    let second = waiting(&mut h, 3, b"w2");
    let aborted = h.step(Event::Abort { hold: update });
    assert_eq!(base_asked(&aborted, update).as_slice(), &[&Operation::Discard]);
    assert_eq!(copy_asked(&aborted, second), commit(OLD), "the base as it was");
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("PlaceAborted"));
    assert_eq!(&*heads(&h), &[commit(OLD)]);
    h.step(Event::Done { owner: first, done: Done::Succeeded });
}

/// Time passes beyond the deadline of an operation asked now.
fn pass_a_deadline(h: &mut Harness) {
    h.env.now = h.env.now.saturating_add(h.env.limits.local_timeout).saturating_add(Duration::from_secs(1));
}

#[test]
fn a_place_whose_deadline_passed_while_it_waited_is_never_asked_and_its_update_is_discarded() {
    let mut h = based();
    let copy_hold = copying(&mut h, 1, b"w1");
    let update = ready_update(&mut h, 2, NEW);
    assert!(checked(&mut h, update).is_empty());
    pass_a_deadline(&mut h);
    let ended = h.step(Event::Done { owner: copy_hold, done: Done::Succeeded });
    assert_eq!(base_asked(&ended, update).as_slice(), &[&Operation::Discard], "the wait used up the Place's time");
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("Discarded"));
    assert_eq!(&*heads(&h), &[commit(OLD)]);
}

#[test]
fn a_retire_whose_deadline_passed_while_it_waited_is_never_asked_and_leaves_the_base_to_the_next_update() {
    let mut h = based();
    let copy_hold = copying(&mut h, 1, b"w1");
    let (update, asked) = without_hook(&mut h, 2, NEW);
    assert!(asked.is_empty());
    pass_a_deadline(&mut h);
    let ended = h.step(Event::Done { owner: copy_hold, done: Done::Succeeded });
    assert_eq!(answered(&ended), Some("NoHook"));
    assert!(base_asked(&ended, update).is_empty(), "no Retire: {ended:?}");
    assert_eq!(&*heads(&h), &[commit(OLD)]);
}

#[test]
fn a_copy_whose_deadline_passed_while_it_waited_is_never_asked_and_counts_as_failed() {
    let mut h = based();
    let update = ready_update(&mut h, 1, NEW);
    assert_eq!(base_asked(&checked(&mut h, update), update).as_slice(), &[&place_of(NEW)]);
    let copier = waiting(&mut h, 2, b"w1");
    pass_a_deadline(&mut h);
    let ended = h.step(Event::Done { owner: update, done: Done::Succeeded });
    assert_eq!(workspace_asked(&ended, copier).as_slice(), &[Kind::Clone], "nothing set aside: only a clone");
    let lines = told(&ended);
    let [(client, detail)] = lines.as_slice() else { panic!("one line: {ended:?}") };
    assert_eq!(*client, Token::new(2));
    assert!(detail.starts_with(b"copy: TimedOut (workspace "), "{detail:?}");
    assert!(skein_lib::bytes::find(detail, b"repository 0 b").is_some(), "{detail:?}");
}

#[test]
fn a_failed_copy_is_told_and_followed_by_a_clone_and_an_unreduced_check_out() {
    let mut h = based();
    let hold = copying(&mut h, 1, b"w1");
    let ended = h.step(Event::Done { owner: hold, done: failed(Fault::Broken) });
    assert_eq!(workspace_asked(&ended, hold).as_slice(), &[Kind::Clone]);
    let lines = told(&ended);
    let [(client, detail)] = lines.as_slice() else { panic!("one line: {ended:?}") };
    assert_eq!(*client, Token::new(1));
    assert!(detail.starts_with(b"copy: Broken (workspace "), "{detail:?}");
    let fetch = h.next(hold, Done::Succeeded);
    assert_eq!(fetch.kind(), Kind::Fetch);
    let check_out = h.next(hold, Done::Fetched { commit: commit(1) });
    assert_eq!(flags(&check_out), (true, false, false));
}

#[test]
fn an_abort_that_ends_a_copy_is_neither_cloned_nor_told() {
    let mut h = based();
    let hold = copying(&mut h, 1, b"w1");
    let cancel = h.one(Event::Abort { hold });
    let Request::Cancel { .. } = cancel else { panic!("the copy is cancelled: {cancel:?}") };
    let ended = h.step(Event::Done { owner: hold, done: failed(Fault::Cancelled) });
    assert!(told(&ended).is_empty());
    assert!(workspace_asked(&ended, hold).is_empty(), "no Clone: {ended:?}");
    let [Request::Prepared { prepared, .. }] = ended.as_slice() else { panic!("the prepare ends: {ended:?}") };
    assert_eq!(*prepared, Prepared::Aborted);
}

/// `(clean, keep_ignored, copied_index)` of a check out.
fn flags(op: &Op) -> (bool, bool, bool) {
    let Op::CheckOut { clean, keep_ignored, copied_index, .. } = op else { panic!("a check out: {op:?}") };
    (*clean, *keep_ignored, *copied_index)
}

#[test]
fn a_copied_saved_start_checks_out_clean_keeping_ignored_files_with_the_copied_index() {
    let mut h = based();
    let mut repo = repository(b"b", false);
    repo.start = Start::Saved { branch: bytes(b"saved/1") };
    let (hold, make) = h.begin(1, Spec { bases: true, ..spec(b"saved", Box::new([repo])) });
    assert_eq!(make.kind(), Kind::Make);
    assert_eq!(h.next(hold, Done::Succeeded).kind(), Kind::CopyBase);
    assert_eq!(h.next(hold, Done::Succeeded).kind(), Kind::Fetch);
    let check_out = h.next(hold, Done::Fetched { commit: commit(5) });
    assert_eq!(flags(&check_out), (true, true, true));
}

#[test]
fn a_merges_check_outs_after_the_first_keep_ignored_files_and_leave_the_index_alone() {
    let mut h = Harness::new(MERGES);
    let kept = Kept { remote: remote(b"a"), head: commit(OLD), when: 1 };
    h.domain.restore_bases(Box::new([kept]), Copies::Bytes);
    let (hold, make) = h.prepare(1, Spec { bases: true, ..merged_spec(&[commit(7)]) });
    assert_eq!(make.kind(), Kind::Make);
    let copy = h.next(hold, Done::Succeeded);
    let Op::CopyBase { by, head, .. } = copy else { panic!("{copy:?}") };
    assert_eq!((by, head), (Copies::Bytes, commit(OLD)));
    assert_eq!(h.next(hold, Done::Succeeded).kind(), Kind::Fetch);
    let head_fetch = h.replaced(hold, commit(1));
    assert_eq!(head_fetch.kind(), Kind::Fetch);
    let first = h.next(hold, Done::Fetched { commit: commit(7) });
    assert_eq!(flags(&first), (true, true, true), "the base's check out refreshes the copied index");
    assert_eq!(h.next(hold, Done::Succeeded).kind(), Kind::IsAncestor);
    assert_eq!(h.next(hold, Done::IsAncestor { contains: false }).kind(), Kind::Merge);
    assert_eq!(h.next(hold, Done::Merged).kind(), Kind::Commit);
    let merged = h.next(hold, Done::Committed { commit: commit(12) });
    assert_eq!(flags(&merged), (true, true, false), "the merged head keeps ignored files, the index not reduced again");
}

#[test]
fn a_design_deliverys_check_out_keeps_the_copied_repositorys_ignored_files() {
    let mut h = Harness::new(MERGES);
    let kept = Kept { remote: remote(b"a"), head: commit(OLD), when: 1 };
    h.domain.restore_bases(Box::new([kept]), Copies::Clone);
    let repo = Repository { landing: Some(bytes(b"main")), ..repository(b"a", true) };
    let hold = h.ready(1, Spec { bases: true, ..spec(b"design", Box::new([repo])) });
    h.one(Event::Push { way: None, hold, message: message() });
    let Op::Fetch { .. } = h.next(hold, Done::Committed { commit: commit(11) }) else { panic!("design tip") };
    let Op::IsAncestor { .. } = h.next(hold, Done::Fetched { commit: commit(12) }) else { panic!("compare") };
    let Op::Merge { .. } = h.next(hold, Done::IsAncestor { contains: false }) else { panic!("design merge") };
    let Op::Commit { .. } = h.next(hold, Done::Merged) else { panic!("merged commit") };
    let checkout = h.next(hold, Done::Committed { commit: commit(13) });
    assert_eq!(flags(&checkout), (true, true, false));
}

/// Answer each operation of `hold`'s prepare in turn, from `first`, until it ends: the operations asked.
fn drive(h: &mut Harness, hold: Token, first: Op) -> List<Op> {
    let mut asked = List::uncapped();
    let mut op = first;
    for _ in 0..24_u32 {
        let done = if let Op::Fetch { want, .. } = &op {
            match want {
                Want::Commit { commit } => Done::Fetched { commit: *commit },
                Want::Branch { .. } | Want::Default => Done::Fetched { commit: commit(1) },
            }
        } else {
            Done::Succeeded
        };
        asked.push(op).expect("room for each operation");
        let request = h.one(Event::Done { owner: hold, done });
        if let Request::Io { op: next, .. } = request {
            op = next;
            continue;
        }
        let Request::Prepared { prepared: Prepared::Ready { .. }, .. } = request else {
            panic!("the prepare goes on: {request:?}")
        };
        return asked;
    }
    panic!("the prepare ends: {asked:?}")
}

/// The flags of each check out among `asked`.
fn check_outs(asked: &List<Op>) -> List<(bool, bool, bool)> {
    let mut found = List::uncapped();
    for op in asked {
        if op.kind() == Kind::CheckOut {
            found.push(flags(op)).expect("room for each check out");
        }
    }
    found
}

/// Whether `asked` holds an operation of `kind`.
fn asks(asked: &List<Op>, kind: Kind) -> bool {
    for op in asked {
        if op.kind() == kind {
            return true;
        }
    }
    false
}

fn chat() -> Spec {
    let copy = Repository {
        copy: true,
        admit: true,
        push: Some(bytes(b"copy")),
        save: Some(bytes(b"copy")),
        expected: Some(commit(1)),
        offer: Some(crate::OfferTarget { branch: bytes(b"offer"), expected: Some(commit(2)) }),
        ..repository(b"a", true)
    };
    Spec { bases: true, ..spec(b"chat", Box::new([copy])) }
}

#[test]
fn a_chats_copy_is_copied_when_first_made_and_its_later_turn_takes_its_workspace() {
    let mut h = Harness::new(LIMITS);
    let kept = Kept { remote: remote(b"a"), head: commit(OLD), when: 1 };
    h.domain.restore_bases(Box::new([kept]), Copies::Clone);
    let (hold, make) = h.prepare(1, chat());
    assert_eq!(make.kind(), Kind::Make);
    let first = drive(&mut h, hold, make);
    assert!(asks(&first, Kind::CopyBase) && !asks(&first, Kind::Clone), "copied where first made");
    assert_eq!(check_outs(&first).as_slice(), &[(true, true, true)]);
    h.one(Event::Release { hold });
    h.facts();

    let (hold, op) = h.begin(2, chat());
    assert_eq!(h.facts().get(0), Some(&Fact::Held { client: Token::new(2), cached: Cached::Reused }));
    let later = drive(&mut h, hold, op);
    for kind in [Kind::Make, Kind::Clone, Kind::CopyBase] {
        assert!(!asks(&later, kind), "the later turn takes its workspace as it is: {kind:?}");
    }
    assert_eq!(check_outs(&later).as_slice(), &[(true, true, false)]);
}
