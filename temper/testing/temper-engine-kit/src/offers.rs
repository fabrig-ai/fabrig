//! A chat's offers: its run delivers its copy by an exit, and its person accepts the offer as the chat's page
//! shows it, which starts the work.
use crate::palette::{HOME, OWNER};
use crate::{CHANNEL, D};
use jig_domain_contract::ops::Op;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, List, Token};
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge_top;
use temper_engine_domain_world::protocol;
use temper_engine_forge_world::translate;
use temper_protocol_worker_wire::v1 as wire;

/// What a chat's run delivers when its test gives it no files.
const WORK: (&[u8], &[u8]) = (b"chat.txt", b"The requested work");

/// What the offer's words say beside its title.
const BODY: &[u8] = b"Checked changes";

/// An offer a chat made, as its page shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    pub number: u32,
    /// The exit it offers: `change`, `land`, `goal`.
    pub way: Box<[u8]>,
    pub title: Box<[u8]>,
}

impl D {
    /// The offers a chat made, as its page shows them, in the order they were made.
    pub fn offers(&mut self, chat: u64) -> Vec<Offer> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return Vec::new() };
        view.offers
            .iter()
            .map(|offer| Offer {
                number: offer.number,
                way: offer.way.clone().unwrap_or_default(),
                title: offer.title.clone(),
            })
            .collect()
    }

    /// The person accepts the chat's offer, as the page's Accept does, and the work starts. Returns the work's
    /// task: the change, goal or milestone made, or the landing of a `land` offer.
    pub fn accept_offer(&mut self, chat: u64, offer: u32) -> u64 {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let key = self.next_key();
        let call = forge_top::AcceptOffer { project, task: chat, offer, budget: forge_top::OpenBudget::AsAllowed };
        let answer = temper_engine_domain_world::starting::application(
            &mut self.world,
            key,
            u64::from(key),
            engine::Application::AcceptOffer(call),
        );
        match answer {
            engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferStarted { task, .. }) => {
                // The work's producers commit what the chat was asked, as a goal's or a change's do.
                if let Some(files) = self.files.get(&chat).cloned() {
                    self.files.insert(task, files);
                }
                self.projects.insert(task, project);
                task
            }
            engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferLanding { task }) => task,
            other => panic!("the offer {offer} of chat {chat} did not start: {other:?}"),
        }
    }

    /// The person closes the chat, as the page's Close does: the work it started is moved to them, and the chat
    /// is cancelled with no grace. The work goes on.
    pub fn close_chat(&mut self, chat: u64) {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let started = self.world.party_copy(project, chat).map(|view| view.started).unwrap_or_default();
        for work in &started {
            let reason = b"Take over before close".as_slice().into();
            self.act_on(work.task, Op::Move { task: work.task, reason });
        }
        let reason = b"End the chat".as_slice().into();
        self.act_on(chat, Op::Cancel { task: chat, reason, grace: Some(Duration::ZERO) });
    }

    /// The chat's run commits the files it was asked (or one of its own) onto its copy, delivers the copy by the
    /// exit `way` under `title`, and parks: the offer stands on the chat's page.
    pub(crate) fn offer(&mut self, run: &engine::Assignment, way: &str, title: &str) {
        // The documents the chat was told to save go first, so the offer hands them on.
        self.write_plan(run);
        let files = self.files.get(&run.task).cloned().unwrap_or_default();
        let (files, goals) = Self::gathering(way, files);
        let files = if files.is_empty() { vec![(WORK.0.into(), WORK.1.into())] } else { files };
        let world = &mut self.world;
        let item = &run.workspace.repositories[0];
        let branch = item.push.clone().expect("the chat's copy branch");
        let repository = skein_lib::bytes::concat(&[&item.owner, b"/", &item.name]);
        let mut head = world.fake.branch(&repository, &branch).expect("the copy's branch");
        for (path, bytes) in &files {
            let limit = &mut world.fake_env.limits.limits.content_bytes;
            *limit = (*limit).max(u32::try_from(bytes.len()).expect("a bounded file"));
            head = world.worker_commit(head, path, bytes);
        }
        world.run_push(run, &branch, head, OWNER);
        let copy_branch = item.copy.as_ref().expect("a copy checkout").offer.clone();
        let expected = world.fake.branch(&repository, &copy_branch).expect("the offer's ref");
        let facts = wire::OfferFacts {
            wake: way != "milestone",
            goals,
            way: Some(way.as_bytes().into()),
            hook: None,
            title: title.as_bytes().into(),
            body: BODY.into(),
            finish: wire::FinishHook::Same,
        };
        let admit = wire::Admit {
            merge_base: None,
            finish_hook: false,
            documents_parent: None,
            claims: None,
            documents: None,
            tag: item.tag,
            branch: copy_branch.clone(),
            expected: Some(translate::commit(expected)),
            commit: translate::commit(head),
            offer: Some(facts),
            rewind: false,
        };
        let answer = world.ask_admission((CHANNEL, run.task, run.attempt), admit);
        let Some(wire::Answer::Offered(offered)) = answer else {
            panic!("the chat's delivery by {way} names no offer: {answer:?}")
        };
        let parts = if offered.standing {
            engine::Parts::none()
        } else {
            let pushed = world.external_at(
                &repository,
                OWNER,
                skein_fake_forge_domain::api::Op::Git(skein_fake_forge_domain::api::Git::PushWithLease {
                    branch: copy_branch,
                    commit: head,
                    expected,
                }),
            );
            assert_eq!(
                pushed,
                skein_fake_forge_domain::api::Answer::Pushed(skein_fake_forge_domain::api::Pushed::Pushed)
            );
            let left = wire::Left {
                landed: List::from_boxed(Box::new([wire::Landed {
                    tag: item.tag,
                    commit: translate::commit(head),
                    checked: true,
                }])),
                replayed: List::uncapped(),
            };
            temper_engine_service_vocabulary::translate::parts(Some(left), None, None)
        };
        let read = run.messages.last().map(|word| word.number);
        world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 0, read, b"Here is the work"));
        let mut event = world.protocol.answer(CHANNEL, run.task, run.attempt, 0, tasks::End::Parked, parts);
        let engine::Event::Worker(engine::WorkerInput::Link {
            link: engine::Link::Up { up: jig_domain_host::LinkUp::Answer { answer, .. }, .. },
            ..
        }) = &mut event
        else {
            panic!("worker answer")
        };
        answer.turns = 1;
        answer.read = read.map(Token::new);
        world.send(event);
    }

    /// The files a chat's run is to deliver: what `Act::Deliver` gave it, in place of what it was asked.
    pub(crate) fn chat_files(&mut self, chat: u64, files: Vec<(&'static str, &'static str)>) {
        self.files.insert(
            chat,
            files.into_iter().map(|(path, bytes)| (path.as_bytes().into(), bytes.as_bytes().into())).collect(),
        );
    }
}
