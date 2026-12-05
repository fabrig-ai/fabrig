//! The forge keeps the held facts beside refusals (jig/docs/design/client/domain/client/watches.md, 1).
use super::{Request, Side, dismissed, me, model, ways};
use crate::tests::fixtures as f;
use jig_client::{Client, Down, Event, Family, Link, Told, TooLarge, UnlinkedRequest, Up, Watchable, contract as c};
use skein_lib::{List, Queue, Time, Token};
use temper_client_protocol_wire::{self as wire, v1 as w};

fn step(client: &mut Client, event: Event) -> Queue<UnlinkedRequest> {
    let mut out = Queue::uncapped();
    client.step_unlinked(Time::ZERO, f::NOW, event, &mut out);
    out
}
fn up(client: &mut Client, up: Up) -> Queue<UnlinkedRequest> {
    step(client, Event::Up { up })
}
fn opening(out: &Queue<UnlinkedRequest>, subject: &Watchable) -> Token {
    for request in out {
        if let UnlinkedRequest::Down { down: Down::Open { watch, subject: offered, .. } } = request
            && offered == subject
        {
            return *watch;
        }
    }
    panic!("expected a watch for {subject:?}")
}
fn broadcast(client: &mut Client, request: Request, subject: &Watchable) -> Token {
    let Request::Client { asked } = request else { panic!("expected a watch") };
    opening(&step(client, asked), subject)
}
fn live() -> (Side, Client) {
    let limits = f::limits();
    let link = jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).unwrap();
    let mut client = Client::unlinked(&limits.client, f::SEED).unwrap();
    step(&mut client, Event::StartUnlinked { kept: List::with_capacity(0) });
    up(&mut client, Up::Served { served: true });
    let me_subject = Watchable::Jig(c::Subject::Me);
    step(&mut client, Event::SignIn { with: jig_client::With::Transport });
    let watch = Token::new(0); // The unlinked client's stream owns me's watch.
    step(&mut client, Event::Watch { handle: me::handle(), subject: me_subject });
    let mut frame = jig_client_test_records::frame_record();
    frame.deployment_role = Some(jig_client_protocol_wire::HeldRole::Owner);
    let frame = jig_client_protocol_link::translate::documents::frame(frame, &link).unwrap();
    up(&mut client, Up::Watched { watch, event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(frame))) });
    let mut side = Side::new(&limits.forge, f::SEED);
    side.link = Link::Live;
    (side, client)
}
fn delivered(client: &mut Client, watch: Token, value: c::Delivery) -> Queue<UnlinkedRequest> {
    up(client, Up::Watched { watch, event: c::WatchEvent::Delivered(value) })
}
fn refused(client: &mut Client, watch: Token, refused: TooLarge) -> Queue<UnlinkedRequest> {
    up(client, Up::Watched { watch, event: c::WatchEvent::TooLarge { refused, digest: Some([1; 32]) } })
}
fn change(out: &mut Queue<UnlinkedRequest>) -> Told {
    while let Some(request) = out.pop() {
        if let UnlinkedRequest::Told { told: told @ Told::Changed { .. } } = request {
            return told;
        }
    }
    panic!("the watch should have changed")
}

#[test]
fn ways_exposes_its_refusal_beside_the_held_settings_revision() {
    let (mut side, mut client) = live();
    let limits = f::limits().forge;
    let mut out = Queue::uncapped();
    ways::configure(&mut side, &mut out);
    let watch = broadcast(&mut client, out.pop().unwrap(), &Watchable::Jig(c::Subject::Settings));
    let mut settings = jig_client_test_records::settings::settings_document();
    let delivery = c::Delivery::Settings(Box::new(settings.clone()));
    let told = change(&mut delivered(&mut client, watch, delivery));
    assert!(ways::told(&mut side, Time::ZERO, &client, &told, limits, &mut out));
    assert_eq!(side.settings_newest(), Some(settings.newest));
    assert_eq!(side.ways_too_large(&client), None);

    let refusal = TooLarge { field: "SettingsDocument.settings", bound: 16 };
    let told = change(&mut refused(&mut client, watch, refusal));
    assert!(ways::told(&mut side, Time::ZERO, &client, &told, limits, &mut out));
    assert_eq!(side.ways_too_large(&client), Some(refusal));
    assert_eq!(side.settings_newest(), Some(settings.newest));
    assert!(out.is_empty());

    settings.newest = settings.newest.checked_add(1).unwrap();
    let newest = settings.newest;
    let told = change(&mut delivered(&mut client, watch, c::Delivery::Settings(Box::new(settings))));
    assert!(ways::told(&mut side, Time::ZERO, &client, &told, limits, &mut out));
    assert_eq!(side.settings_newest(), Some(newest));
    assert_eq!(side.ways_too_large(&client), None);
}

