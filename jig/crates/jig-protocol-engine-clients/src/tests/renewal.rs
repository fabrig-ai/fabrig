use super::fixtures::{self as f, Exchange};
use crate::{Ended, Event, FromTransport, Kept, Message, Request, SecretOwner, SecretsAnswer, SecretsRequest, sign_in};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::{self as core, engine::party::In, people, reads};
use skein_lib::{Duration, Reader, ReplyTo, Secret, Token, Wall};

// Fourteen days, at a nonzero wall time: protocol/client/sign-in.md, section 7.
const NOW: Wall = Wall::from_nanos(10_000_000_000);
const LIFETIME: Duration = Duration::from_secs(1_209_600);
const AT_THRESHOLD: Wall = Wall::from_nanos(NOW.as_nanos() + LIFETIME.as_nanos());
const DUE: Wall = Wall::from_nanos(AT_THRESHOLD.as_nanos() - 1_000_000);
const RENEWED: Wall = Wall::from_nanos(AT_THRESHOLD.as_nanos() + 60_000_000_000);
const SIGN_IN: SecretOwner = SecretOwner::SignIn(f::NUMBER);
const OTHER: u64 = f::NUMBER + 1;
const WATCH: u64 = 1;

fn at_wall() -> Exchange {
    let mut env = f::env();
    env.wall = NOW;
    env.limits.sign_in_lifetime = LIFETIME;
    Exchange::with_env(env)
}

fn invalid_keyed() -> Message {
    Message::Request(Box::new([]))
}

fn keyed() -> Message {
    Message::Request(f::keyed(w::Owner::Jig, w::VERSION, f::encode_ask(&f::start())))
}

fn me() -> Message {
    Message::Read(f::owned_read(w::Owner::Jig, w::VERSION, f::encoded_read(&w::Read::Me)))
}

fn unwatch() -> Message {
    let close = w::WatchClose { stream: f::UNISSUED_STREAM, watch: WATCH };
    Message::Unwatch(close.encode(&w::CEILINGS).expect("close request"))
}

fn down(world: &mut Exchange, event: Event) {
    world.component.down(&world.env, event, &mut world.out);
}

fn step(world: &mut Exchange) {
    assert!(world.component.up(&world.env, &mut world.out), "one pending transition");
}

fn send(world: &mut Exchange, message: Message, expires: Wall) -> Token {
    let owner = world.send(message);
    world.got_sign_in_until(f::NUMBER, expires);
    owner
}

fn take_act(world: &mut Exchange) -> ReplyTo {
    let Some(Request::Party(event)) = world.out.pop() else { panic!("keyed core request") };
    let In::Act { act, .. } = *event else { panic!("keyed core request") };
    let people::operations::Actor::Party { reply, .. } = act.by else { panic!("party act") };
    reply
}

fn due_renewal(world: &mut Exchange) -> (Token, ReplyTo) {
    let owner = send(world, invalid_keyed(), DUE);
    let renew = world.take_renewal(f::NUMBER);
    step(world);
    (owner, renew)
}

fn reply_and_keep(world: &mut Exchange, renew: ReplyTo) -> Kept {
    world.reply(renew, people::Reply::Renewed { expires: RENEWED });
    take_keep(world)
}

fn take_keep(world: &mut Exchange) -> Kept {
    let Some(Request::Secrets(SecretsRequest::Keep { owner: SIGN_IN, value })) = world.out.pop() else {
        panic!("keep updated sign-in digest")
    };
    value
}

fn take_erase(world: &mut Exchange) {
    let Some(Request::Secrets(SecretsRequest::Erase { owner: SIGN_IN })) = world.out.pop() else {
        panic!("erase the sign-in digest")
    };
}

fn answer_me(world: &mut Exchange, owner: Token) -> u64 {
    let Some(Request::Party(event)) = world.out.pop() else { panic!("core read") };
    let In::Read { reader: reads::Reader::Party { reply, .. }, read: reads::Read::Frame } = *event else {
        panic!("read Me")
    };
    world.release_read(
        reply,
        reads::Answer::Document(Box::new(core::documents::Document::Frame(f::frame_two_projects()))),
    );
    let w::ReadAnswer::Value(answer) = world.read_answer(owner) else { panic!("Me answer") };
    let w::ReadValue::Me(me) = w::ReadValue::decode(&w::CEILINGS, &mut Reader::new(&answer.record)).expect("Me record")
    else {
        panic!("Me record")
    };
    me.sign_in_expires
}

