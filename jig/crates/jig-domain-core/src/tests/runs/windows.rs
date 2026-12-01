use crate::engine::{Peer, Request};
use crate::tests::new_core;
use crate::tests::*;
use jig_domain_link::{Form, Scheme};

fn window_core(resume_bytes: u32) -> Core {
    let mut config = config(1);
    config.settings.resume_bytes = resume_bytes;
    let mut core = new_core(config, &limits()).expect("fixture core configuration");
    core.begin_transcript(1, 1, None);
    window(&mut core).window = Some((1, 1));
    core
}

fn window(core: &mut Core) -> &mut Transcript {
    core.runs.transcript_mut(1).expect("begun window")
}

fn resumed(core: &mut Core) -> Box<[Box<[u8]>]> {
    let transcript = core.runs.take_transcript(1).expect("loaded window");
    core.resumed_turns(transcript)
}

fn append(core: &mut Core, number: u32, body: &[u8]) {
    assert!(core.append_transcript(
        1,
        TurnRecord {
            task: 1,
            attempt: 1,
            turn: number,
            spent: 0,
            read: None,
            opens_window: number == 1,
            at: Wall::EPOCH,
            transcript: body.into(),
        },
        Some(body.into()),
    ));
}

#[test]
fn many_one_byte_turns_start_fresh_when_their_lengths_pass_the_limit() {
    let mut core = window_core(200);
    for number in 1..=40 {
        append(&mut core, number, b"a");
    }
    assert!(!core.transcript_oversized(1));
    assert_eq!(window(&mut core).turns.len(), 40);
    append(&mut core, 41, b"b");
    assert!(core.transcript_oversized(1));
    assert_eq!(window(&mut core).turns.len(), 40);
    assert!(resumed(&mut core).is_empty());
}

#[test]
fn empty_turns_count_their_lengths_and_resume_in_order() {
    let mut core = window_core(9);
    append(&mut core, 1, b"");
    append(&mut core, 2, b"a");
    assert_eq!(resumed(&mut core).as_ref(), [Box::<[u8]>::from(&b""[..]), Box::from(&b"a"[..])]);
}

#[test]
fn an_oversized_resume_turn_keeps_its_text_independently() {
    let mut core = window_core(8);
    append(&mut core, 1, b"abcdefgh");
    let tail = read_brief_part(
        &core,
        BriefTextLimits { parts: 1, read_bytes: 64, brief_bytes: 64 },
        1,
        BriefPart::TranscriptTail,
    )
    .expect("window tail");
    assert_eq!(tail.as_ref(), b"abcdefgh");
}

#[test]
fn a_limit_smaller_than_a_length_retains_no_turn() {
    let mut core = window_core(3);
    append(&mut core, 1, b"");
    assert!(core.transcript_oversized(1));
    assert!(window(&mut core).turns.is_empty());
}

fn tail(core: &Core, bytes: u32) -> Box<[u8]> {
    read_brief_part(
        core,
        BriefTextLimits { parts: 1, read_bytes: bytes, brief_bytes: 256 },
        1,
        BriefPart::TranscriptTail,
    )
    .expect("rendered tail")
}

#[test]
fn a_fresh_brief_keeps_whole_newest_texts_under_its_own_budget() {
    assert_fresh_brief_tail(false);
}

#[test]
fn a_cut_page_finishes_a_fresh_brief_with_its_tail() {
    assert_fresh_brief_tail(true);
}

