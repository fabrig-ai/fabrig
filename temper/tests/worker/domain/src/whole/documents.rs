//! Hosted documents, through the root's start, admission, delivery and save boundaries.
use super::{
    Duration, Env, Event, Queue, REMOTE, Time, Token, Wall, World, agent, assignment, host, protocol, translate, wire,
};
use smith_domain_tools as tools;
use std::fmt::Write as _;

#[derive(Clone, Copy)]
pub(super) enum Reply {
    Keep,
    LoseOnce,
    Unadmitted,
}

pub(super) const UNADMITTED: &[u8] = b"no documents push awaits its end";
const REF: &[u8] = b"refs/temper/temper/1/d2";
const INVALID: &[u8] =
    b"a work's documents hold regular Markdown files at their top level, within bounds: bad.txt: not Markdown";

fn start(writable: bool) -> World {
    let mut world = World::new(15);
    world.documents = Some(writable);
    world.env.limits.host.application_ask_bytes = 20_000;
    world.env.limits.host.application_answer_bytes = 1024;
    world.connect().expect("scenario fixture");
    let Event::Assign { mut assignment, items } =
        assignment(world.first, world.run, world.run.raw(), wire::Start::Branch { branch: b"topic".as_slice().into() })
    else {
        unreachable!("test assignment")
    };
    assignment.assignment.save = false; // The documents item alone asks for step 7.
    let mut items = items.expect("scenario fixture");
    items.documents = Some(wire::DocumentsItem {
        destination: None,
        tag: 22,
        name: b"documents".as_slice().into(),
        address: wire::CheckoutAddress::Resolved(wire::GitAddress { remote: REMOTE.into(), git: None }),
        identity: 0,
        account: None,
        reference: REF.into(),
        start: None,
        writable,
    });
    world.event(Event::Assign { assignment, items: Ok(items) }).expect("scenario fixture");
    world.say(agent::Up::Admitted).expect("scenario fixture");
    world
}

fn path(world: &World, name: &[u8]) -> Vec<u8> {
    [translate::dir(world.workspace.expect("workspace")).as_slice(), b"/documents/", name].concat()
}

fn deliver(world: &mut World) -> agent::Delivery {
    world.request_delivery(protocol::delivery(b"Delivery", b"Worker story")).expect("scenario fixture");
    world.delivery_reply.take().expect("delivery answer")
}

fn end(world: &mut World) -> Option<Box<wire::Landing>> {
    world.park().expect("scenario fixture");
    let (answer, work, _) = world.answer.take().expect("run answer");
    assert!(matches!(answer.ending, host::Ending::Parked { .. }));
    work.documents
}

pub fn delivered_without_repository_changes_and_then_nothing() {
    let mut world = start(true);
    assert_eq!(deliver(&mut world), agent::Delivery::Nothing(None));
    let note = path(&world, b"plan.md");
    world.disk.write(&note, b"a plan\n");
    let reply = deliver(&mut world);
    let agent::Delivery::Delivered(delivered) = reply else {
        panic!(
            "documents alone deliver: {reply:?}, tells {:?}, tries {:?}",
            world.document_settlements, world.documents_admits
        )
    };
    let [
        wire::Ask::Admit {
            tag,
            branch,
            expected,
            commit,
            offer,
            rewind,
            documents: Some(change),
            documents_parent: None,
            claims: None,
            merge_base: None,
            finish_hook: false,
        },
    ] = &world.documents_admits[..]
    else {
        panic!("the documents go through Admit: {:?}", world.documents_admits)
    };
    assert_eq!(*tag, 22);
    assert_eq!(&**branch, REF);
    assert!(expected.is_none() && offer.is_none() && !rewind);
    assert_eq!(
        change.files.as_ref(),
        [wire::EditedDocument { name: b"plan.md".as_slice().into(), edit: wire::DocumentEdit::Added }]
    );
    assert_eq!(&*change.patch, b"--- /dev/null\n+++ b/plan.md\n@@ -0,0 +1,1 @@\n+a plan\n");
    let [receipt] = delivered.receipts() else { panic!("one receipt for documents") };
    assert_eq!(receipt.directory(), 1);
    let text = String::from_utf8_lossy(receipt.text());
    let mut head = String::new();
    for byte in &commit[..6] {
        write!(&mut head, "{byte:02x}").expect("format commit prefix");
    }
    assert!(text.contains(head.as_str()));
    assert_eq!(deliver(&mut world), agent::Delivery::Nothing(None));
    assert_eq!(end(&mut world).as_deref(), Some(&wire::Landing::Unchanged));
    assert_eq!(world.pushes, 0);
}

