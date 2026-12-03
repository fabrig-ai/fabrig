use skein_forge::api;
use temper_client_domain::{Limits, forge as client};
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain::ApplicationAnswer;
use temper_engine_domain_forge as engine;
use temper_engine_service_vocabulary::{family, limits};

const REPOSITORY: api::Repository = api::Repository { forge: 1, repository: 42 };
const OWNER: &[u8] = b"acme";
const NAME: &[u8] = b"shop";
const LANDING: &[u8] = b"main";
const INSTALLATION: u64 = 7;
const ACCOUNT: u64 = 11;

fn shells() -> [(&'static str, Limits); 4] {
    [
        ("terminal", temper_client_shell_terminal::limits::native().client),
        ("web", temper_client_shell_web::limits::client_for(false)),
        ("web small window", temper_client_shell_web::limits::client_for(true)),
        ("tools", temper_client_tools::limits::client()),
    ]
}

fn adopted(protection: engine::Protection) -> engine::AdoptedRepository {
    engine::AdoptedRepository {
        repository: REPOSITORY,
        owner: OWNER.into(),
        name: NAME.into(),
        landing: LANDING.into(),
        role: engine::Role::Fork,
        home: true,
        kinds: engine::Kinds {
            read: true,
            push: false,
            open: false,
            land: false,
            review: false,
            status: false,
            comment: false,
            issue: false,
            branch: false,
        },
        protection,
    }
}

fn adoption_answer(adoption: engine::AdoptedRepository) -> jig_client::Answered {
    let answer = ApplicationAnswer::Adopt(engine::ApplicationOutcome::Adopted(adoption));
    let bytes = family::answer(Some(answer), &w::CEILINGS, &jig_protocol_config::stock().clients.wire)
        .expect("engine encodes the adopted repository");
    jig_client::Answered::Family(jig_client::Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes })
}

fn words(fill: u8, bytes: u32) -> Box<[u8]> {
    let mut words = skein_lib::bytes::zeroed(skein_lib::usize_of(bytes));
    words.fill(fill);
    words
}

fn contexts(count: u32, item_bytes: u32) -> Box<[Box<[u8]>]> {
    (0..count)
        .map(|index| {
            let mut context = words(b'x', if index == 0 { item_bytes } else { 1 });
            *context.last_mut().expect("context is nonempty") = b'!' + u8::try_from(index).expect("wire check index");
            context
        })
        .collect()
}

fn read_protection(branch: &[u8], contexts: &[Box<[u8]>]) {
    let protection = engine::Protection::Rule(api::Protection {
        branch: branch.into(),
        contexts: contexts.into(),
        approvals: 2,
        dismiss_stale: true,
        queue: false,
        signatures: false,
        linear: false,
        code_owners: false,
        bypass: api::Bypass::Never,
    });
    let answer = adoption_answer(adopted(protection));
    for (shell, limits) in shells() {
        let got = client::answer(&limits, &answer);
        let Some(client::Answer::Adopted(adoption)) = got else {
            panic!("{shell}: expected an adopted outcome, got {got:?}");
        };
        let client::Protection::Rule(rule) = adoption.protection else { panic!("{shell}: expected a rule") };
        assert_eq!(rule.contexts.as_ref(), contexts, "{shell}: complete rule contexts");
        assert_eq!(rule.branch.as_ref(), branch, "{shell}: whole rule branch");
    }
}

#[test]
fn every_shell_reads_all_checks_in_adopted_branch_rules() {
    let stock = limits::stock().forge_component;
    read_protection(LANDING, &contexts(stock.inner, stock.string_bytes));
}

#[test]
fn every_shell_reads_branch_rules_at_their_wire_ceilings() {
    let ceiling = w::CEILINGS;
    read_protection(&words(b'b', ceiling.rule_branch), &contexts(ceiling.rule_contexts, ceiling.rule_contexts_item));
}

fn forge_row(kind: engine::Kind, mode: engine::Mode) -> engine::Row {
    engine::Row {
        kind,
        mode,
        number: REPOSITORY.forge,
        host: b"forge.example".as_slice().into(),
        connection: engine::Connection::Connecting,
        offer: engine::Offer::NotOffered,
        first: None,
        starts_with: engine::StartsWith::Repository,
        installations: Box::default(),
        makings: Box::default(),
        repositories: Box::default(),
        failed: None,
        fetched: None,
        ended: None,
        app: None,
        web: None,
        owned: None,
        ended_stop: None,
        catching_up: None,
        read_only: false,
        admin: true,
    }
}

fn forge_document(row: engine::Row) -> Box<[u8]> {
    family::forges(engine::Forges { rows: Box::new([row]), full: Box::default() }, false, &w::CEILINGS)
        .expect("engine encodes the forges document")
}

fn read_forge_row(shell: &str, limits: &Limits, bytes: &[u8]) -> client::forges::Row {
    let bounds = client::wire_limits(&limits.forge).expect("shell forge bounds");
    let Some(rows) = client::family::forges(bytes, &bounds) else { panic!("{shell}: unreadable forges document") };
    rows.into_iter().next().unwrap_or_else(|| panic!("{shell}: expected a forge"))
}

#[test]
fn every_shell_reads_whole_first_repository_names() {
    let org = words(b'o', w::CEILINGS.first_repository_org);
    let repository = words(b'r', w::CEILINGS.first_repository_repository);
    let document = forge_document(engine::Row {
        first: Some(engine::First {
            org: org.clone(),
            repository: repository.clone(),
            state: engine::FirstState::Making,
            label: Box::default(),
            playground: false,
            sample: false,
        }),
        ..forge_row(engine::Kind::Forgejo, engine::Mode::Managed)
    });
    for (shell, limits) in shells() {
        let first = read_forge_row(shell, &limits, &document).first.expect("first repository");
        assert_eq!(first.org, org, "{shell}: whole first org");
        assert_eq!(first.repository, repository, "{shell}: whole first repository name");
    }
}

#[test]
fn every_shell_reads_a_made_repositorys_whole_default_branch() {
    let branch = words(b'b', w::CEILINGS.making_made_branch);
    let id = u64::from(REPOSITORY.repository);
    let document = forge_document(engine::Row {
        makings: Box::new([engine::RepositoryMaking {
            key: engine::MakingKey { forge: REPOSITORY.forge, org: OWNER.into(), name: NAME.into() },
            from: engine::MakeFrom::Empty,
            into: None,
            asked: skein_lib::Wall::from_nanos(0),
            copying: false,
            state: engine::MakingState::Made { id, branch: branch.clone() },
        }]),
        ..forge_row(engine::Kind::Forgejo, engine::Mode::Owned)
    });
    let expected = w::MakingState::Made(w::MakingMade { id, branch });
    for (shell, limits) in shells() {
        let makings = read_forge_row(shell, &limits, &document).makings;
        assert_eq!(makings.first().expect("made repository").state, expected, "{shell}: whole default branch");
    }
}

#[test]
fn every_shell_reads_a_whole_installation_account_login() {
    let login = words(b'l', w::CEILINGS.account_login);
    let document = forge_document(engine::Row {
        installations: Box::new([(
            INSTALLATION,
            engine::Installation { account: Some((ACCOUNT, login.clone())), stray: true, suspended: false },
        )]),
        ..forge_row(engine::Kind::GitHub, engine::Mode::Managed)
    });
    let expected = Some(client::forges::Account { id: ACCOUNT, login });
    for (shell, limits) in shells() {
        let installations = read_forge_row(shell, &limits, &document).installations;
        assert_eq!(installations.first().expect("installation").account, expected, "{shell}: whole login");
    }
}