fn assert_fresh_brief_tail(cut: bool) {
    use jig_domain_contract::parts;
    let (mut core, mut limits) = super::briefs::tree_with_sections(&[1], limits().brief);
    limits.brief_core_budgets.tail = 90;
    limits.brief_core_budgets.task = 128;
    core.settings.configured_mut().tail_bytes = 90;
    core.settings.current_mut().test_charter_mut(1).policy.resume = cut;
    send_task(&mut core, &limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    let context = core.tasks.run_context(1).unwrap();
    core.preparation.keep_context(1, context);
    crate::routing::run::preparation::begin(&mut core, 1).expect("fixture attempt");
    core.begin_transcript(1, 1, None);
    window(&mut core).window = Some((1, 1));
    let (load, expected) = if cut {
        (engine_store::Answer::Cut { turn: cut_turn(1, 1, true), bytes: 1, more: false }, Box::from(CUT_TURN_TEXT))
    } else {
        for (number, body) in [(1, [b'a'; 40]), (2, [b'b'; 40]), (3, [b'c'; 40])] {
            append(&mut core, number, &body);
        }
        let mut expected = [b'c'; 80];
        expected.get_mut(..40).unwrap().fill(b'b');
        assert_eq!(tail(&core, 90).as_ref(), expected);
        (
            engine_store::Answer::Rows(engine_store::Rows::Turns { turns: Box::new([]), more: false }),
            Box::<[u8]>::from(expected),
        )
    };
    let mut out = finish_window(&mut core, &limits, 1, load);
    for _ in 0..limits.notes.scopes {
        let mut owner = None;
        for request in &out {
            if let Output::Port(Request::Held(held)) = request
                && let Peer::Store(engine_store::Out::Load { load: loaded, range: engine_store::Range::Notes(_) }) =
                    held
            {
                owner = Some(*loaded);
            }
        }
        let Some(owner) = owner else { break };
        {
            out = watch_store_outputs(&mut core, &limits, point_answer(owner, None, false));
        }
    }
    let mut tail_claim = None;
    for request in &out {
        if let Output::Port(Request::Ask(
            jig_domain_contract::Connector(1),
            contract::Ask::Parts(parts::Ask::Plan(plan)),
        )) = request
        {
            // The task's required text precedes the required tail.
            tail_claim = plan.core.get(1);
        }
    }
    let tail_claim = tail_claim.expect("planned tail claim");
    assert_eq!((tail_claim.size, tail_claim.limit), (u32::try_from(expected.len()).unwrap(), 90));
    core.lifecycle.set_settling_for_test(true); // Inspect the brief before it advances to the run.
    watch_connector_outputs(
        &mut core,
        &limits,
        1,
        contract::Up::Parts(parts::Up::Planned { task: 1, sections: Box::new([]), workspace: parts::Workspace::None }),
    );
    let Some(crate::routing::run::briefs::Sections::Complete { order: sections, .. }) =
        core.preparation.sections().get(&1)
    else {
        panic!("completed brief")
    };
    for section in sections {
        if let brief::GatherPlaced::Core { kind: brief::Core::TranscriptTail, text } = section {
            assert_eq!(text.as_ref(), expected.as_ref());
            return;
        }
    }
    panic!("fresh brief keeps its tail");
}

#[test]
fn a_missing_rendering_is_a_readable_line() {
    let mut core = window_core(256);
    assert!(core.append_transcript(
        1,
        TurnRecord {
            task: 1,
            attempt: 1,
            turn: 1,
            spent: 0,
            read: None,
            opens_window: true,
            at: Wall::EPOCH,
            transcript: Box::from(&[0xff, 0x80][..]),
        },
        None
    ));
    assert_eq!(tail(&core, 128).as_ref(), b"[a turn not readable as text]\n");
}

#[test]
fn an_oversized_text_and_a_smaller_read_keep_utf8_suffixes_within_the_bound() {
    let mut core = window_core(256);
    core.settings.configured_mut().tail_bytes = 26;
    // The 7-byte suffix starts in the middle of the first é.
    append(&mut core, 1, "some earlier words éééé".as_bytes());
    let text = tail(&core, 128);
    assert_eq!(text.as_ref(), "[earlier text cut]\nééé".as_bytes());
    assert!(text.len() <= 26);
    let text = tail(&core, 24);
    assert_eq!(text.as_ref(), "[earlier text cut]\néé".as_bytes());
    assert!(text.len() <= 24);
    assert_eq!(resumed(&mut core).as_ref(), [Box::<[u8]>::from("some earlier words éééé".as_bytes())]);
}

fn closed_window() -> (Core, Limits) {
    let (mut core, limits) = watch_core();
    core.settings.current_mut().test_charter_mut(1).policy.resume = true;
    core.counters.deployment.runs = 7;
    let proof = core.runs.proof_mut(1).unwrap();
    proof.endpoint = Some(1);
    proof.window = Some(CurrentWindow { attempt: 1, turn: 1, closed: true });
    core.begin_transcript(1, 1, Some((1, 1)));
    (core, limits)
}

#[test]
fn beginning_a_transcript_keeps_its_windows_closed_flag() {
    let (core, _) = closed_window();
    let transcript = core.runs.transcript(1).unwrap();
    assert!(transcript.closed);
    assert_eq!(transcript.window, Some((1, 1)));
}

fn assert_closed_prepares(tail_bytes: u32, body: &[u8], expected_tail: &[u8]) {
    let (core, limits) = closed_window();
    assert_prepares(core, &limits, tail_bytes, body, expected_tail, false, Some(tasks::Fresh::Closed));
}

fn assert_prepares(
    mut core: Core,
    limits: &Limits,
    tail_bytes: u32,
    body: &[u8],
    expected_tail: &[u8],
    resume: bool,
    fresh: Option<tasks::Fresh>,
) {
    core.settings.configured_mut().tail_bytes = tail_bytes;
    let tries = core.tasks.task(1).unwrap().tries();
    let refusals = core.tasks.task(1).unwrap().run().unwrap().refusals;
    runs::run_choice::host(&mut core, limits, Token::new(7), &[b"scripted"]);
    let mut accounts_out = Queue::uncapped();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits.accounts };
    accounts::step(&mut core.accounts, &env, accounts::Event::Want, &mut accounts_out);
    while accounts_out.pop().is_some() {}
    accounts::step(
        &mut core.accounts,
        &env,
        accounts::Event::Component(accounts::FromComponent::Granted {
            form: Form::Credential(Scheme::Bearer),
            account: 1,
            generation: 1,
            valid: Duration::from_secs(60),
        }),
        &mut accounts_out,
    );
    send_task(&mut core, limits, tasks::Event::Prepare { reply_to: ReplyTo::new(Token::new(1)), task: 1 });
    core.preparation.keep_context(1, core.tasks.run_context(1).unwrap());
    crate::routing::run::preparation::begin(&mut core, 1).expect("fixture attempt");
    let turn = match core.runs.transcript(1).unwrap().last {
        Some((_, turn)) => turn.checked_add(1).expect("fixture turn"),
        None => 1,
    };
    append(&mut core, turn, body);
    assert_eq!(tail(&core, tail_bytes).as_ref(), expected_tail);
    let out = super::briefs::plan_fixture(&mut core, limits, 1);
    let mut prepared = false;
    let mut began = false;
    for request in &out {
        if let Some(Assignment { run, transcript, conversation, attempt, .. }) =
            super::briefs::agent_assignment(request)
        {
            assert_eq!(run.policy.resume, resume);
            assert_eq!(!transcript.is_empty(), resume);
            assert_eq!(*conversation, if resume { 1 } else { *attempt });
            prepared = true;
        }
        if let Output::Port(Request::Write(Write::Save(Record::Tasks(tasks::Stored::Activity(row))))) = request
            && let tasks::Line::RunBegan { fresh: why, .. } = &row.line
        {
            assert_eq!(*why, fresh, "the claim keeps why before the proof is replaced");
            began = true;
        }
    }
    assert!(prepared && began, "window prepares and claims a run");
    assert_eq!(core.runs.proof(1).unwrap().window.is_some(), resume);
    assert_eq!(core.runs.proof(1).unwrap().endpoint, Some(1));
    assert_eq!(core.tasks.task(1).unwrap().tries(), tries);
    assert_eq!(core.tasks.task(1).unwrap().run().unwrap().refusals, refusals);
}