#[test]
fn a_due_credential_renews_even_when_the_request_cannot_decode() {
    let mut world = at_wall();
    let owner = send(&mut world, invalid_keyed(), DUE);
    step(&mut world);
    let _renewal = world.take_renewal(f::NUMBER);
    assert_eq!(world.response(owner).0, 400);
    assert!(world.out.is_empty());
}

#[test]
fn at_or_above_the_lifetime_threshold_asks_nothing() {
    for expiry in [AT_THRESHOLD, RENEWED] {
        let mut world = at_wall();
        send(&mut world, invalid_keyed(), expiry);
        assert!(world.out.is_empty());
    }
}

#[test]
fn a_due_read_uses_the_old_expiry_until_the_keep() {
    let mut world = at_wall();
    let first = send(&mut world, me(), DUE);
    let renew = world.take_renewal(f::NUMBER);
    step(&mut world);
    assert_eq!(answer_me(&mut world, first), DUE.as_nanos());

    let value = reply_and_keep(&mut world, renew);
    assert_eq!(value.digest, sign_in::digest(&world.token));
    assert_eq!(value.expires, RENEWED);
    down(&mut world, Event::Secrets(SecretsAnswer::Kept { owner: SIGN_IN }));
    let next = send(&mut world, me(), value.expires);
    step(&mut world);
    assert_eq!(answer_me(&mut world, next), RENEWED.as_nanos());
}

#[test]
fn concurrent_due_exchanges_share_one_renewal() {
    let mut world = at_wall();
    let (_owner, _renew) = due_renewal(&mut world);
    send(&mut world, invalid_keyed(), DUE);
    assert!(world.out.is_empty());
}

#[test]
fn the_renewal_table_stops_at_the_sign_ins_limit() {
    const ROOM: u32 = 1; // One sign-in's renewal fills the table.
    let mut env = at_wall().env;
    env.limits.sign_ins = ROOM;
    let mut world = Exchange::with_env(env);
    let (_owner, _renew) = due_renewal(&mut world);
    world.token = f::sign_in_token(OTHER);
    let other = world.send(invalid_keyed());
    world.authenticate_sign_in_until(OTHER, DUE);
    assert!(world.out.is_empty());
    assert_eq!(world.response(other).0, 400, "live exchanges are not held by the renewal limit");
}

#[test]
fn retries_double_to_a_minute_without_an_exchange() {
    const DELAYS: [u64; 8] = [1, 2, 4, 8, 16, 32, 60, 60]; // sign-in.md, section 7.
    for again in [people::Again::Busy, people::Again::NotReady] {
        let mut world = at_wall();
        let (owner, mut renew) = due_renewal(&mut world);
        down(&mut world, Event::Transport(FromTransport::ExchangeGone { exchange: owner }));
        for secs in DELAYS {
            world.reply(renew, people::Reply::Again(again));
            let at = world.env.now.saturating_add(Duration::from_secs(secs));
            assert_eq!(world.component.next_deadline(), Some(at));
            world.env.now = skein_lib::Time::from_nanos(at.as_nanos() - 1);
            assert!(!world.component.up(&world.env, &mut world.out));
            world.env.now = at;
            world.component.fire(&world.env);
            step(&mut world);
            renew = world.take_renewal(f::NUMBER);
        }
        world.reply(renew, people::Reply::SignedOut);
        assert_eq!(world.component.next_deadline(), None);
    }
}

fn arithmetic() -> people::Reply {
    people::Reply::Refused(people::Refusal::Limit { which: people::LimitKind::Arithmetic })
}

#[test]
fn a_terminal_renewal_refusal_never_keeps_a_digest() {
    for refusal in [people::Reply::SignedOut, arithmetic()] {
        let mut world = at_wall();
        let (_owner, renew) = due_renewal(&mut world);
        world.reply(renew, refusal);
        assert!(world.out.is_empty());
        assert_eq!(world.component.next_deadline(), None);
    }
}

