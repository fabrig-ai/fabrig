//! The hosted boundary waits for the file exchange before starting or answering.
use super::{Duration, Event, REMOTE, Token, World, agent, assignment, host, protocol, translate, wire};
use temper_worker_checkout_world::forge::chat::Engine;
use temper_worker_domain::checkout::files::{Answer, Ask};

#[derive(Default)]
pub(super) struct Files {
    pub enabled: bool,
    pub engine: Engine,
    question: Option<Ask>,
    pub reply: Option<wire::Answer>,
    held_tell: Option<Event>,
    pause_tell: bool,
    lose_hand: bool,
    at_hand: Option<(u32, usize)>,
}

impl Files {
    pub fn encode(&mut self, question: Ask) -> Box<[u8]> {
        assert!(self.question.replace(question).is_none());
        b"chat files".as_slice().into()
    }

    pub fn ask(&mut self, run: Token, attempt: Token, number: u64, saves: (u32, usize)) -> Option<Event> {
        let question = self.question.take().expect("file question sent on the link");
        let tell = matches!(question, Ask::Received { .. });
        if matches!(question, Ask::Hand { .. }) {
            self.at_hand.get_or_insert(saves);
            if self.lose_hand {
                self.engine.answer(question, Some(Answer::Unanswered));
                return None;
            }
        }
        assert!(self.reply.is_none());
        self.reply = Some(match self.engine.answer(question, None) {
            Answer::Kept => wire::Answer::Kept,
            Answer::Piece { bytes } => wire::Answer::Piece { bytes },
            Answer::NotWaiting => wire::Answer::NotWaiting,
            Answer::Handed => wire::Answer::Handed { number },
            Answer::Unadmitted { words } => wire::Answer::Unadmitted { words },
            Answer::Unanswered => unreachable!("handled above"),
        });
        let answer = host::AskAnswer::Bytes(b"chat files".as_slice().into());
        let event = Event::Link(host::LinkDown::Asked { run, attempt, number, answer });
        if tell && self.pause_tell {
            assert!(self.held_tell.replace(event).is_none());
            None
        } else {
            Some(event)
        }
    }
}

fn item(received: &[u8], hand: &[u8]) -> wire::FilesItem {
    wire::FilesItem {
        received: received.into(),
        to_hand: hand.into(),
        waiting: Box::new([]),
        hand: wire::HandBounds { file_bytes: 4096, files: 2, bytes: 4096 },
    }
}

fn start(world: &mut World, files: Option<wire::FilesItem>) {
    world.documents = Some(true);
    world.env.limits.host.application_ask_bytes = 70_000;
    world.env.limits.host.application_answer_bytes = 70_000;
    world.connect().expect("scenario fixture");
    let Event::Assign { assignment, items } =
        assignment(world.first, world.run, world.run.raw(), wire::Start::Branch { branch: b"topic".as_slice().into() })
    else {
        unreachable!("assignment fixture")
    };
    let mut items = items.expect("scenario fixture");
    world.files.enabled = files.is_some();
    items.files = files;
    items.documents = Some(wire::DocumentsItem {
        destination: None,
        tag: 22,
        name: b"documents".as_slice().into(),
        address: wire::CheckoutAddress::Resolved(wire::GitAddress { remote: REMOTE.into(), git: None }),
        identity: 0,
        account: None,
        reference: b"refs/temper/temper/1/d2".as_slice().into(),
        start: None,
        writable: true,
    });
    world.event(Event::Assign { assignment, items: Ok(items) }).expect("scenario fixture");
}

fn path(world: &World, name: &[u8]) -> Vec<u8> {
    [translate::dir(world.workspace.expect("workspace")).as_slice(), b"/", name].concat()
}

