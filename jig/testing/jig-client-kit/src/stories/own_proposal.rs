//! One family page presents jig's first proposal itself.
use super::*;
use crate::{PARTY, TASK};
const ITEM: u64 = 1;
/// The application page composes a proposal whose funding must be shown.
#[must_use]
pub fn world(seed: u64) -> World<Test, Scripted> {
    let mut world = proposal_world(seed);
    world.front().compositions.insert(
        jig_client_test_domain::first::Address { project: 1, item: ITEM },
        jig_client_test_domain::family::PageComposition {
            lead: jig_client::contract::ObjectKey::Task(TASK),
            second: None,
            proposals: list([proposal().key]),
        },
    );
    let mut state = Family::default();
    state.documents.insert(
        jig_client_test_domain::family::Subject {
            scope: jig_client_test_domain::family::Scope::Project(1),
            kind: jig_client_test_domain::family::Kind::Item(ITEM),
        },
        jig_client_test_domain::family::Document::Connector(
            jig_client_test_domain::connector_values::ConnectorDocument {
                subject: jig_client_test_domain::family::Subject {
                    scope: jig_client_test_domain::family::Scope::Project(1),
                    kind: jig_client_test_domain::family::Kind::Item(ITEM),
                },
                value: Box::new(jig_client_test_domain::connector_values::ClientDocument::Object {
                    object: ITEM,
                    now: jig_client_test_domain::connector_values::ApplicationObject { revision: 1, value: 1 },
                }),
            },
        ),
    );
    world
        .front()
        .engine
        .act_application(skein_lib::Time::ZERO, Wall::EPOCH, jig_client_test_domain::FIRST, 1, state, vec![])
        .expect("family proposal fixture fits");
    world
}
/// Navigation to the family-owned page.
#[must_use]
pub fn address() -> RootAddress {
    RootAddress::First(jig_client_test_domain::first::Address { project: 1, item: ITEM })
}
/// The same view omitting its decision's effects, for the referee's negative story.
#[must_use]
pub fn hidden(seed: u64) -> (jig_client_test_domain::Domain, jig_client_test_view::View<'static>) {
    let (root, mut view) = crate::test::new(&crate::test::limits(), seed);
    view.hide_proposal_effect();
    (root, view)
}
/// The person sees the application's dialog before deciding.
#[must_use]
pub fn person() -> Vec<skein_fake_person::Step<RootAddress>> {
    use skein_fake_person::{Find, Step, Target};
    use skein_ui::Role;
    const WITHIN: Duration = Duration::from_secs(1);
    vec![
        Step::See { find: Find::named(Role::Region, b"Family proposal"), within: WITHIN },
        Step::Press {
            find: Find::named(Role::Button, b"Accept")
                .within(Box::new([Target::Role { role: Role::Region, name: Box::from(*b"Family proposal") }])),
        },
        Step::See { find: Find::named(Role::Dialog, b"Review family proposal"), within: WITHIN },
        Step::Press { find: Find::named(Role::Button, b"Confirm") },
    ]
}
/// The party this fixture signs in.
pub const PERSON: u64 = PARTY;
