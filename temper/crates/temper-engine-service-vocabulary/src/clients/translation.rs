//! Clients' events and the root's party vocabulary, without retained state.
use alloc::boxed::Box;
use jig_domain_contract::ops::Actor;
use jig_domain_core as core;
use jig_domain_core::engine::party;
use jig_domain_core::people;
use jig_protocol_engine_clients as kit;
use temper_engine_domain as root;

/// Room for a moved client document in the account store.
#[must_use]
pub fn moved_bytes(limits: &jig_protocol_config::Limits) -> u64 {
    jig_protocol_accounts::moved::bound(&limits.driver.client.document)
}

/// Decode the application parts of the clients’ party inputs before routing them.
pub fn to_root(event: party::In) -> Result<root::PartyInput, Box<kit::Event>> {
    let value = match event {
        party::In::Act { act, carrying, models } => {
            if !is_party(&act.by) {
                return Err(Box::new(kit::Event::Abort));
            }
            let items: &[core::settings::Item] = match &carrying {
                Some(core::Carrying::Settings(change)) => &change.items,
                Some(core::Carrying::Proposed(change)) => &change.items,
                None | Some(core::Carrying::Key(_) | core::Carrying::Model(_)) => &[],
                Some(core::Carrying::Application { .. }) => return Err(Box::new(kit::Event::Abort)),
            };
            let kinds = match kind_values(items) {
                Ok(kinds) => kinds,
                Err(why) => {
                    let Actor::Party { reply, .. } = act.by else { unreachable!("client party act") };
                    return Err(Box::new(kit::Event::Reply { to: reply, reply: people::Reply::Refused(why) }));
                }
            };
            root::PartyInput::Act { act, carrying, models, kinds }
        }
        party::In::SignIn { until, reply_to, identity, held } => {
            root::PartyInput::SignedIn { until, reply_to, identity, held }
        }
        party::In::Whose { reply_to, sign_in } => root::PartyInput::Whose { reply_to, sign_in },
        party::In::Renew { reply_to, sign_in } => root::PartyInput::Renew { reply_to, sign_in },
        party::In::SignOut { reply_to, sign_in } => root::PartyInput::SignOut { reply_to, sign_in },
        party::In::PublicRead { reply, read } => root::PartyInput::PublicRead { reply, read },
        party::In::Read { reader: core::reads::Reader::Party { reply, sign_in }, read } => {
            root::PartyInput::Read { reply_to: reply, sign_in, read: Box::new(read) }
        }
        party::In::Watch { watcher, sign_in, subject, window } => {
            root::PartyInput::Watch { watcher, sign_in, subject, window }
        }
        party::In::WatchRun { watcher, sign_in, task, turn, offset } => {
            root::PartyInput::WatchRun { watcher, sign_in, task, turn, offset }
        }
        party::In::Unwatch { watcher } => root::PartyInput::Unwatch { watcher },
        party::In::Delivered { watcher } => root::PartyInput::Delivered { watcher },
        party::In::StreamDelivered { watcher } => root::PartyInput::StreamDelivered { watcher },
        party::In::Read {
            reader: core::reads::Reader::Run { .. } | core::reads::Reader::Application { .. }, ..
        }
        | party::In::ReadFacts { .. }
        | party::In::WatchTaskForApplication { .. }
        | party::In::UnwatchTaskForApplication { .. } => return Err(Box::new(kit::Event::Abort)),
    };
    Ok(value)
}

fn is_party(by: &Actor) -> bool {
    match by {
        Actor::Party { .. } => true,
        Actor::Deployment { .. } | Actor::Run { .. } | Actor::Procedure { .. } => false,
    }
}

/// Decode complete values at the schema ceilings before the root routes them
/// (temper/docs/design/domain/routing.md, 6).
fn kind_values(items: &[core::settings::Item]) -> Result<Box<[root::KindValue]>, people::Refusal> {
    use core::settings as s;
    let ceilings = temper_client_protocol_wire::v1::CEILINGS;
    let bounds = temper_engine_smith::kinds::Bounds {
        segments: ceilings.landing_pattern_segments,
        segment_bytes: ceilings.landing_pattern_segments_item,
        gates: ceilings.landing_rule_gates,
        approvals: ceilings.landing_rule_approvals,
    };
    let mut values = skein_lib::List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
    for (index, item) in items.iter().enumerate() {
        let s::Setting::Application { kind, scope, number } = item.setting else { continue };
        if !temper_client_protocol_wire::settings_kind(kind) {
            continue;
        }
        let value = match &item.edit {
            s::Edit::Removed | s::Edit::Reset => continue,
            s::Edit::Set(s::Value::Application(bytes)) => temper_engine_smith::kinds::decode(kind, bytes, &bounds),
            s::Edit::Set(_) => None,
        };
        let Some(value) = value else {
            return Err(people::Refusal::NotWellFormed {
                at: u32::try_from(index).expect("bounded item index").checked_add(1).expect("item count fits"),
                why: people::Malformed::Settings {
                    setting: item.setting,
                    fault: people::SettingFault::Shape,
                    detail: None,
                },
            });
        };
        values.push(root::KindValue { kind, scope, number, value }).expect("one value per set item");
    }
    Ok(values.into_boxed())
}