fn open_window() -> (Core, Limits) {
    let (mut core, limits) = watch_core();
    core.settings.current_mut().test_charter_mut(1).policy.resume = true;
    core.counters.deployment.runs = 7;
    let proof = core.runs.proof_mut(1).unwrap();
    proof.window = Some(CurrentWindow { attempt: 1, turn: 1, closed: false });
    core.begin_transcript(1, 1, Some((1, 1)));
    (core, limits)
}

#[test]
fn a_window_without_an_endpoint_uses_the_main_providers_previous_source_kind() {
    for (previous, resume) in [(Some(accounts::Kind::Program), false), (Some(accounts::Kind::Key), true), (None, false)]
    {
        let (mut core, mut limits) = open_window();
        limits.accounts.accounts = 2;
        core.accounts = accounts::Domain::new(&limits.accounts, core.settings.configured().llm_providers.clone());
        restore_key_account(&mut core, &limits, 0, 1, 1);
        if let Some(kind) = previous {
            runs::run_choice::account(
                &mut core,
                &limits,
                accounts::Event::Restore {
                    record: accounts::Stored::Account {
                        number: 1,
                        provider: 1,
                        holder: accounts::Holder::Party(2),
                        place: 0,
                        list: None,
                        uses: None,
                        subject: Box::new([]),
                        display: Box::new([]),
                    },
                },
            );
            runs::run_choice::account(
                &mut core,
                &limits,
                accounts::Event::Restore {
                    record: accounts::Stored::Source {
                        account: 1,
                        number: 2,
                        place: 0,
                        kind,
                        name: b"previous".as_slice().into(),
                        held: None,
                    },
                },
            );
            if kind == accounts::Kind::Program {
                runs::run_choice::account(
                    &mut core,
                    &limits,
                    accounts::Event::Restore {
                        record: accounts::Stored::Issued {
                            number: 2,
                            holder: accounts::Holder::Party(2),
                            name: b"previous".as_slice().into(),
                            signed_out: false,
                        },
                    },
                );
            }
            assert_eq!(core.accounts.source(2).unwrap().kind, kind);
        } else {
            assert!(core.accounts.source(2).is_none(), "previous source was removed");
        }
        let proof = core.runs.proof_mut(1).unwrap();
        assert_eq!(proof.endpoint, None);
        // The first binding belongs to an alternative, not the main model.
        proof.accounts = Box::new([
            authority::AccountBinding { provider: 2, account: 0, source: 1 },
            authority::AccountBinding { provider: 1, account: 1, source: 2 },
        ]);
        assert_prepares(
            core,
            &limits,
            128,
            b"saved window",
            b"saved window",
            resume,
            if resume { None } else { Some(tasks::Fresh::Moved) },
        );
    }
}

