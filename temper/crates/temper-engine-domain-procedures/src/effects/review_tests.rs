use super::{forge, forge_change, landing_reviewers};
use jig_domain_contract::ops::Role;
use jig_domain_contract::settings::{Member, PartyKind, Roster};
use skein_forge::api::{Provenance, Review, Verdict};
use skein_lib::{Env, Time, Wall};
use temper_engine_domain_settings::startup::forge_limits;
use temper_engine_step_kit::{change_row::change_row, start::limits};

#[test]
fn landing_reviews_exclude_the_writer_and_map_human_accounts_to_project_roles() {
    enum Expected {
        Ignored,
        Mapped(u64, Role),
        Unmapped,
    }

    let row = change_row(Some(1));
    let number = row.repository.forge;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: limits() };
    let config = forge::Config {
        namespace: b"root".as_slice().into(),
        writers: Box::new([skein_forge_client::Writer { forge: number, author: 1 }]),
        push: None,
    };
    let domain = forge::Domain::new(&forge_limits(&env.limits), 7, config, &[], &[], false).expect("bounded forge");
    let member = |account, person, role| Member {
        number: person,
        kind: PartyKind::Person,
        role,
        identity: forge::user_key(number, account),
    };
    // Even a writer account that would otherwise map to an owner never supplies a review.
    let roster = Roster {
        scope: 1,
        members: Box::new([member(1, 21, Role::Owner), member(3, 23, Role::Member), member(7, 27, Role::Owner)]),
    };
    let head = [1; 32];
    let mut evidence = forge::ChangeEvidence {
        behind: None,
        nearest_write: None,
        readback_owed: false,
        touched: forge::Touched::UNKNOWN,
        temper_dir: forge::TemperDirEvidence::UNCOVERED,
        prior: row.change.clone(),
        head: Some(head),
        base_tip: [2; 32],
        contains_base: forge_change::Status::Passed,
        ci: forge_change::Status::Passed,
        gates: Box::new([]),
        reviews: Box::new([]),
        reviews_complete: true,
        size: None,
    };
    for (author, verdict, expected) in [
        (1, Verdict::Approve, Expected::Ignored),
        (3, Verdict::Approve, Expected::Mapped(23, Role::Member)),
        (6, Verdict::Approve, Expected::Unmapped),
        (7, Verdict::RequestChanges, Expected::Mapped(27, Role::Owner)),
    ] {
        evidence.reviews = Box::new([Review {
            id: 1,
            provenance: Provenance::Unknown,
            revision: 1,
            author,
            verdict,
            commit: head,
            key: None,
            body: Box::new([]),
            at: Time::ZERO,
            official: true,
        }]);
        let facts = landing_reviewers(&domain, &env, &row, &evidence, &roster).expect("bounded reviews");
        match expected {
            Expected::Ignored => {
                assert!(facts.reviewers.is_empty(), "the forge writer cannot supply a review");
                assert!(facts.unmapped.is_empty(), "the forge writer is not an unmapped human");
            }
            Expected::Mapped(person, role) => {
                let [review] = facts.reviewers.as_ref() else { panic!("expected a mapped review from {author}") };
                assert_eq!(
                    (review.person, review.role, review.head, review.verdict),
                    (person, role.number(), head, verdict)
                );
                assert!(facts.unmapped.is_empty());
            }
            Expected::Unmapped => {
                assert!(facts.reviewers.is_empty(), "an unmapped account cannot supply a person's review");
                let [review] = facts.unmapped.as_ref() else { panic!("expected an unmapped review from {author}") };
                assert_eq!((review.account, review.head, review.verdict), (author, head, verdict));
            }
        }
    }
}