pub fn refuses_bounds_and_reports_the_end_outcome() {
    let mut world = start(true);
    let bad = path(&world, b"bad.txt");
    world.disk.write(&bad, b"not a document");
    let agent::Delivery::Refused(refusal) = deliver(&mut world) else {
        panic!("invalid documents refuse the delivery")
    };
    assert_eq!(refusal.explanation(), INVALID);
    assert_eq!(refusal.marker().expect("named file").path(), b"bad.txt");
    let Some(saved) = end(&mut world) else { panic!("writable documents are saved at park") };
    let wire::Landing::Explained { failure } = saved.as_ref() else { panic!("save refusal: {saved:?}") };
    assert_eq!(failure.reason, wire::PushReason::Refused);
    assert_eq!(failure.diagnostic.output(), INVALID);
    assert_eq!(world.documents_admits.len(), 0);
    assert_eq!(world.documents_titles.len(), 0);
}

pub fn end_saves_even_without_repository_resume() {
    let mut world = start(true);
    let file = path(&world, b"note.md");
    world.disk.write(&file, b"keep this at park");
    let Some(saved) = end(&mut world) else { panic!("documents alone ask for save") };
    let wire::Landing::Landed { commit } = saved.as_ref() else { panic!("saved documents: {saved:?}") };
    assert_eq!(world.documents_titles.len(), 1);
    assert_eq!(
        world.documents_titles[0].as_ref(),
        format!("Documents of task {}, saved by run {} as it ended", world.run.raw(), world.attempt.raw()).as_bytes()
    );
    assert!(
        matches!(world.documents_admits.as_slice(), [wire::Ask::Admit { commit: admitted, documents: Some(_), .. }] if admitted == commit)
    );
    assert_eq!(world.pushes, 0);
}

pub fn read_only_mount_refuses_writes_in_smith_and_is_not_saved() {
    let mut world = start(false);
    let opening = world.opening.as_ref().expect("agent start");
    let mount_name = |dir: &agent::Directory| tools::Name::new(dir.name.clone()).expect("valid mount name");
    let authority = tools::Authority {
        cwd: Some(mount_name(&opening.directories[0])),
        repos: opening
            .directories
            .iter()
            .enumerate()
            .map(|(index, dir)| tools::Directory {
                host: Box::new([]),
                mount: mount_name(dir),
                root: Token::new(index as u64 + 1),
                writable: dir.writable,
            })
            .collect(),
        grants: tools::Grants { inspect: true, modify: true, shell: false },
    };
    let limits = smith_domain_tools_fixtures::SMALL;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut kit = tools::Domain::new(&limits);
    let out = &mut Queue::uncapped();
    tools::step(&mut kit, &env, tools::Event::Open { session: Token::new(10), jobs: 0, authority }, out);
    let Some(tools::Request::Opened { kit: handle, .. }) = out.pop() else { panic!("smith opens the workspace") };
    let path = tools::Path {
        absolute: true,
        parts: Box::new([
            tools::Part::Name { name: mount_name(&opening.directories[1]) },
            tools::Part::Name { name: tools::Name::new(b"note.md".as_slice().into()).expect("scenario fixture") },
        ]),
    };
    tools::step(
        &mut kit,
        &env,
        tools::Event::Call {
            kit: handle,
            observation: None,
            reply_to: skein_lib::ReplyTo::new(Token::new(12)),
            call: tools::Call::Write { path, content: b"not allowed".as_slice().into() },
            deadline: Time::ZERO.saturating_add(Duration::from_secs(1)),
        },
        out,
    );
    assert!(matches!(out.pop(), Some(tools::Request::Answer { outcome: tools::Outcome::ReadOnly { .. }, .. })));
    assert!(out.is_empty(), "read-only refuses before IO");
    assert!(end(&mut world).is_none());
    assert_eq!(world.documents_titles.len(), 0);
}

pub fn an_outside_ref_move_ends_a_delivery_stale() {
    let mut world = start(true);
    let doc = path(&world, b"note.md");
    world.disk.write(&doc, b"my edits\n");
    // The branch's root also makes a valid outside tip for this fixture:
    // the worker must not lease at it even if the commit is already in its store.
    assert_eq!(
        world.forge.move_documents(REMOTE, REF, world.first, None),
        Ok(temper_fake_checkout::git::Pushed::Pushed)
    );
    assert_eq!(deliver(&mut world), agent::Delivery::Stale);
    assert_eq!(world.pushes, 0);
}

