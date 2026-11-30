//! Check the kept and answering bijections against a small independent link table.
use skein_lib::{Env, Queue, Rng, Time, Token, Wall};
use std::collections::BTreeMap;
use temper_engine_domain_forge as forge;
use temper_engine_forge_world::LIMITS;

const FORGES: [u16; 2] = [1, 2];
const PEOPLE: std::ops::RangeInclusive<u64> = 1..=5;
const USERS: std::ops::RangeInclusive<u64> = 11..=15;
const WRITER: u64 = 11;
const BOX: forge::Link = forge::Link { person: 1, user: 12 };
const STEPS: u64 = 48; // Repeated changes over 25 possible pairs per forge.
const CLIENT: &[u8] = b"fixture-client";
const LOGIN: &[u8] = b"fixture-user";

fn record(number: u16, person: Option<forge::Link>) -> forge::ForgeRecord {
    let web = b"https://forge.example".as_slice();
    forge::ForgeRecord {
        number,
        kind: forge::Kind::Forgejo,
        mode: forge::Mode::Connected,
        state: forge::ForgeState::Kept,
        place: forge::Place {
            api: forge::Address { host: b"forge.example".as_slice().into(), port: 443, tls: None },
            git: web.into(),
            web: Some(web.into()),
        },
        git_program: None,
        read_only: false,
        bot: forge::Bot { login: b"writer".as_slice().into(), name: Box::new([]), email: Box::new([]) },
        asked: false,
        first: None,
        person,
        link_client: Some(CLIENT.into()),
    }
}

fn run(seed: u64, box_link: Option<forge::Link>) {
    let env = Env { now: Time::from_nanos(1), wall: Wall::EPOCH, limits: LIMITS };
    let config = forge::Config { push: None, namespace: b"links".as_slice().into(), writers: Box::new([]) };
    let mut domain = forge::Domain::new(&LIMITS, 0, config, &[], &[], box_link.is_some()).expect("forge domain");
    let mut out = Queue::uncapped();
    domain.restore_begin(env.wall);
    for number in FORGES {
        for record in [
            forge::Stored::Forge(record(number, box_link)),
            forge::Stored::Writer(skein_forge_client::Writer { forge: number, author: WRITER }),
        ] {
            forge::step(&mut domain, &env, forge::Event::Restore { record }, &mut out);
        }
    }
    forge::step(
        &mut domain,
        &env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut out,
    );
    while out.pop().is_some() {}
    let mut rng = Rng::new(seed);
    let mut kept = BTreeMap::new();
    let mut expected = BTreeMap::new();
    for number in 1..=STEPS {
        let forge = FORGES[usize::try_from(rng.below(2)).expect("two forge choices")];
        let person = PEOPLE.start() + rng.below(5);
        let user = USERS.start() + rng.below(5);
        let request = Token::new(number);
        forge::step(
            &mut domain,
            &env,
            forge::Event::LinkAccount {
                request,
                token: request,
                person: Some(person),
                call: forge::LinkAccount { forge, code: Some(b"AAAAA-AAAAA".as_slice().into()) },
            },
            &mut out,
        );
        assert_eq!(
            out.pop(),
            Some(forge::Request::LinkFinish { forge, person, request, code: b"AAAAA-AAAAA".as_slice().into() })
        );
        forge::step(
            &mut domain,
            &env,
            forge::Event::LinkFinished {
                forge,
                request,
                answer: forge::LinkEvidence::User { person, user, login: LOGIN.into() },
            },
            &mut out,
        );
        while let Some(action) = out.pop() {
            match action {
                forge::Request::Save { record: forge::Stored::PersonLink(row), .. } => {
                    kept.insert((row.forge, row.person), row.user);
                }
                forge::Request::Erase { key: forge::Key::PersonLink { forge, person } } => {
                    assert!(kept.remove(&(forge, person)).is_some());
                }
                forge::Request::ApplicationDone { .. } | forge::Request::PersonLinkNoted { .. } => {}
                other => panic!("unexpected link effect: {other:?}"),
            }
        }
        if user != WRITER {
            expected.retain(|&(f, _), u| f != forge || *u != user);
            expected.insert((forge, person), user);
        }
        assert_eq!(kept, expected, "durable bijection, seed {seed}, step {number}");
        for f in FORGES {
            let mut answering = expected.clone();
            if let Some(link) = box_link {
                answering.retain(|&(g, p), u| g != f || p != link.person && *u != link.user);
                answering.insert((f, link.person), link.user);
            }
            for p in PEOPLE {
                assert_eq!(domain.linked_user(f, p), answering.get(&(f, p)).copied());
                for u in USERS {
                    assert_eq!(domain.linked_person(f, u) == Some(p), answering.get(&(f, p)) == Some(&u));
                }
            }
            assert_eq!(domain.linked_person(f, WRITER), None);
        }
    }
}

#[test]
fn seeded_finishes_keep_a_bijection_below_the_box_link() {
    for seed in [3, 19, 207] {
        run(seed, None);
        run(seed, Some(BOX));
    }
}
