use super::fixtures as f;
use jig_client::{Ask, Family, Watchable, contract as c};
use skein_lib::List;
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

#[test]
fn chat_attend_sends_one_own_request_for_renewal_or_leave() {
    for (flags, leave, outcome, status, words) in [
        (&[][..], false, w::Outcome::Attended, 0, b"attended: chat 41\n".as_slice()),
        (&["--leave"][..], true, w::Outcome::Attended, 0, b"left: chat 41\n".as_slice()),
        (&[][..], false, w::Outcome::Unknown, 2, b"unknown chat\n".as_slice()),
    ] {
        let mut root = f::signed_in(f::PARTY);
        let call = root.submit(f::extended(&["chat", "attend", "41"], flags).as_slice());
        let Ask::Family { scope: c::Scope::Own, record } = root.adoption_bytes(call) else { panic!("own request") };
        assert_eq!((record.family, record.version), (wire::FORGE, wire::CLIENT_VERSION));
        assert_eq!(
            wire::decode_requesting(&record.bytes, &w::CEILINGS).unwrap().request,
            w::Request::Attend(w::Attend { chat: 41, leave })
        );
        assert_eq!(root.sends.len(), 1);
        root.adoption_answer(call, outcome);
        let answer = root.answer(call).expect("one printed answer");
        assert_eq!(answer.status, status);
        assert_eq!(if status == 0 { &answer.stdout } else { &answer.stderr }.as_ref(), words);
    }
}

fn subject() -> Watchable {
    Watchable::Family {
        scope: c::Scope::Own,
        window: c::Window { rows: 0, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::watching(&w::Watching { watch: w::Watch::Offers }),
        },
    }
}

const SECOND: u64 = f::TASK + 1;
fn document() -> w::Offers {
    w::Offers {
        cut: true,
        rows: List::from_boxed(Box::new([
            w::StandingOfferRow {
                chat: f::TASK,
                number: 3,
                way: Some(b"land".as_slice().into()),
                title: b"First patch".as_slice().into(),
                prompt: Some(b"Land this?".as_slice().into()),
                attended: true,
            },
            w::StandingOfferRow {
                chat: SECOND,
                number: 1,
                way: Some(b"hand-it-over".as_slice().into()),
                title: b"A handover".as_slice().into(),
                prompt: Some(b"Start the work?".as_slice().into()),
                attended: false,
            },
        ])),
    }
}

fn deliver(root: &mut f::Harness) {
    let watch = root.watch_token(&subject());
    root.client(jig_client::Event::Up {
        up: jig_client::Up::FamilyDelivered {
            watch,
            digest: [0; 32],
            record: Family {
                family: wire::FORGE,
                version: wire::CLIENT_VERSION,
                bytes: document().encode(&w::CEILINGS).unwrap(),
            },
        },
    });
}

#[test]
fn offer_list_reads_own_offers_and_prints_their_words_in_order() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["offer", "list"]);
    deliver(&mut root);
    let answer = root.answer(call).expect("offer list printed");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(),
        b"chat 41, offer 3, way: land, attended: yes: First patch\nLand this?\nchat 42, offer 1, way: hand-it-over, attended: no: A handover\nStart the work?\nolder offers omitted\n");
    assert!(root.closed.as_slice().contains(&subject()));
}

#[test]
fn offer_list_project_filters_the_own_document_by_each_chats_project() {
    let mut root = f::signed_in(f::PARTY);
    let call = root.submit(&["offer", "list", "--project", "1", "--json"]);
    for _ in 0..2_u8 {
        root.pending_reads.push(call);
    }
    deliver(&mut root);
    assert_eq!(root.reads[&call].1, c::Read::Task { task: f::TASK });
    root.serve(call, f::task_result(f::waiting_goal()));
    assert_eq!(root.reads[&call].1, c::Read::Task { task: SECOND });
    let mut other = f::waiting_goal();
    other.chip.task = SECOND;
    other.project = f::PROJECT + 1;
    root.serve(call, f::task_result(other));
    let answer = root.answer(call).expect("filtered offers printed");
    assert_eq!(answer.status, 0);
    assert_eq!(answer.stdout.as_ref(),
        b"{\"rows\":[{\"chat\":41,\"number\":3,\"way\":\"land\",\"title\":\"First patch\",\"prompt\":\"Land this?\",\"attended\":true}],\"cut\":true}");
}