#[test]
fn a_window_without_an_endpoint_or_main_provider_binding_starts_fresh() {
    let (mut core, limits) = open_window();
    core.runs.proof_mut(1).unwrap().accounts =
        Box::new([authority::AccountBinding { provider: 2, account: 0, source: 1 }]);
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, Some(tasks::Fresh::Moved));
}

#[test]
fn a_move_found_at_activation_still_prevents_resume_at_the_claim() {
    let (mut core, limits) = open_window();
    core.runs.proof_mut(1).unwrap().endpoint = Some(1);
    window(&mut core).moved = true;
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, Some(tasks::Fresh::Moved));
}

#[test]
fn a_move_found_only_at_the_claim_prevents_resume() {
    let (mut core, limits) = open_window();
    core.runs.proof_mut(1).unwrap().endpoint = Some(2);
    assert!(!window(&mut core).moved);
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, Some(tasks::Fresh::Moved));
}

#[test]
fn a_closed_window_within_the_limit_prepares_without_resuming() {
    assert_closed_prepares(128, b"closed text", b"closed text");
}

#[test]
fn a_closed_tail_keeps_newest_text_within_its_budget() {
    let (mut core, _) = closed_window();
    core.settings.configured_mut().tail_bytes = 4;
    append(&mut core, 1, b"old");
    append(&mut core, 2, b"tail");
    assert_eq!(tail(&core, 4).as_ref(), b"tail");
    assert!(resumed(&mut core).is_empty());
}

// domain/engine/executors-transcripts.md 1: the cut marker takes 19 bytes; this budget cannot carry it.
const TINY_TAIL: u32 = 8;

#[test]
fn a_closed_tail_needing_a_cut_omits_text_without_marker_room() {
    assert_closed_prepares(TINY_TAIL, b"text that needs cutting", b"");
}