#[test]
fn an_ending_wins_over_a_late_renewed_answer() {
    let mut world = at_wall();
    let (_owner, renew) = due_renewal(&mut world);
    down(&mut world, Event::SignInEnded { sign_in: f::NUMBER });
    world.reply(renew, people::Reply::Renewed { expires: RENEWED });
    take_erase(&mut world);
    assert!(world.out.is_empty());
}

#[test]
fn an_ending_cancels_the_sign_ins_backoff() {
    let mut world = at_wall();
    let (_owner, renew) = due_renewal(&mut world);
    world.reply(renew, people::Reply::Again(people::Again::Busy));
    down(&mut world, Event::SignInEnded { sign_in: f::NUMBER });
    assert_eq!(world.component.next_deadline(), None);
}

#[test]
fn a_disconnected_exchange_does_not_cancel_renewal() {
    let mut world = at_wall();
    let (owner, renew) = due_renewal(&mut world);
    down(&mut world, Event::Transport(FromTransport::ExchangeGone { exchange: owner }));
    let value = reply_and_keep(&mut world, renew);
    assert_eq!(value.expires, RENEWED);
}

#[test]
fn an_expiry_erases_after_the_preceding_renewal_keep() {
    let mut world = at_wall();
    let (_owner, renew) = due_renewal(&mut world);
    world.reply(renew, people::Reply::Renewed { expires: RENEWED });
    down(&mut world, Event::SignInEnded { sign_in: f::NUMBER });
    let _kept = take_keep(&mut world);
    take_erase(&mut world);
    assert!(world.out.is_empty());
}

#[test]
fn sign_out_erases_after_the_preceding_renewal_keep() {
    let mut world = at_wall();
    let (_owner, renew) = due_renewal(&mut world);
    let socket = send(&mut world, Message::SignOut(Box::new([])), DUE);
    step(&mut world);
    let Some(Request::Party(event)) = world.out.pop() else { panic!("sign out ask") };
    let In::SignOut { reply_to, .. } = *event else { panic!("sign out ask") };
    world.reply(renew, people::Reply::Renewed { expires: RENEWED });
    world.reply(reply_to, people::Reply::SignedOut);
    let _kept = take_keep(&mut world);
    take_erase(&mut world);
    down(&mut world, Event::Secrets(SecretsAnswer::Erased { owner: SIGN_IN }));
    assert_eq!(
        w::SignOutAnswer::decode(&w::CEILINGS, &mut Reader::new(world.response(socket).1)),
        Ok(w::SignOutAnswer::SignedOut)
    );
}

#[test]
fn the_next_read_repairs_an_expired_saved_digest() {
    let mut world = at_wall();
    let owner = send(&mut world, me(), NOW);
    let renew = world.take_renewal(f::NUMBER);
    assert!(!world.component.up(&world.env, &mut world.out));
    let value = reply_and_keep(&mut world, renew);
    step(&mut world);
    assert_eq!(value.expires, RENEWED);
    assert_eq!(answer_me(&mut world, owner), RENEWED.as_nanos());
}

#[test]
fn a_past_expiry_waits_for_the_renewal_already_asked() {
    let mut world = at_wall();
    let (first, renew) = due_renewal(&mut world);
    down(&mut world, Event::Transport(FromTransport::ExchangeGone { exchange: first }));
    world.env.wall = DUE;
    let owner = send(&mut world, me(), DUE);
    assert!(!world.component.up(&world.env, &mut world.out));
    let _kept = reply_and_keep(&mut world, renew);
    step(&mut world);
    assert_eq!(answer_me(&mut world, owner), RENEWED.as_nanos());
}

#[test]
fn a_refused_repair_answers_read_signed_out_without_keeping() {
    for refusal in [people::Reply::SignedOut, arithmetic()] {
        let mut world = at_wall();
        let owner = send(&mut world, me(), NOW);
        let renew = world.take_renewal(f::NUMBER);
        world.reply(renew, refusal);
        step(&mut world);
        assert_eq!(world.read_answer(owner), f::read_none(w::ReadNone::SignedOut));
        assert!(world.out.is_empty());
    }
}

