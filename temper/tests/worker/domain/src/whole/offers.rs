//! Copy delivery through the worker’s link and checkout (temper/docs/design/domain/copies/offers.md, 2).
//! The wake choice rides the offer's admission (temper/docs/design/domain/copies/wake.md, 2).
use super::{Event, REMOTE, World, agent, assignment, host, translate, wire};
use std::fmt::Write as _;
use temper_fake_checkout::git::Tree;
use temper_worker_domain::checkout::git::{Commit, Done};

const COPY: &[u8] = b"topic";
const OFFER: &[u8] = b"offer";
const DETACHED: &str = "; your checkout stays detached, as expected";

type Encode = fn(u32, &[u8], bool) -> Box<[u8]>;
type Decode = fn(&[u8]) -> wire::Answer;

struct Asked {
    lease: Option<[u8; 32]>,
    commit: [u8; 32],
    way: Box<[u8]>,
    wake: bool,
}

pub(super) struct Copy {
    reply: Box<[u8]>,
    decode: Decode,
    read: Option<Commit>,
    asked: Option<Asked>,
}

impl Copy {
    pub(super) fn ask(&mut self, ask: wire::Ask) -> Box<[u8]> {
        let ask = match ask {
            wire::Ask::CheckOfferWay { tag, branch, way } => {
                assert_eq!((tag, branch.as_ref()), (1, OFFER));
                assert!(way.is_some(), "the delivery names an exit");
                return b"admit copy".as_slice().into();
            }
            other => other,
        };
        let wire::Ask::Admit {
            tag,
            branch,
            expected,
            commit,
            offer,
            rewind: false,
            documents: None,
            documents_parent: None,
            claims: None,
            merge_base: None,
            finish_hook: false,
        } = ask
        else {
            panic!("a checked copy admits only code pushes: {ask:?}");
        };
        assert_eq!(tag, 1);
        if let Some(offer) = offer {
            assert_eq!(branch.as_ref(), OFFER);
            let way = offer.way.expect("the delivery named an exit");
            assert_eq!(
                (offer.title.as_ref(), offer.body.as_ref()),
                (b"Delivery".as_slice(), b"Worker story".as_slice())
            );
            assert_eq!(offer.finish, wire::FinishHook::None);
            assert!(offer.hook.is_none());
            assert_eq!(self.read.take(), Some(Commit::new(commit)), "the offer reads the checked commit's hooks");
            assert!(self.asked.replace(Asked { lease: expected, commit, way, wake: offer.wake }).is_none());
            b"admit offer".as_slice().into()
        } else {
            assert_eq!(branch.as_ref(), COPY);
            b"admit copy".as_slice().into()
        }
    }

