//! A chat's offers: its run delivers its copy by an exit, and its person accepts the offer as the chat's page
//! shows it, which starts the work.
use crate::palette::{HOME, OWNER};
use crate::steering::Started;
use crate::{CHANNEL, D};
use jig_domain_contract::ops::Op;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, List, Token};
use temper_engine_domain as engine;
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

/// A chat's page, as it shows what the chat made.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ChatPage {
    /// The offers the chat made, in the order they were made.
    pub offers: Vec<Offer>,
    /// The work the chat started, as the page lists it.
    pub started: Vec<Started>,
}

impl D {
    /// The chat's page: its offers and the work they started. Empty where the chat has no page.
    pub fn chat_page(&mut self, chat: u64) -> ChatPage {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return ChatPage::default() };
        // The page keeps the newest landing offer in `offer`, apart from `offers`: the two never hold one number.
        let mut shown: Vec<_> = view.offer.iter().chain(view.offers.iter()).collect();
        shown.sort_by_key(|offer| offer.number);
        let offers = shown
            .into_iter()
            .map(|offer| Offer {
                number: offer.number,
                way: offer.way.clone().unwrap_or_default(),
                title: offer.title.clone(),
            })
            .collect();
        let started = view
            .started
            .iter()
            .map(|work| Started {
                task: work.task,
                title: work.title.clone(),
                goals: work.milestone.map(|milestone| (milestone.goals, milestone.landed)),
                state: work.state.clone(),
                answered: work.answered,
                waiting: work.questions.iter().map(|question| (question.number, question.card)).collect(),
                reds: work.reds.iter().map(|red| String::from_utf8_lossy(&red.key).into_owned()).collect(),
            })
            .collect();
        ChatPage { offers, started }
    }

    /// The exits the chat's page lists for its chat to deliver by, in the order the project offers them.
    pub fn exits(&mut self, chat: u64) -> Vec<Box<[u8]>> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let Some(view) = self.world.party_copy(project, chat) else { return Vec::new() };
        view.exits.iter().map(|exit| exit.name.clone()).collect()
    }

    /// What the chat's page says offer `number` does when accepted: its prompt, as the person reads it.
    pub fn offer_prompt(&mut self, chat: u64, number: u32) -> Option<String> {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let view = self.world.party_copy(project, chat)?;
        let shown = view.offer.iter().chain(view.offers.iter()).find(|offer| offer.number == number)?;
        shown.prompt.as_ref().map(|prompt| String::from_utf8_lossy(prompt).into_owned())
    }

    /// The person accepts the chat's offer, as the page's Accept does, and the work starts. Returns the work's
    /// task: the change, goal or milestone made, or the landing of a `land` offer.
    pub fn accept_offer(&mut self, chat: u64, offer: u32) -> u64 {
        self.try_accept_offer(chat, offer)
            .unwrap_or_else(|why| panic!("the offer {offer} of chat {chat} did not start: {why}"))
    }

    /// The person closes the chat, as the page's Close does: the work it started that is still live is moved to
    /// them, and the chat is cancelled: its run, where one is going, is asked to finish and has `grace` to do so
    /// before the chat's work is stopped. The work it started goes on.
    pub fn close_chat(&mut self, chat: u64, grace: Duration) {
        let project = self.projects.get(&chat).copied().unwrap_or(HOME);
        let started = self.world.party_copy(project, chat).map(|view| view.started).unwrap_or_default();
        for work in &started {
            let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(work.task)));
            if !self.world.store.rows.contains_key(&key) {
                continue;
            }
            let reason = b"Take over before close".as_slice().into();
            self.act_on(work.task, Op::Move { task: work.task, reason });
        }
        let reason = b"End the chat".as_slice().into();
        self.act_on(chat, Op::Cancel { task: chat, reason, grace: Some(grace) });
    }

    /// The chat's run commits the files it was asked (or one of its own) onto its copy, delivers the copy by the
    /// exit `way` under `title`, and parks: the offer stands on the chat's page. `edited` says whether the run
    /// commits an edit of its own (else the offer stands at the copy's base); `wake` asks to be woken when the
    /// work ends.
    pub(crate) fn offer(&mut self, run: &engine::Assignment, way: &str, title: &str, edited: bool, wake: bool) {
        // The documents the chat was told to save go first, so the offer hands them on.
        self.write_plan(run);
        let files = self.files.get(&run.task).cloned().unwrap_or_default();
        let (files, goals) = Self::gathering(way, files);
        let files = if !edited {
            Vec::new()
        } else if files.is_empty() {
            vec![(WORK.0.into(), WORK.1.into())]
        } else {
            files
        };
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
        if world.fake.branch(&repository, &branch) != Some(head) {
            world.run_push(run, &branch, head, OWNER);
        }
        let copy_branch = item.copy.as_ref().expect("a copy checkout").offer.clone();
        let expected = world.fake.branch(&repository, &copy_branch).expect("the offer's ref");
        let facts = wire::OfferFacts {
            wake,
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

    /// What the runs of `task` commit from now on, as (path, bytes), in place of what they were asked (`Ask::file`):
    /// a chat's run with more edits to offer, or a goal's producers, a change for each, in place of none.
    pub fn commit_files(&mut self, task: u64, files: &[(&str, &str)]) {
        self.files.insert(
            task,
            files.iter().map(|(path, bytes)| (path.as_bytes().into(), bytes.as_bytes().into())).collect(),
        );
    }
}
