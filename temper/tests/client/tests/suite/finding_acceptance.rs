//! The person answers a kept finding claim over the client wire (temper/docs/design/domain/finding-proofs.md, 9).
use jig_client_kit::harness::{Settings, Until, World};
use skein_fake_person::{Find, Step};
use skein_lib::Wall;
use skein_ui::Role;
use temper_client_world::{
    app::Temper,
    fixtures,
    front::{self, Joint},
};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::{store::Store, walking};

const PROJECT: u32 = 1;
const NUMBER: u32 = 1;
const CLAIM: u32 = 3;
const PULL: u64 = 48;
const TITLE: &[u8] = b"The reset fails";
const QUESTION: &[u8] = b"Does #48 fix finding 1/1: The reset fails?";

fn integrated_finding() -> Joint {
    let limits = front::engine_limits();
    let configs = std::array::from_fn(|_| {
        let mut config = walking::config(fixtures::SEED);
        config.core.connectors = Box::new([fixtures::FORGE]);
        config
    });
    let mut front = Joint::with_engine(
        fixtures::SEED,
        &fixtures::domain_limits(),
        Store::with_limits(&limits),
        configs,
        &limits,
        1,
    );
    let driver = &mut front.engine;
    let filer = forge::Filer::Party(fixtures::PARTY);
    let at = Wall::EPOCH;
    let mut row = driver
        .root
        .forge()
        .prepare_file_finding(
            &driver.env.limits.forge,
            at,
            filer,
            forge::FileFinding {
                project: PROJECT,
                kind: forge::FindingKind::Feedback,
                severity: forge::Severity::High,
                area: None,
                title: TITLE.into(),
                body: b"The reset does not clear the selection".as_slice().into(),
                proof: None,
                proof_why: None,
            },
        )
        .expect("feedback finding")
        .row;
    assert_eq!(row.number, NUMBER);
    let merge = [0x12; 32];
    row.state = forge::FindingState::Claimed;
    row.claims = CLAIM;
    row.claim = Some(forge::findings::FindingClaim {
        number: CLAIM,
        change: 404,
        pull: Some(PULL),
        repository: skein_forge::api::Repository { forge: fixtures::FORGE, repository: 7 },
        branch: b"main".as_slice().into(),
        commits: Box::new([merge]),
        test: None,
        integrated: Some(forge::ClaimIntegration { commit: merge, at }),
        sources: Box::new([]),
        missed: Box::new([]),
    });
    row.ask = Some(forge::findings::FindingAsk {
        claim: CLAIM,
        asked: Some(fixtures::PARTY),
        since: at,
        due: Some(forge::findings::holding_next_due(at)),
        raised: false,
        why: None,
    });
    driver.store.seed(Box::new([engine::Record::Forge { row: Box::new(forge::Stored::Finding(row)) }]), Box::new([]));
    driver.reopen(driver.restart_configuration());
    driver.settle();
    assert!(driver.root.forge().finding(PROJECT, NUMBER).is_some_and(|finding| finding.pending_ask().is_some()));
    front
}

#[test]
fn accepting_the_card_proves_the_finding_and_removes_its_ask() {
    let mut world = World::<Temper, Joint>::new(
        Settings { seed: fixtures::SEED, words: fixtures::decision_words(), ..Settings::default() },
        integrated_finding(),
    );
    world.randomness(0, 0, 0);
    let person =
        world.client_with(fixtures::PARTY, fixtures::inbox(), fixtures::domain_limits(), fixtures::browser_root);
    let link = super::need_link(QUESTION);
    let accept = Find::exactly_named(Role::Button, b"Accept");
    world.person(
        person,
        vec![
            Step::See { find: link.clone(), within: fixtures::WITHIN },
            Step::Press { find: link },
            Step::See { find: accept.clone(), within: fixtures::WITHIN },
            Step::Press { find: accept.clone() },
            Step::Gone { find: accept, within: fixtures::WITHIN },
        ],
    );
    let outcome = world.run(Until::Done);
    assert_eq!(outcome.verdict, skein_world::domain::Verdict::Passed, "{outcome:?}");
    let finding = world.front().engine.root.forge().finding(PROJECT, NUMBER).expect("kept finding");
    assert!(finding.closed());
    assert!(finding.ask.is_none());
    let proof = finding.proved.as_ref().expect("the person's answer is the proof");
    assert_eq!(proof.claim, CLAIM);
    assert_eq!(proof.evidence, forge::ProofEvidence::Person(forge::ProvedPerson { party: fixtures::PARTY }));
}