fn blocked(world: &mut Exchange, message: Message, again: people::Again) -> Token {
    let owner = send(world, message, NOW);
    let renew = world.take_renewal(f::NUMBER);
    world.reply(renew, people::Reply::Again(again));
    step(world);
    owner
}

#[test]
fn expired_keyed_requests_preserve_busy_and_not_ready() {
    for (again, expected) in
        [(people::Again::Busy, w::KeyedAnswer::Busy), (people::Again::NotReady, w::KeyedAnswer::NotReady)]
    {
        let mut world = at_wall();
        let owner = blocked(&mut world, keyed(), again);
        assert_eq!(world.answer(owner), expected);
    }
}

#[test]
fn an_expired_read_reports_either_pressure_as_busy() {
    for again in [people::Again::Busy, people::Again::NotReady] {
        let mut world = at_wall();
        let owner = blocked(&mut world, me(), again);
        assert_eq!(world.read_answer(owner), f::read_none(w::ReadNone::Busy));
    }
}

#[test]
fn expired_sign_out_reports_either_pressure_as_not_ready() {
    for again in [people::Again::Busy, people::Again::NotReady] {
        let mut world = at_wall();
        let owner = blocked(&mut world, Message::SignOut(Box::new([])), again);
        assert_eq!(
            w::SignOutAnswer::decode(&w::CEILINGS, &mut Reader::new(world.response(owner).1)),
            Ok(w::SignOutAnswer::NotReady)
        );
    }
}

#[test]
fn expired_unwatch_reports_either_pressure_as_a_conflict() {
    for again in [people::Again::Busy, people::Again::NotReady] {
        let mut world = at_wall();
        let owner = blocked(&mut world, unwatch(), again);
        assert_eq!(world.response(owner), (409, &[][..]));
    }
}

#[test]
fn expired_stream_openings_distinguish_busy_from_stopping() {
    for (again, ended) in [(people::Again::Busy, Ended::Busy), (people::Again::NotReady, Ended::Stopping)] {
        let mut world = at_wall();
        let owner = world.stream_open();
        world.got_sign_in_until(f::NUMBER, NOW);
        let renew = world.take_renewal(f::NUMBER);
        world.reply(renew, people::Reply::Again(again));
        step(&mut world);
        assert_eq!(world.component.connections.get(&owner).expect("stream opening").ended, Some(ended));
    }
}

#[test]
fn an_expired_row_with_the_wrong_digest_never_asks() {
    let mut world = at_wall();
    let owner = world.send(keyed());
    let _get = world.out.pop();
    down(
        &mut world,
        Event::Secrets(SecretsAnswer::Got {
            owner: SIGN_IN,
            value: Some(Kept { digest: Secret::new(Box::new([0; 32])), expires: NOW }),
        }),
    );
    assert_eq!(world.answer(owner), w::KeyedAnswer::SignedOut);
    assert!(world.out.is_empty());
}

#[test]
fn replaying_a_key_also_renews_a_due_sign_in() {
    let mut world = at_wall();
    let first = send(&mut world, keyed(), AT_THRESHOLD);
    step(&mut world);
    let to = take_act(&mut world);
    // The core could now replay the retained result under this request’s key.
    world.reply(to, people::Reply::Outcome(people::Outcome::Said { task: 8, message: 9 }));
    down(&mut world, Event::Transport(FromTransport::ExchangeGone { exchange: first }));
    world.env.wall = Wall::from_nanos(NOW.as_nanos() + 1_000_000);
    send(&mut world, keyed(), AT_THRESHOLD);
    step(&mut world);
    let _renewal = world.take_renewal(f::NUMBER);
    let _replayed = take_act(&mut world);
    assert!(world.out.is_empty());
}