#[test]
fn a_short_whole_closed_tail_fits_below_the_marker_size() {
    assert_closed_prepares(TINY_TAIL, b"fits all", b"fits all");
}

// domain/engine/executors-transcripts.md, 1: a mark crosses even a claim that committed no window.
#[test]
fn beginning_a_crossed_claims_transcript_without_a_window_keeps_it_fresh() {
    let (mut core, _) = core();
    let mut proof = RunProof::claimed(1, 1, 1, None, fleet::HostKind::Worker);
    proof.crossed = true;
    core.runs.seed_proof(1, proof);
    core.begin_transcript(1, 1, None);
    let transcript = core.runs.transcript(1).unwrap();
    assert!(transcript.closed, "a crossed claim cannot resume even without a window");
    assert_eq!(transcript.window, None);
}

fn cut_turn(attempt: u64, number: u32, opens_window: bool) -> TurnRecord {
    TurnRecord {
        task: 1,
        attempt,
        turn: number,
        spent: 0,
        read: None,
        opens_window,
        at: Wall::EPOCH,
        transcript: Box::new([]),
    }
}

#[test]
fn cut_turns_keep_their_length_and_place_without_resuming() {
    let (mut core, limits) = open_window();
    core.runs.proof_mut(1).unwrap().endpoint = Some(1);
    assert!(core.append_cut_transcript(1, cut_turn(1, 1, true), 4096));
    assert_prepares(core, &limits, 128, b"after", b"[a turn too large to load]\nafter", false, Some(tasks::Fresh::Cut));
    for bytes in [1, 4096] {
        let mut core = window_core(256);
        for turn in [cut_turn(1, 2, false), cut_turn(1, 1, false), cut_turn(0, 1, true), cut_turn(2, 1, true)] {
            assert!(!core.append_cut_transcript(1, turn, bytes));
            assert_eq!(window(&mut core).bytes, 0);
        }
        assert!(!core.append_cut_transcript(1, cut_turn(1, 1, true), u64::MAX));
        assert!(core.append_cut_transcript(1, cut_turn(1, 1, true), bytes));
        assert!(window(&mut core).cut);
        assert_eq!(window(&mut core).bytes, bytes + 4);
        assert_eq!(window(&mut core).last, Some((1, 1)));
        assert!(window(&mut core).turns.is_empty());
        assert_eq!(tail(&core, 128).as_ref(), CUT_TURN_TEXT);
        assert!(!core.append_cut_transcript(1, cut_turn(1, 1, true), bytes));
        assert!(!core.append_transcript(1, cut_turn(1, 1, true), None));
        append(&mut core, 2, b"after");
        assert!(!core.append_cut_transcript(1, cut_turn(1, 1, true), bytes));
        assert_eq!(tail(&core, 128).as_ref(), b"[a turn too large to load]\nafter");
        assert!(core.transcript_oversized(1));
        assert!(resumed(&mut core).is_empty());
    }
    let mut core = window_core(256);
    append(&mut core, 1, b"before");
    assert!(core.append_cut_transcript(1, cut_turn(1, 2, false), 1));
    assert!(resumed(&mut core).is_empty());
}

#[test]
fn a_window_past_the_limit_records_limit_not_cut() {
    let (mut core, limits) = open_window();
    core.runs.proof_mut(1).unwrap().endpoint = Some(1);
    core.settings.configured_mut().resume_bytes = 8;
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, Some(tasks::Fresh::Limit));
}

#[test]
fn a_moved_closed_window_records_moved_first() {
    let (mut core, limits) = closed_window();
    core.runs.proof_mut(1).unwrap().endpoint = Some(2);
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, Some(tasks::Fresh::Moved));
}

#[test]
fn a_charter_that_starts_fresh_records_no_fresh_cause() {
    let (mut core, limits) = closed_window();
    core.settings.current_mut().test_charter_mut(1).policy.resume = false;
    core.runs.proof_mut(1).unwrap().endpoint = Some(2);
    assert_prepares(core, &limits, 128, b"saved window", b"saved window", false, None);
}
