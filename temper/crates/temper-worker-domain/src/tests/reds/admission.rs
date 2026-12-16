//! Admission through the worker's codec handoffs and the real hub.
use super::*;

const HEAD: Commit = Commit::new([9; 32]);
const TIP: Commit = Commit::new([8; 32]);

fn waiting() -> (Harness, Token, u64, u64) {
    let mut items = fixtures::items(&[b"app"]);
    let repo = &mut items.repositories[0];
    repo.admit = true;
    repo.tag = 173;
    repo.access = wire::Access::Writable {
        offer: None,
        push: b"topic".as_slice().into(),
        expected: None,
        landing: None,
        delivered: None,
        pin: None,
    };
    let mut h = prepared_items(items);
    let hold = landed::delivering(&mut h);
    let rows = h.step(Event::Done { owner: hold, done: Done::Committed { commit: HEAD } });
    let [
        Request::Git { .. },
        Request::Io { op: Op::Fetch { want: temper_worker_domain_checkout::git::Want::Branch { branch }, .. }, .. },
    ] = rows.as_ref()
    else {
        panic!("just a destination read: {rows:?}")
    };
    assert_eq!(branch.as_ref(), b"topic");
    let rows = h.step(Event::Done { owner: hold, done: Done::Fetched { commit: TIP } });
    let [Request::Io { owner, op: Op::CommitMessages { pin, commit, .. }, .. }] = rows.as_ref() else {
        panic!("read the checked delivery's messages before asking: {rows:?}")
    };
    assert_eq!((*owner, *pin, *commit), (hold, Commit::new([1; 32]), HEAD));
    let merge_base = Commit::new([2; 32]);
    let rows = h.step(Event::Done {
        owner: hold,
        done: Done::CommitMessages { base: merge_base, messages: Some(Box::new([])) },
    });
    let [Request::Io { owner, op: Op::FinishHook { commit, .. }, .. }] = rows.as_ref() else {
        panic!("read the proposed commit's hook before asking: {rows:?}")
    };
    assert_eq!((*owner, *commit), (hold, HEAD));
    let rows = h.step(Event::Done {
        owner: hold,
        done: Done::FinishHook { present: true, finish: temper_worker_domain_checkout::FinishHook::Same, hook: None },
    });
    let [Request::AdmitAsk { client, cookie, ask }] = rows.as_ref() else {
        panic!("just an admission question: {rows:?}")
    };
    assert_eq!(
        *ask,
        wire::Ask::Admit {
            documents_parent: None,
            merge_base: Some(merge_base.raw()),
            finish_hook: true,
            claims: Some(wire::AdmitClaims { lines: Box::new([]), reverts: Box::new([]) }),
            documents: None,
            offer: None,
            rewind: false,
            tag: 173,
            branch: b"topic".as_slice().into(),
            expected: Some(TIP.raw()),
            commit: HEAD.raw()
        }
    );
    let (client, cookie) = (*client, *cookie);
    let rows = h.step(Event::AdmitAsk { client, cookie, bytes: b"ask".as_slice().into() });
    let [Request::Link(host::LinkUp::Ask { run, attempt, number, bytes })] = rows.as_ref() else {
        panic!("only a numbered hub ask: {rows:?}")
    };
    assert_eq!((*run, *attempt, bytes.as_ref()), (fixtures::RUN, fixtures::ATTEMPT, b"ask".as_slice()));
    (h, client, cookie, *number)
}

#[test]
fn a_push_is_refused_on_each_failure_to_obtain_admission() {
    let cases = [
        (Some(Some(wire::Answer::Unadmitted { words: b"no room".as_slice().into() })), b"no room".as_slice()),
        (Some(None), b"the engine's answer did not decode".as_slice()),
        (Some(Some(wire::Answer::Landed)), b"the engine answered a different ask".as_slice()),
        (None, b"the engine refused the ask".as_slice()),
        (None, b"the engine did not answer in time".as_slice()),
    ];
    for (decoded, why) in cases {
        let (mut h, client, cookie, number) = waiting();
        let rows = match decoded {
            Some(answer) => {
                let rows = landed::reply(&mut h, number, host::AskAnswer::Bytes(b"answer".as_slice().into()));
                assert_eq!(
                    rows.as_ref(),
                    &[Request::AdmitAnswer { client, cookie, bytes: b"answer".as_slice().into() }]
                );
                h.step(Event::AdmitAnswer { client, cookie, answer })
            }
            None if why == b"the engine did not answer in time" => {
                h.env.now =
                    h.env.now.saturating_add(Duration::from_millis(u64::from(h.env.limits.checkout.reds_read_ms)));
                landed::expired(&mut h)
            }
            None => landed::reply(&mut h, number, host::AskAnswer::Refused),
        };
        let [Request::Process(process)] = rows.as_ref() else { panic!("only the delivery refusal, no IO: {rows:?}") };
        let agent::process::Request::Send {
            message: agent::Down::Answer { reply: agent::Reply::Delivery(agent::Delivery::Refused(refusal)), .. },
            ..
        } = process.as_ref()
        else {
            panic!("refused: {process:?}")
        };
        assert_eq!(
            refusal.explanation(),
            &*skein_lib::bytes::concat(&[b"temper did not admit the push to topic: ", why])
        );
        assert!(landed::reply(&mut h, number, host::AskAnswer::Bytes(b"late".as_slice().into())).is_empty());
        assert!(h.step(Event::AdmitAnswer { client, cookie, answer: Some(wire::Answer::Admitted) }).is_empty());
    }
}