#[test]
fn a_watch_open_or_close_renews_its_sign_in() {
    let open =
        w::Open { stream: f::UNISSUED_STREAM, watch: WATCH, subject: f::owned_subject(&w::Subject::Me), holds: None };
    for message in [Message::Watch(open.encode(&w::CEILINGS).expect("opening")), unwatch()] {
        let mut world = at_wall();
        send(&mut world, message, DUE);
        step(&mut world);
        let _renewal = world.take_renewal(f::NUMBER);
        assert!(world.out.is_empty());
    }
}

#[test]
fn a_stream_opening_does_not_renew_a_live_credential() {
    let mut world = at_wall();
    world.stream_open();
    world.authenticate_until(DUE);
    assert!(world.out.is_empty());
}

#[test]
fn sign_out_does_not_renew_a_live_credential() {
    let mut world = at_wall();
    send(&mut world, Message::SignOut(Box::new([])), DUE);
    step(&mut world);
    let Some(Request::Party(event)) = world.out.pop() else { panic!("sign-out") };
    let In::SignOut { sign_in: f::NUMBER, .. } = *event else { panic!("only sign-out") };
    assert!(world.out.is_empty());
}

#[test]
fn service_sign_in_does_not_renew_a_service_credential() {
    let mut world = at_wall();
    let owner = SecretOwner::Service(f::NUMBER);
    world.send(Message::SignInService(Box::new([])));
    let _get = world.out.pop();
    let digest = sign_in::digest(&world.token);
    down(&mut world, Event::Secrets(SecretsAnswer::Got { owner, value: Some(Kept { digest, expires: DUE }) }));
    let Some(Request::Party(event)) = world.out.pop() else { panic!("service sign-in") };
    let In::SignIn { held: None, .. } = *event else { panic!("only a new sign-in") };
    assert!(world.out.is_empty());
}

#[test]
fn printed_link_sign_in_never_renews_the_held_credential() {
    for (saved, held) in [(None, None), (Some(DUE), Some(f::NUMBER)), (Some(NOW), None)] {
        let mut world = Exchange::configured(at_wall().env, f::linked_settings());
        world.out.clear();
        let link = world.component.printed.live.as_ref().expect("printed link");
        let record = w::LinkSignIn { secret: link.secret.clone() };
        let message = Message::SignInLink(record.encode(&w::CEILINGS).expect("link sign-in"));
        let credential = if saved.is_some() { Some(Secret::new(world.token.clone())) } else { None };
        world.send_as(message, false, credential);
        if let Some(expires) = saved {
            world.got_sign_in_until(f::NUMBER, expires);
        }
        let Some(Request::Party(event)) = world.out.pop() else { panic!("link sign-in") };
        let In::SignIn { held: found, .. } = *event else { panic!("only a link sign-in") };
        assert_eq!(found, held);
        assert!(world.out.is_empty());
    }
}

#[test]
fn service_reissue_erases_after_the_preceding_renewal_keep() {
    let mut world = at_wall();
    let person = ::core::mem::replace(&mut world.token, f::sign_in_token(OTHER));
    world.send(invalid_keyed());
    world.authenticate_sign_in_until(OTHER, DUE);
    let renew = world.take_renewal(OTHER);
    world.token = person;
    let ask = w::Ask::ReissueService(w::ReissueService { party: f::SERVICE });
    let body = f::keyed(w::Owner::Jig, w::VERSION, f::encode_ask(&ask));
    let socket = send(&mut world, Message::Request(body), RENEWED);
    step(&mut world);
    let to = take_act(&mut world);
    world.reply(renew, people::Reply::Renewed { expires: RENEWED });
    down(&mut world, Event::SignInEnded { sign_in: OTHER });
    world.service_reissued(to, f::SERVICE);
    let Some(Request::Secrets(SecretsRequest::Keep { owner: SecretOwner::SignIn(OTHER), .. })) = world.out.pop() else {
        panic!("renewed sign-in digest")
    };
    let Some(Request::Secrets(SecretsRequest::Erase { owner: SecretOwner::SignIn(OTHER) })) = world.out.pop() else {
        panic!("reissue erases the ended sign-in after the keep")
    };
    let value = world.take_service_keep(f::SERVICE);
    world.service_kept_reply(f::SERVICE);
    assert_eq!(value.digest, sign_in::digest(world.reissued_credential(socket, f::SERVICE).expose()));
}