/// One immediate or released output belonging to the clients' component.
#[must_use]
pub fn to_component(request: root::PartyRequest) -> Option<kit::Event> {
    match request {
        root::PartyRequest::Catalogue { models } => {
            Some(kit::Event::Catalogue { models: kit::translate::llm::catalogue(&models) })
        }
        root::PartyRequest::SignInRefused { to } => Some(kit::Event::SignInRefused { to }),
        root::PartyRequest::WatchRefused { watcher, why } => Some(kit::Event::WatchRefused { watcher, why }),
        root::PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing } => {
            let call = match call {
                Some(call) => Some(*call),
                None => None,
            };
            Some(kit::Event::RunText { watcher, turn, from, to, text, cut, call, writing })
        }
        root::PartyRequest::Deliver(delivery) => delivered(delivery),
    }
}
fn delivered(delivery: root::Delivery) -> Option<kit::Event> {
    match delivery {
        root::Delivery::Public { reply, answer } => Some(kit::Event::Public { reply, answer: *answer }),
        root::Delivery::WebReply { to, reply } => Some(kit::Event::Reply { to, reply }),
        root::Delivery::CarriedUnused { number } => {
            Some(kit::Event::Application(kit::FromApplication::Unused { number }))
        }
        root::Delivery::Read { reply, answer } => Some(kit::Event::Read { reply, answer }),
        root::Delivery::Document { watcher, document } => Some(kit::Event::Delivery { watcher, document }),
        root::Delivery::WatchEnded { watcher, why } => Some(kit::Event::WatchEnded { watcher, why }),
        root::Delivery::Bases { watcher, rows } => {
            use temper_client_protocol_wire as wire;
            match crate::family::bases(&rows, &wire::v1::CEILINGS) {
                Some(record) => Some(kit::Event::Application(kit::FromApplication::Delivery {
                    watcher,
                    family: wire::FORGE,
                    record,
                })),
                None => Some(kit::Event::Abort),
            }
        }

        // Durable results are read through the core's existing documents and
        // watches, as in the reference's Held::Result routing.
        root::Delivery::Push(_)
        | root::Delivery::Providers(..)
        | root::Delivery::WorkerFigures { .. }
        | root::Delivery::PlaygroundNote { .. }
        | root::Delivery::Forges { .. }
        | root::Delivery::Application { .. }
        | root::Delivery::ForgeDocument { .. }
        | root::Delivery::Trials { .. }
        | root::Delivery::Ways { .. }
        | root::Delivery::Approvals { .. }
        | root::Delivery::Panel { .. }
        | root::Delivery::SourceSignedOut { .. }
        | root::Delivery::Result { .. }
        | root::Delivery::Host(_)
        | root::Delivery::Link { .. }
        | root::Delivery::ModelGiven { .. }
        | root::Delivery::ProjectMade { .. }
        | root::Delivery::RoleActed { .. }
        | root::Delivery::ProjectReleased { .. }
        | root::Delivery::FindingsOwned { .. }
        | root::Delivery::ForgeCommitted { .. }
        | root::Delivery::MilestoneNext { .. }
        | root::Delivery::TakeForgeAdoption { .. }
        | root::Delivery::ForgeCall { .. }
        | root::Delivery::Bound { .. }
        | root::Delivery::Procedure { .. }
        | root::Delivery::Hosting(_)
        | root::Delivery::AssignedJob { .. }
        | root::Delivery::Assigned { .. }
        | root::Delivery::ForgeRead { .. }
        | root::Delivery::PartLoad { .. }
        | root::Delivery::EngineStore(_)
        | root::Delivery::Restarting { .. }
        | root::Delivery::LimitSettingsCommitted { .. }
        | root::Delivery::Drained
        | root::Delivery::Refuse { .. }
        | root::Delivery::PartBusy { .. }
        | root::Delivery::OutputBusy { .. }
        | root::Delivery::TurnBusy { .. }
        | root::Delivery::Resume(_)
        | root::Delivery::Load { .. } => None,
    }
}
/// Refuse decisions while restoration or the first periods are incomplete.
#[must_use]
#[expect(clippy::match_same_arms, reason = "Whose keeps its explicit not-ready answer beside the party refusals")]
pub fn not_ready(input: root::PartyInput) -> Option<kit::Event> {
    match input {
        root::PartyInput::PublicRead { reply, .. } => {
            Some(kit::Event::Public { reply, answer: core::PublicAnswer::Busy })
        }
        root::PartyInput::Whose { reply_to, .. } | root::PartyInput::Renew { reply_to, .. } => {
            Some(kit::Event::Reply { to: reply_to, reply: people::Reply::Again(people::Again::NotReady) })
        }
        root::PartyInput::Act { act, .. } => {
            let Actor::Party { reply, .. } = act.by else { unreachable!("client party act") };
            Some(kit::Event::Reply { to: reply, reply: people::Reply::Again(people::Again::NotReady) })
        }
        root::PartyInput::SignedIn { reply_to, .. }
        | root::PartyInput::SignOut { reply_to, .. }
        | root::PartyInput::Application { reply_to, .. } => {
            Some(kit::Event::Reply { to: reply_to, reply: people::Reply::Again(people::Again::NotReady) })
        }
        root::PartyInput::ForgeRead { reply: reply_to, .. } | root::PartyInput::Read { reply_to, .. } => {
            Some(kit::Event::Read { reply: reply_to, answer: core::reads::Answer::None(core::reads::Why::Busy) })
        }
        root::PartyInput::Watch { watcher, .. } | root::PartyInput::WatchRun { watcher, .. } => {
            Some(kit::Event::WatchRefused { watcher, why: core::WatchRefusal::Busy })
        }
        root::PartyInput::Unwatch { .. }
        | root::PartyInput::Delivered { .. }
        | root::PartyInput::StreamDelivered { .. }
        | root::PartyInput::StartRecurring { .. }
        | root::PartyInput::Period { .. }
        | root::PartyInput::ProcedureStep { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::{ReplyTo, Token};

    #[test]
    fn a_sign_in_cap_crosses_the_clients_boundary() {
        let reply_to = ReplyTo::new(Token::new(1));
        let identity = people::Identity {
            key: people::IdentityKey { provider: 0, subject: Box::new([1]) },
            login: b"person".as_slice().into(),
            name: b"Person".as_slice().into(),
        };
        let cap = skein_lib::Wall::from_nanos(1200);
        let input = to_root(party::In::SignIn { reply_to, identity: identity.clone(), held: None, until: Some(cap) })
            .expect("client sign-in");
        let root::PartyInput::SignedIn { reply_to: to, identity: given, held, until } = input else {
            panic!("sign-in input")
        };
        assert_eq!((to, given, held, until), (ReplyTo::new(Token::new(1)), identity, None, Some(cap)));
    }

    fn settings_request(items: Box<[core::settings::Item]>) -> party::In {
        let change = Box::new(core::settings::Change { against: 5, items, running: core::settings::Running::Stays });
        party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                Actor::Party { reply: ReplyTo::new(Token::new(1)), sign_in: 2, key: [3; 16] },
                jig_domain_contract::requests::ApplicationScope::Deployment,
                jig_domain_contract::ops::Op::ChangeSettings {
                    against: change.against,
                    digest: [4; 32],
                    projects: core::settings::application::projects(&change.items),
                },
            )),
            carrying: Some(core::Carrying::Settings(change)),
            models: Box::new([]),
        }
    }

    #[test]
    fn an_owner_settings_request_crosses_the_clients_boundary() {
        let event = settings_request(Box::new([]));
        let input = to_root(event).expect("client settings request");
        let root::PartyInput::Act { act, carrying: Some(jig_domain_core::Carrying::Settings(change)), .. } = &input
        else {
            panic!("settings request")
        };
        let Actor::Party { sign_in, key, .. } = &act.by else { panic!("settings request") };
        let [jig_domain_contract::ops::Op::ChangeSettings { digest, .. }] = act.ops.as_slice() else {
            panic!("settings request")
        };
        assert_eq!((*sign_in, *key, *digest, change.against), (2, [3; 16], [4; 32], 5));
        let Some(kit::Event::Reply { reply: people::Reply::Again(people::Again::NotReady), .. }) = not_ready(input)
        else {
            panic!("settings request must be retried until ready");
        };
    }

    #[test]
    fn a_clients_settings_values_reach_the_root_typed() {
        use temper_engine_domain_forge::settings::{StatusAgent, TemplateGoal, Value};
        for (kind, scope, number, value) in [
            (9, 0, 1, Value::CharterWords(b"Reviews changes".as_slice().into())),
            (11, 0, 4, Value::Goal(TemplateGoal { design: true, close_out: true })),
            (23, 1, 1, Value::StatusAgent(StatusAgent { on: true })),
        ] {
            let bytes = temper_engine_smith::kinds::encode(&value);
            let size = u32::try_from(bytes.len()).expect("setting encoding");
            let event = settings_request(Box::new([core::settings::Item {
                setting: core::settings::Setting::Application { kind, scope, number },
                edit: core::settings::Edit::Set(core::settings::Value::Application(bytes)),
            }]));
            let root::PartyInput::Act { act: _, carrying: Some(jig_domain_core::Carrying::Settings(_)), kinds, .. } =
                to_root(event).expect("client settings")
            else {
                panic!("settings change")
            };
            assert_eq!(
                kinds.as_ref(),
                &[root::KindValue {
                    kind,
                    scope,
                    number,
                    value: temper_engine_domain_forge::settings::SizedValue { value, size }
                }]
            );
        }
    }

    #[test]
    fn malformed_boolean_settings_are_refused_at_the_entrance() {
        use jig_domain_core::settings::{Edit, Item, Setting, Value};
        for (kind, scope) in [(20, 0), (23, 1)] {
            for bytes in [b"".as_slice(), b"\x02", b"\x01\x00"] {
                let setting = Setting::Application { kind, scope, number: 1 };
                let event =
                    settings_request(Box::new([Item { setting, edit: Edit::Set(Value::Application(bytes.into())) }]));
                let Err(answer) = to_root(event) else { panic!("kind {kind} should be refused: {bytes:?}") };
                let kit::Event::Reply { to, reply } = *answer else { panic!("a malformed settings reply") };
                assert_eq!(to, ReplyTo::new(Token::new(1)));
                assert_eq!(
                    reply,
                    people::Reply::Refused(people::Refusal::NotWellFormed {
                        at: 1,
                        why: people::Malformed::Settings { setting, fault: people::SettingFault::Shape, detail: None },
                    })
                );
            }
        }
    }

    #[test]
    fn a_timeline_page_crosses_the_temper_clients_boundary() {
        use jig_domain_core::reads::{Answer, Read, Reader, TimelinePage};
        use jig_domain_core::tasks::timeline::{TimelineEvent, TimelineKind, TimelineTask};
        use skein_lib::{List, Wall};

        let token = Token::new(1);
        let read = Read::Timeline { task: 3, after: None };
        let input =
            party::In::Read { reader: Reader::Party { reply: ReplyTo::new(token), sign_in: 2 }, read: read.clone() };
        let root::PartyInput::Read { reply_to, sign_in, read: asked } = to_root(input).expect("Jig client read") else {
            panic!("a timeline is a Jig read, not a forge read")
        };
        assert_eq!((reply_to, sign_in, *asked), (ReplyTo::new(token), 2, read));

        let fact = TimelineEvent {
            number: 1,
            at: Wall::from_nanos(10),
            task: TimelineTask { task: 3, title: b"A part of the work".as_slice().into() },
            kind: TimelineKind::FirstStart,
        };
        let answer =
            Answer::Timeline(Box::new(TimelinePage { events: List::from_boxed(Box::new([fact])), next: None }));
        let sent =
            root::PartyRequest::Deliver(root::Delivery::Read { reply: ReplyTo::new(token), answer: answer.clone() });
        let Some(kit::Event::Read { reply: received, answer: shown }) = to_component(sent) else {
            panic!("deliver the Jig timeline to its read exchange")
        };
        assert_eq!((received, shown), (ReplyTo::new(token), answer));
    }

    #[test]
    fn a_client_cannot_send_an_internal_run_read() {
        // Settings commit is not expressible on this port. A forged run reader
        // uses the shared Reader type, but must still abort at the client entrance.
        let input = party::In::Read {
            reader: core::reads::Reader::Run {
                to: ReplyTo::new(Token::new(1)),
                key: core::CallKey { task: 1, attempt: 1, completion: 1, position: 0 },
                standing: core::reads::Standing::Itself,
            },
            read: core::reads::Read::Settings,
        };
        let Err(event) = to_root(input) else { panic!("internal run read admitted") };
        let kit::Event::Abort = *event else { panic!("internal run read must abort the client") };
    }
}
