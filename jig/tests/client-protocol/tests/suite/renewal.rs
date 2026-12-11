//! Renewal by use over HTTP with real people (jig/docs/design/protocol/client/sign-in.md, 7).
use jig_client::{Asker, Handle, Link, Readable, Readout, contract as c};
use jig_client_protocol_world::{client::Story, fixtures};
use skein_lib::{Duration, Wall};

const DAY: u64 = 86_400;
const LIFETIME: Duration = Duration::from_secs(14 * DAY);
const STEP: Duration = Duration::from_secs(DAY);
const USE_INTERVAL: Duration = Duration::from_secs(13 * DAY);
const WINDOW: Duration = LIFETIME.saturating_add(STEP);
const PAUSE: Duration = Duration::from_secs(14 * DAY - 60);
const SECOND: Duration = Duration::from_secs(1);
const ME: Handle = Handle { asker: Asker::JIG, number: 1 };

fn signed_in() -> Story {
    let mut story = Story::live_batch_with(fixtures::SEED, true, |_, limits| {
        limits.engine.people.sign_in_lifetime = LIFETIME;
    });
    // Point reads still go over HTTP. Close both ends of the stream: a
    // half-close at the client alone can leave engine heartbeats queued.
    story.cut_stream_at_engine();
    story.let_go_stream();
    story
}

fn idle(story: &mut Story, span: Duration) {
    let exchanges = story.exchanges();
    assert!(!story.run_until(|_| false, span));
    assert_eq!(story.exchanges(), exchanges, "no client exchange during the pause");
}

fn read_me(story: &mut Story) -> c::ReadResult {
    let count = story.pages(ME).len();
    let exchanges = story.exchanges();
    story.read(ME, Readable::Jig(c::Read::Me));
    assert!(story.run_until(|s| s.pages(ME).len() > count, SECOND), "me was answered");
    assert_eq!(story.exchanges(), exchanges + 1, "me made one HTTP exchange");
    let mut pages = story.pages(ME);
    assert_eq!(pages.len(), count + 1, "me was answered once");
    let Some(Readout::Jig(page)) = pages.pop() else { panic!("expected a jig read answer") };
    page
}

fn expiry(story: &mut Story) -> Wall {
    let c::ReadResult::Value(c::ReadValue::Me(me)) = read_me(story) else { panic!("expected signed-in me") };
    assert_eq!(me.party.number, fixtures::FIRST_OWNER);
    assert_eq!(story.client.link().state, Link::Live);
    assert!(!story.told_links().contains(&Link::SignedOut), "the sign-in never ended");
    me.sign_in_expires
}

fn later(wall: Wall, span: Duration) -> Wall {
    Wall::from_nanos(wall.as_nanos() + span.as_nanos())
}

fn ready_to_renew() -> (Story, Wall) {
    let mut story = signed_in();
    let original = expiry(&mut story);
    idle(&mut story, USE_INTERVAL);
    (story, original)
}

#[test]
fn a_sign_in_used_every_thirteen_days_lives_past_three_lifetimes() {
    // Four intervals put the last renewal on day 52, beyond three lifetimes (42 days).
    const USES: usize = 4;
    let mut story = signed_in();
    let mut previous = expiry(&mut story);
    for _ in 0..USES {
        idle(&mut story, USE_INTERVAL);
        assert_eq!(expiry(&mut story), previous, "a due use is answered with the expiry it checked");
        let renewed = expiry(&mut story);
        assert!(renewed > previous, "the next exchange sees the renewed digest");
        previous = renewed;
    }
}

#[test]
fn a_use_just_before_renewal_is_due_survives_the_pause() {
    let mut story = signed_in();
    let original = expiry(&mut story);
    idle(&mut story, Duration::from_nanos(STEP.as_nanos() - SECOND.as_nanos()));
    assert_eq!(expiry(&mut story), original);
    idle(&mut story, PAUSE);
    assert_eq!(expiry(&mut story), original, "the last use was early; the original digest still admits this read");
}

#[test]
fn a_busy_renewal_retries_without_another_exchange() {
    let (mut story, original) = ready_to_renew();
    story.busy_next_renewal();
    assert_eq!(expiry(&mut story), original);
    idle(&mut story, PAUSE);
    // Exactly one backoff after the due use, not a renewal prompted by this read.
    assert_eq!(expiry(&mut story), later(original, USE_INTERVAL.saturating_add(SECOND)));
}

#[test]
fn an_unused_sign_in_is_live_just_under_a_lifetime() {
    let (mut story, original) = ready_to_renew();
    expiry(&mut story);
    idle(&mut story, PAUSE);
    assert_eq!(expiry(&mut story), later(original, USE_INTERVAL));
}

#[test]
fn an_unused_sign_in_ends_after_its_renewed_window() {
    let (mut story, original) = ready_to_renew();
    expiry(&mut story);
    assert_eq!(expiry(&mut story), later(original, USE_INTERVAL));
    idle(&mut story, WINDOW.saturating_add(SECOND));
    assert_eq!(read_me(&mut story), c::ReadResult::None(c::ReadNone::SignedOut));
}