pub fn a_lost_settlement_reply_retries_before_repositories_or_smith() {
    let mut world = start(true);
    world.document_reply = Reply::LoseOnce;
    let doc = path(&world, b"note.md");
    world.disk.write(&doc, b"landed documents");
    let workspace = translate::dir(world.workspace.expect("prepared workspace"));
    world.disk.write(&[workspace.as_slice(), b"/app/code"].concat(), b"push after the documents are kept");
    world.request_delivery(protocol::delivery(b"Delivery", b"Worker story")).expect("sent delivery");
    assert_eq!(world.document_tells.len(), 1);
    assert!(matches!(&world.document_settlements[..], [wire::Landing::Landed { .. }]));
    assert_eq!(world.pushes, 0);
    assert!(world.delivery_reply.is_none());
    world.env.now =
        world.env.now.saturating_add(Duration::from_millis(u64::from(world.env.limits.checkout.reds_read_ms)));
    temper_worker_domain::fire(&mut world.domain, &world.env, &mut world.out);
    world.settle().expect("the retry is kept");
    assert_eq!(world.document_tells, [world.document_tells[0]; 2], "the still-outstanding ask is retransmitted");
    assert_eq!(world.document_settlements.len(), 1, "resends the same encoded outcome");
    assert_eq!(world.pushes, 1);
    assert!(matches!(world.delivery_reply, Some(agent::Delivery::Delivered(_))));
}

pub fn an_unadmitted_settlement_cannot_report_a_delivery_or_an_end_save() {
    let mut delivery = start(true);
    delivery.document_reply = Reply::Unadmitted;
    let doc = path(&delivery, b"note.md");
    delivery.disk.write(&doc, b"pushed but not kept");
    let agent::Delivery::Failed(failure) = deliver(&mut delivery) else { panic!("unadmitted end fails the delivery") };
    assert_eq!(failure.diagnostic.output(), UNADMITTED);
    assert_eq!(delivery.pushes, 0);
    assert_eq!(delivery.document_tells.len(), 1);

    let mut ending = start(true);
    ending.document_reply = Reply::Unadmitted;
    let doc = path(&ending, b"note.md");
    ending.disk.write(&doc, b"pushed but not kept");
    assert_eq!(end(&mut ending).as_deref(), Some(&wire::Landing::Failed));
    assert_eq!(ending.document_tells.len(), 1);
}

pub fn save_settles_documents_before_refusing_the_expired_repository() {
    let mut world = start(true);
    world.disk.write(&path(&world, b"plan.md"), b"a plan\n");
    world.hold_for_deadline = Some(super::HeldStep::DocumentsPush);
    let deadline = world.env.now.saturating_add(Duration::from_secs(2));
    world
        .say(agent::Up::Call {
            call: super::CALL,
            name: agent::CallName { activation: world.attempt.raw(), completion: 1, position: 0 },
            deadline,
            ask: agent::Ask::Save,
        })
        .expect("save waits for the admitted documents write");
    assert!(world.held.is_some());
    assert_eq!(world.documents_admits.len(), 1);
    assert_eq!(world.document_tells, [] as [u64; 0]);
    assert!(world.delivery_reply.is_none());

    world.env.now = deadline;
    world.complete_held_io().expect("settle the write, then refuse the expired save");
    assert!(matches!(world.document_settlements.as_slice(), [wire::Landing::Landed { .. }]));
    assert_eq!(world.document_tells.len(), 1, "the admitted write was told to the engine");
    let Some(agent::Delivery::Failed(failure)) = world.delivery_reply.take() else {
        panic!("the save should refuse the next repository after settling the documents");
    };
    assert_eq!(failure.diagnostic.output(), b"the save ran past its deadline");
    assert_eq!(world.pushes, 0, "no repository push followed the settlement");
    assert_eq!(end(&mut world).as_deref(), Some(&wire::Landing::Unchanged));
}

pub fn a_failed_push_is_told_and_saved_with_its_reason() {
    let mut world = start(true);
    let doc = path(&world, b"note.md");
    world.disk.write(&doc, b"edits stay in this workspace");
    world.forge.set_refusing(REMOTE, true);
    let saved = end(&mut world).expect("save outcome for a writable item");
    assert_eq!(world.document_settlements, [saved.as_ref().clone()]);
    let wire::Landing::Explained { failure } = saved.as_ref() else { panic!("reported push failure: {saved:?}") };
    assert_eq!(failure.reason, wire::PushReason::Refused);
    assert_eq!(world.document_tells.len(), 1);
}
