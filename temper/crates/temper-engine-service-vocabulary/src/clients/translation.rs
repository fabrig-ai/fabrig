//! Clients' events and the root's party vocabulary, without retained state.
use alloc::boxed::Box;
use jig_domain_contract::ops::Actor;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_protocol_engine_clients as kit;
use temper_engine_domain as root;

/// Room for a moved client document in the account store.
#[must_use]
pub fn moved_bytes(limits: &jig_protocol_config::Limits) -> u64 {
    jig_protocol_accounts::moved::bound(&limits.driver.client.document)
}

/// Translate the core events the clients' component issues. An internal core
/// event on this boundary aborts the component instead of deciding root work.
pub fn to_root(event: core::Event) -> Result<root::PartyInput, Box<kit::Event>> {
    let value = match event {
        core::Event::Act { act, carrying, models } => {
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
        core::Event::SignIn { until, reply_to, identity, held } => {
            root::PartyInput::SignedIn { until, reply_to, identity, held }
        }
        core::Event::People(people::Event::Whose { reply_to, sign_in }) => {
            root::PartyInput::Whose { reply_to, sign_in }
        }
        core::Event::People(people::Event::SignOut { reply_to, sign_in }) => {
            root::PartyInput::SignOut { reply_to, sign_in }
        }
        core::Event::PublicRead { reply, read } => root::PartyInput::PublicRead { reply, read },
        core::Event::Read { reader: core::reads::Reader::Party { reply, sign_in }, read } => {
            root::PartyInput::Read { reply_to: reply, sign_in, read: Box::new(read) }
        }
        core::Event::Watch { watcher, sign_in, subject, window } => {
            root::PartyInput::Watch { watcher, sign_in, subject, window }
        }
        core::Event::WatchRun { watcher, sign_in, task, turn, offset } => {
            root::PartyInput::WatchRun { watcher, sign_in, task, turn, offset }
        }
        core::Event::Unwatch { watcher } => root::PartyInput::Unwatch { watcher },
        core::Event::Delivered { watcher } => root::PartyInput::Delivered { watcher },
        core::Event::StreamDelivered { watcher } => root::PartyInput::StreamDelivered { watcher },
        core::Event::MoveRecipes { .. }
        | core::Event::ProjectCharters(_)
        | core::Event::SettingsCommit { .. }
        | core::Event::SubscribeTopic { .. }
        | core::Event::Settling
        | core::Event::Stopping
        | core::Event::Waits { .. }
        | core::Event::Marked { .. }
        | core::Event::PublicDurable { .. }
        | core::Event::ApplicationPart { .. }
        | core::Event::ProjectionSettled { .. }
        | core::Event::EffectStart { .. }
        | core::Event::EffectDeadline
        | core::Event::RunCall { .. }
        | core::Event::RunInput { .. }
        | core::Event::RunText { .. }
        | core::Event::RunGuides { .. }
        | core::Event::Tasks(..)
        | core::Event::StartRecurring { .. }
        | core::Event::ConnectorRepair { .. }
        | core::Event::PersonTask { .. }
        | core::Event::Period { .. }
        | core::Event::People(..)
        | core::Event::Fleet(..)
        | core::Event::NamedAnswer { .. }
        | core::Event::ProcedureStep { .. }
        | core::Event::Account(..)
        | core::Event::View(..)
        | core::Event::Notes(..)
        | core::Event::Read { reader: core::reads::Reader::Run { .. }, .. } => return Err(Box::new(kit::Event::Abort)),
    };
    Ok(value)
}

fn is_party(by: &Actor) -> bool {
    match by {
        Actor::Party { .. } => true,
        Actor::Deployment { .. } | Actor::Run { .. } => false,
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
            Some(kit::Event::RunText { watcher, turn, from, to, text, cut, call, writing })
        }
        root::PartyRequest::Deliver(delivery) => delivered(delivery),
    }
}
fn delivered(delivery: root::Delivery) -> Option<kit::Event> {
    match delivery {
        root::Delivery::Public { reply, answer, .. } => Some(kit::Event::Public { reply, answer }),
        root::Delivery::WebReply { to, reply } => Some(kit::Event::Reply { to, reply }),
        root::Delivery::CarriedUnused { number } => {
            Some(kit::Event::Application(kit::FromApplication::Unused { number }))
        }
        root::Delivery::Read { reply, answer } => Some(kit::Event::Read { reply, answer }),
        root::Delivery::Document { watcher, document } => Some(kit::Event::Delivery { watcher, document }),
        root::Delivery::WatchEnded { watcher, why } => Some(kit::Event::WatchEnded { watcher, why }),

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
        | root::Delivery::ProjectMade { .. }
        | root::Delivery::ProjectReleased { .. }
        | root::Delivery::MoveStanding { .. }
        | root::Delivery::FindingsOwned { .. }
        | root::Delivery::ForgeCommitted { .. }
        | root::Delivery::TakeForgeAdoption { .. }
        | root::Delivery::ForgeCall { .. }
        | root::Delivery::Bound { .. }
        | root::Delivery::Procedure { .. }
        | root::Delivery::Hosting(_)
        | root::Delivery::Fleet(_)
        | root::Delivery::AssignedJob { .. }
        | root::Delivery::Assigned { .. }
        | root::Delivery::ForgeRead { .. }
        | root::Delivery::PartLoad { .. }
        | root::Delivery::EngineStore(_)
        | root::Delivery::PublicWait { .. }
        | root::Delivery::Restarting { .. }
        | root::Delivery::LimitSettingsCommitted { .. }
        | root::Delivery::Drained
        | root::Delivery::Refuse { .. }
        | root::Delivery::PartBusy { .. }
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
        root::PartyInput::Whose { reply_to, .. } => {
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
        let input = to_root(core::Event::SignIn { reply_to, identity: identity.clone(), held: None, until: Some(cap) })
            .expect("client sign-in");
        let root::PartyInput::SignedIn { reply_to: to, identity: given, held, until } = input else {
            panic!("sign-in input")
        };
        assert_eq!((to, given, held, until), (ReplyTo::new(Token::new(1)), identity, None, Some(cap)));
    }

    #[test]
    fn an_owner_settings_request_crosses_the_clients_boundary() {
        let event = {
            let change = Box::new(core::settings::Change {
                against: 5,
                items: Box::new([]),
                running: core::settings::Running::Stays,
            });
            core::Event::Act {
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
        };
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
    fn a_clients_project_ways_reaches_the_root_typed() {
        use temper_engine_domain_forge::settings::{ProjectWays, TemplateGoal, Value};
        for (kind, scope, number, value) in [
            (7, 1, 1, Value::Ways(ProjectWays { drafts: true, goals: false, changes: true, way: 4 })),
            (
                8,
                1,
                1,
                Value::Classes(temper_protocol_reaches::Classes::stock(temper_protocol_reaches::Way::AgentsReview)),
            ),
            (9, 0, 1, Value::CharterWords(b"Reviews changes".as_slice().into())),
            (
                10,
                1,
                1,
                Value::ProjectWords(temper_engine_domain_forge::settings::ProjectWords {
                    headline: b"Our way".as_slice().into(),
                    lede: b"We review changes.".as_slice().into(),
                }),
            ),
            (11, 0, 4, Value::Goal(TemplateGoal { design: true, close_out: true })),
        ] {
            let bytes = temper_engine_smith::kinds::encode(&value);
            let size = u32::try_from(bytes.len()).expect("ways encoding");
            let event = {
                let change = Box::new(core::settings::Change {
                    against: 5,
                    running: core::settings::Running::Stays,
                    items: Box::new([core::settings::Item {
                        setting: core::settings::Setting::Application { kind, scope, number },
                        edit: core::settings::Edit::Set(core::settings::Value::Application(bytes)),
                    }]),
                });
                core::Event::Act {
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
            };
            let root::PartyInput::Act { act: _, carrying: Some(jig_domain_core::Carrying::Settings(_)), kinds, .. } =
                to_root(event).expect("client ways")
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
    fn a_client_cannot_send_the_internal_settings_commit() {
        let Err(event) = to_root(core::Event::SettingsCommit { room: 1 }) else { panic!("internal commit admitted") };
        let kit::Event::Abort = *event else {
            panic!("internal settings commit must abort the client");
        };
    }
}