#[test]
fn an_invalid_wake_refuses_a_delivery_without_a_push() {
    let mut h = prepared_items(copy_items());
    let rows = landed::ask_delivery(&mut h, &[(b"title", b"checked"), (b"body", b""), (b"wake", b"true")]);
    let [Request::Process(read), Request::Process(process)] = rows.as_ref() else {
        panic!("a refusal without Git IO or admission: {rows:?}")
    };
    let agent::process::Request::Read { .. } = read.as_ref() else { panic!("a read for the next call: {read:?}") };
    let agent::process::Request::Send {
        message: agent::Down::Answer { reply: agent::Reply::Delivery(agent::Delivery::Refused(refusal)), .. },
        ..
    } = process.as_ref()
    else {
        panic!("a delivery refusal: {process:?}")
    };
    assert_eq!(refusal.explanation(), b"deliver: `wake` is `yes` or `no`; leave it out for no");
}

#[test]
fn an_offer_refusal_reaches_the_agent_as_the_delivery_refusal() {
    const OFFERED: Commit = Commit::new([2; 32]);
    const WORDS: &[u8] = b"documents/goals.md:9: `After:` names `pages`, which no goal before this one is";
    let mut h = prepared_items(copy_items());
    let rows = landed::delivering_fields(
        &mut h,
        &[(b"title", b"checked"), (b"body", b""), (b"way", b"milestone"), (b"wake", b"yes")],
    );
    let [Request::AdmitAsk { client, cookie, ask }] = rows.as_ref() else {
        panic!("check the way before any checkout operation: {rows:?}")
    };
    assert_eq!(
        *ask,
        wire::Ask::CheckOfferWay {
            tag: COPY_TAG,
            branch: b"offer".as_slice().into(),
            way: Some(b"milestone".as_slice().into())
        }
    );
    let preflight = (*client, *cookie);
    let preflight_number = sent(&mut h, preflight, b"way");
    let rows = decoded(&mut h, preflight, preflight_number, b"ok", wire::Answer::Admitted);
    let hold = landed::snapshot(&rows);
    let rows = h.step(Event::Done { owner: hold, done: Done::Unchanged });
    let [Request::Io { op: Op::FinishHook { commit, .. }, .. }] = rows.as_ref() else {
        panic!("check the saved commit: {rows:?}")
    };
    let head = *commit;
    let rows = h.step(Event::Done {
        owner: hold,
        done: Done::FinishHook { present: true, finish: temper_worker_domain_checkout::FinishHook::Same, hook: None },
    });
    let [
        Request::Git { .. },
        Request::Io { op: Op::Fetch { want: temper_worker_domain_checkout::git::Want::Branch { branch }, .. }, .. },
    ] = rows.as_ref()
    else {
        panic!("read the offer ref: {rows:?}")
    };
    assert_eq!(branch.as_ref(), b"offer");
    let rows = h.step(Event::Done { owner: hold, done: Done::Fetched { commit: OFFERED } });
    let [Request::AdmitAsk { client, cookie, ask }] = rows.as_ref() else {
        panic!("just an admission question: {rows:?}")
    };
    assert_eq!(
        *ask,
        wire::Ask::Admit {
            documents_parent: None,
            merge_base: None,
            finish_hook: false,
            claims: None,
            documents: None,
            branch: b"offer".as_slice().into(),
            tag: COPY_TAG,
            expected: Some(OFFERED.raw()),
            commit: head.raw(),
            rewind: false,
            offer: Some(wire::OfferFacts {
                wake: true,
                goals: temper_worker_domain_checkout::goals::Delivery::None,
                way: Some(b"milestone".as_slice().into()),
                hook: None,
                finish: wire::FinishHook::Same,
                title: b"checked".as_slice().into(),
                body: Box::new([]),
            }),
        }
    );
    let admission = (*client, *cookie);
    assert_ne!(admission, preflight);
    let number = sent(&mut h, admission, b"ask");
    assert_ne!(number, preflight_number);
    let rows = decoded(&mut h, admission, number, b"no", wire::Answer::Unadmitted { words: WORDS.into() });
    let [Request::Process(process)] = rows.as_ref() else { panic!("no push or receipt: {rows:?}") };
    let agent::process::Request::Send {
        message: agent::Down::Answer { reply: agent::Reply::Delivery(agent::Delivery::Refused(refusal)), .. },
        ..
    } = process.as_ref()
    else {
        panic!("a delivery refusal: {process:?}")
    };
    // A copy offer gives the engine’s document diagnostic to the agent verbatim.
    assert_eq!(refusal.explanation(), WORDS);
}

fn sent(h: &mut Harness, (client, cookie): (Token, u64), bytes: &[u8]) -> u64 {
    let rows = h.step(Event::AdmitAsk { client, cookie, bytes: bytes.into() });
    let [Request::Link(host::LinkUp::Ask { run, attempt, number, bytes: sent })] = rows.as_ref() else {
        panic!("only a numbered hub ask: {rows:?}")
    };
    assert_eq!((*run, *attempt, sent.as_ref()), (fixtures::RUN, fixtures::ATTEMPT, bytes));
    *number
}

fn decoded(
    h: &mut Harness,
    (client, cookie): (Token, u64),
    number: u64,
    bytes: &[u8],
    answer: wire::Answer,
) -> Box<[Request]> {
    let rows = landed::reply(h, number, host::AskAnswer::Bytes(bytes.into()));
    assert_eq!(rows.as_ref(), &[Request::AdmitAnswer { client, cookie, bytes: bytes.into() }]);
    h.step(Event::AdmitAnswer { client, cookie, answer: Some(answer) })
}