    pub(super) fn answer(&self, bytes: &[u8]) -> host::AskAnswer {
        let answer = match bytes {
            b"admit copy" => b"admitted".as_slice().into(),
            b"admit offer" => self.reply.clone(),
            _ => panic!("unexpected ask: {bytes:?}"),
        };
        host::AskAnswer::Bytes(answer)
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> wire::Answer {
        (self.decode)(bytes)
    }

    pub(super) fn read_hook(&mut self, tree: &Tree, commit: Commit) -> Done {
        // These repos have no hooks, including at the committed tree under inspection.
        assert!(tree.keys().all(|path| !path.starts_with(b".temper/hooks")));
        assert!(self.read.replace(commit).is_none());
        Done::FinishHook { present: false, finish: temper_worker_domain::checkout::FinishHook::None, hook: None }
    }
}

fn start(seed: u64, decode: Decode) -> World {
    let mut world = World::new(seed);
    world.env.limits.host.application_ask_bytes = 1024;
    world.env.limits.host.application_answer_bytes = 1024;
    world.forge.create_branch(REMOTE, OFFER, world.first).expect("initial offer ref");
    world.copy_offers = Some(Copy { reply: Box::default(), decode, read: None, asked: None });
    world.connect().expect("connected");
    let Event::Assign { mut assignment, items } =
        assignment(world.first, world.run, world.run.raw(), wire::Start::Branch { branch: COPY.into() })
    else {
        panic!("copy assignment")
    };
    assignment.assignment.save = false;
    assignment.assignment.charter = super::protocol::copy_chat_charter();
    let mut items = items.expect("workspace items");
    let repo = &mut items.repositories[0];
    repo.copy = true;
    repo.save = Some(COPY.into());
    repo.admit = true;
    let wire::Access::Writable { offer, .. } = &mut repo.access else { panic!("copy workspace is writable") };
    *offer = Some(wire::Target { branch: OFFER.into(), expected: Some(translate::commit(world.first).raw()) });
    world.event(Event::Assign { assignment, items: Ok(items) }).expect("copy prepared");
    world.say(agent::Up::Admitted).expect("agent admitted");
    world
}

fn deliver(world: &mut World, way: &[u8], wake: Option<&[u8]>, completion: u32) -> agent::Delivery {
    let agent::Ask::Deliver { fields } = super::protocol::delivery(b"Delivery", b"Worker story") else {
        panic!("delivery ask")
    };
    let mut change = fields.into_value();
    let mut fields = change.fields.into_vec();
    fields.push(smith_domain_run::outcome::Field { name: b"way".as_slice().into(), value: way.into() });
    if let Some(value) = wake {
        fields.push(smith_domain_run::outcome::Field { name: b"wake".as_slice().into(), value: value.into() });
    }
    change.fields = fields.into_boxed_slice();
    let fields = agent::Fields::new(change, u64::MAX).expect("bounded delivery fields");
    world
        .say(agent::Up::Call {
            call: super::CALL,
            name: agent::CallName { activation: world.attempt.raw(), completion, position: 0 },
            deadline: world.env.now.saturating_add(super::Duration::from_secs(60)),
            ask: agent::Ask::Deliver { fields },
        })
        .expect("delivery settles");
    world.delivery_reply.take().expect("delivery answer")
}

fn head_text(raw: &[u8; 32]) -> String {
    let width = if raw[20..] == [0; 12] { 20 } else { 32 };
    let mut hex = String::new();
    for byte in &raw[..width] {
        write!(&mut hex, "{byte:02x}").expect("String write");
    }
    hex
}

/// The engine peer answers with a new offer for each exit, then with that same standing offer.
/// The test supplies its codec, so the real service translation can read the reply on the numbered ask.
/// Return the checked standing terminal at the base for the Smith world to render.
pub fn deliveries(seed: u64, exits: [&str; 2], changed: bool, encode: Encode, decode: Decode) -> agent::Delivery {
    let mut world = start(seed, decode);
    let path = [translate::dir(world.workspace.expect("prepared copy")).as_slice(), b"/app/code"].concat();
    let mut at_base = None;
    for (index, way) in (1..=2).zip(exits) {
        let change_tree = index == 2 && changed;
        if change_tree {
            world.disk.write(&path, b"edited\n");
        }
        for standing in [false, true] {
            let old = world.forge.branch(REMOTE, OFFER).expect("before the offer");
            let copy = world.copy_offers.as_mut().expect("scripted copy");
            copy.reply = encode(index, way.as_bytes(), standing);
            let pushes = world.pushes;
            let answer = deliver(&mut world, way.as_bytes(), None, index * 2 - u32::from(!standing));
            let head = world.forge.branch(REMOTE, COPY).expect("copy branch");
            let raw = translate::commit(head).raw();
            let hex = head_text(&raw);
            let moved = change_tree && !standing;
            assert_eq!(head != old, moved, "only the changed copy leaves the previous commit");
            assert_eq!(world.forge.branch(REMOTE, OFFER), Some(head), "the offer is pinned at the copy");
            let Asked { lease, commit, way: requested, wake } =
                world.copy_offers.as_mut().expect("copy").asked.take().expect("offer admission");
            assert_eq!(
                (lease, commit, requested.as_ref(), wake),
                (Some(translate::commit(old).raw()), raw, way.as_bytes(), false)
            );
            assert_eq!(
                world.pushes - pushes,
                u32::from(!standing) + u32::from(moved),
                "only admitted writes reach git"
            );
            if standing {
                let agent::Delivery::Nothing(Some(why)) = &answer else {
                    panic!("standing offer should answer nothing: {answer:?}")
                };
                assert_eq!(why.explanation(), format!("offer {index}, way `{way}`, already stands at {hex} with these documents: nothing new was offered").as_bytes());
                if index == 1 {
                    at_base = Some(answer);
                }
            } else {
                let agent::Delivery::Delivered(delivered) = answer else {
                    panic!("new offer should deliver: {answer:?}")
                };
                let [receipt] = delivered.receipts() else { panic!("one copy receipt") };
                let expected = if moved {
                    format!("pushed {hex} to branch topic; offer {index}, way `{way}`{DETACHED}")
                } else {
                    format!("offer {index}, way `{way}`, at {hex}{DETACHED}")
                };
                assert_eq!((receipt.directory(), receipt.text()), (0, expected.as_bytes()));
            }
        }
    }
    world.park().expect("the conversation parks with no new edits");
    at_base.expect("the first standing offer has a Smith answer")
}

/// The same chat asks to wake for one offer and not for the next.
pub fn wake_requests(seed: u64, encode: Encode, decode: Decode) {
    const WAY: &[u8] = b"land";
    let mut world = start(seed, decode);
    for (number, (value, wake)) in (1..).zip([(b"yes".as_slice(), true), (b"no".as_slice(), false)]) {
        world.copy_offers.as_mut().expect("copy").reply = encode(number, WAY, false);
        let answer = deliver(&mut world, WAY, Some(value), number);
        let asked = world.copy_offers.as_mut().expect("copy").asked.take().expect("offer admission");
        assert_eq!(asked.wake, wake, "offer {number} carries its delivery's wake choice");
        assert!(matches!(answer, agent::Delivery::Delivered(_)), "new offer: {answer:?}");
    }
    world.park().expect("the conversation parks with no new edits");
}