pub fn starts_after_the_tell_and_hands_after_both_saves() {
    let mut world = World::new(23);
    let mut files = item(b"received", b"to-hand");
    let data = b"person's file";
    files.waiting = Box::new([wire::WaitingFile {
        number: 7,
        name: b"words".as_slice().into(),
        size: 13,
        sha256: skein_lib::sha256::digest(data),
    }]);
    world.files.engine.waiting.insert(7, data.to_vec());
    world.files.pause_tell = true;
    start(&mut world, Some(files));
    assert!(world.process.is_none(), "smith must wait for the tell's answer");
    assert_eq!(world.files.engine.told, [vec![7]]);
    assert_eq!(world.disk.content(&path(&world, b"received/words")), Some(data.as_slice()));
    let answer = world.files.held_tell.take().expect("the tell's answer waits");
    world.event(answer).expect("tell acknowledged");
    let opening = world.opening.as_ref().expect("smith received the start");
    let dirs: Vec<_> = opening.directories.iter().map(|d| (d.name.as_ref(), d.writable, d.git)).collect();
    assert_eq!(
        dirs,
        [
            (b"app".as_slice(), true, true),
            (b"documents", true, false),
            (b"received", true, false),
            (b"to-hand", true, false)
        ]
    );
    world.say(agent::Up::Admitted).expect("agent admitted");
    for (name, data) in [
        (b"app/code".as_slice(), b"copy".as_slice()),
        (b"documents/plan.md", b"# plan\n"),
        (b"to-hand/file", b"to a person"),
        (b"to-hand/.left", b"not handed"),
    ] {
        let path = path(&world, name);
        world.disk.write(&path, data);
    }
    world.park().expect("run parks");
    let (_, work, _) = world.answer.take().expect("one ending answer");
    assert_eq!(world.files.at_hand, Some((1, 1)), "the copy save and documents' answered settlement precede the hand");
    assert_eq!(work.unhanded.len(), 1);
    assert_eq!(work.unhanded[0].name.as_ref(), b".left");
    assert_eq!(work.unhanded[0].why, wire::Unhand::Name);
    assert_eq!(world.files.engine.handed[b"file".as_slice()], b"to a person");
    let tree = world.forge.branch_tree(REMOTE, b"saved").expect("copy saved");
    assert_eq!(tree[b"code".as_slice()], b"copy");
    assert!(!tree.contains_key(b"received/words".as_slice()) && !tree.contains_key(b"to-hand/file".as_slice()));
    let Some(wire::Landing::Landed { commit }) = work.documents.as_deref() else { panic!("documents saved") };
    let tree = temper_fake_checkout::git::Remote::tree(
        &world.forge,
        translate::fake(temper_worker_domain::checkout::git::Commit::new(*commit)),
    );
    assert_eq!(tree, [(b"plan.md".to_vec(), b"# plan\n".to_vec())].into());
}

pub fn a_landed_delivery_still_hands_files_but_does_not_save_again() {
    let mut world = World::new(24);
    world.files.lose_hand = true;
    start(&mut world, Some(item(b"received", b"to-hand")));
    world.say(agent::Up::Admitted).expect("agent admitted");
    for (name, data) in [
        (b"app/code".as_slice(), b"delivered".as_slice()),
        (b"received/person", b"incoming"),
        (b"to-hand/a", b"first"),
        (b"to-hand/b", b"next"),
    ] {
        let path = path(&world, name);
        world.disk.write(&path, data);
    }
    world.request_delivery(protocol::delivery(b"Delivery", b"Worker story")).expect("deliver");
    assert!(matches!(world.delivery_reply.take(), Some(agent::Delivery::Delivered(_))));
    assert!(world.files.engine.sent.is_empty(), "no hand in delivery");
    let tree = world.forge.branch_tree(REMOTE, b"topic").expect("delivery landed");
    assert_eq!(tree[b"code".as_slice()], b"delivered");
    assert!(!tree.contains_key(b"received/person".as_slice()) && !tree.contains_key(b"to-hand/a".as_slice()));
    world.finish().expect("run ended");
    world.gone().expect("agent settled");
    assert!(world.answer.is_none(), "the ending answer waits for the hand deadline");
    world.env.now =
        world.env.now.saturating_add(Duration::from_millis(u64::from(world.env.limits.checkout.reds_read_ms)));
    world.settle().expect("hand timed out");
    let (answer, work, _) = world.answer.take().expect("ending answer");
    assert!(matches!(answer.ending, host::Ending::Ended { .. }));
    assert_eq!(world.files.at_hand, Some((0, 1)));
    assert!(work.saved.is_none() && work.documents.is_none());
    assert_eq!(world.files.engine.sent, [(b"a".to_vec(), 0)]);
    assert_eq!(work.unhanded.iter().map(|row| row.name.as_ref()).collect::<Vec<_>>(), [b"a", b"b"]);
    for entry in &work.unhanded {
        assert_eq!(entry.why, wire::Unhand::Unanswered);
        assert!(world.disk.exists(&path(&world, &[b"to-hand/", entry.name.as_ref()].concat())));
    }
}

pub fn invalid_file_directory_names_are_refused_and_absence_is_unchanged() {
    for (received, hand, why) in [
        (b"../received".as_slice(), b"hand".as_slice(), b"received directory name".as_slice()),
        (b"app", b"hand", b"received directory collides"),
        (b"received", b"documents", b"to-hand directory collides"),
        (b"received", b"received", b"received and to-hand collide"),
    ] {
        let mut world = World::new(25);
        start(&mut world, Some(item(received, hand)));
        let (answer, _, _) = world.answer.take().expect("the invalid assignment was answered");
        let host::Ending::Refused(host::Refusal::Invalid(host::Invalid::Start { why: words, .. })) = answer.ending
        else {
            panic!("invalid start: {:?}", answer.ending)
        };
        assert_eq!(&*words, why);
        assert!(world.process.is_none());
    }
    let mut world = World::new(26);
    start(&mut world, None);
    let opening = world.opening.as_ref().expect("agent started");
    assert_eq!(opening.directories.len(), 2);
    assert!(!world.disk.exists(&path(&world, b"received")) && !world.disk.exists(&path(&world, b"to-hand")));
    world.say(agent::Up::Admitted).expect("agent admitted");
    world.park().expect("run parks");
    assert_eq!(world.report.saves, 1);
    assert_eq!(world.files.at_hand, None);
    assert_eq!(world.files.engine.told, Vec::<Vec<u64>>::new());
}