#[test]
fn owner_deployment_exposes_its_refusal_beside_its_held_document() {
    let (mut side, mut client) = live();
    let limits = f::limits();
    let link = jig_client_protocol_link::Limits::new(limits.client.domain, limits.client.exchanges).unwrap();
    side.playground.answer = Some(super::Playground {
        tours: Box::new([]),
        state: super::PlaygroundState::Running,
        forge: 2,
        project: None,
        provider: 17,
        owner: b"demo".as_slice().into(),
        name: b"demo".as_slice().into(),
        cues: Box::new([]),
    });
    let mut out = Queue::uncapped();
    model::progress(&mut side, &client, true, &mut out);
    let watch = broadcast(&mut client, out.pop().unwrap(), &Watchable::Jig(c::Subject::Deployment));
    let refusal = TooLarge { field: "Deployment.accounts", bound: 16 };
    let told = change(&mut refused(&mut client, watch, refusal));
    assert!(model::told(&mut side, &told));
    assert_eq!(side.owner_deployment_too_large(&client), Some(refusal));
    assert_eq!(model::owner_deployment(&side, &client), None);

    let deployment = jig_client_protocol_link::translate::documents::deployment(
        jig_client_test_records::deployment_rows_record(),
        &link,
    )
    .unwrap();
    let deliver = |client: &mut Client| delivered(client, watch, c::Delivery::Deployment(Box::new(deployment.clone())));
    let told = change(&mut deliver(&mut client));
    assert!(model::told(&mut side, &told));
    assert_eq!(side.owner_deployment_too_large(&client), None);
    let told = change(&mut refused(&mut client, watch, refusal));
    assert!(model::told(&mut side, &told));
    assert_eq!(side.owner_deployment_too_large(&client), Some(refusal));
    assert_eq!(model::owner_deployment(&side, &client), Some(&deployment));
}

#[test]
fn dismissed_refusal_preserves_the_filter_and_its_watch() {
    let (mut side, mut client) = live();
    let limits = f::limits().forge;
    let mut out = Queue::uncapped();
    dismissed::configure(&mut side, limits, &mut out);
    let watch = broadcast(&mut client, out.pop().unwrap(), &dismissed::watch(&limits).unwrap());
    let fact = dismissed::PersonFact::ToBegin { project: f::PROJECT };
    let delivery = |client: &mut Client, facts| {
        up(
            client,
            Up::FamilyDelivered {
                watch,
                digest: [0; 32],
                record: Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: wire::dismissals(&w::Dismissals { dismissed: facts }),
                },
            },
        )
    };
    let held = List::from_boxed(Box::new([w::PersonFact::ToBegin(w::ToBegin { project: f::PROJECT })]));
    let told = change(&mut delivery(&mut client, held));
    assert!(dismissed::told(&mut side, &client, &told, limits, &mut out));
    assert_eq!(side.dismissed(fact), Some(true));
    let refusal = TooLarge { field: "Owned.record", bound: 16 };
    let told = change(&mut refused(&mut client, watch, refusal));
    assert!(side.held_refusal(&client, &told));
    assert_eq!(side.dismissed_too_large(&client), Some(refusal));
    assert_eq!(side.dismissed(fact), Some(true));
    assert!(out.is_empty());
    let told = change(&mut delivery(&mut client, List::with_capacity(0)));
    assert!(!side.held_refusal(&client, &told));
    assert!(dismissed::told(&mut side, &client, &told, limits, &mut out));
    assert_eq!(side.dismissed_too_large(&client), None);
    assert_eq!(side.dismissed(fact), Some(false));
}
