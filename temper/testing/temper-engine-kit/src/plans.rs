//! A goal's plan: the document its designer saves beside its code, and the read of it a person makes. A chat saves
//! its documents the same way, and an offer of the chat hands them on to the work it starts.
//!
//! A goal's plan is its documents, Markdown files saved on a ref of their own, so they never land with its
//! code and stay on its record once it ends. The world plays the goal's designer saving one before it starts
//! its changes, and the person reading it as `temper ctl documents show` does.
use crate::{CHANNEL, D, TICKS};
use jig_domain_people as people;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_forge_world::translate;
use temper_protocol_worker_wire::v1 as wire;

const REPLY: ReplyTo = ReplyTo::new(Token::new(0x504c));
const HOME: &[u8] = b"org/repo";

impl D {
    /// The next run of the goal or chat saves this document, as its designer does, before it starts any change
    /// or makes any offer: a goal keeps it as its plan, and the offers of a chat hand it on to the work they start.
    /// A document a goal saved before is corrected to this text, of one line, which the goal's changes hear.
    pub fn save_document(&mut self, task: u64, name: &str, text: &str) {
        self.plans.insert(task, (name.to_owned(), text.to_owned()));
    }

    /// The files of the goal's plan, as (name, text) in name order, as `temper ctl documents show` reads them:
    /// the plan's head while the goal works, the version kept on its record once it ends. Empty where the goal
    /// has no plan.
    pub fn plan(&mut self, goal: u64) -> Vec<(String, String)> {
        let world = &mut self.world;
        world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
            reply: REPLY,
            sign_in: world.signed_in.expect("the owner is signed in"),
            scope: people::ApplicationScope::Deployment,
            query: engine::ForgeRead::Documents { task: goal, query: engine::DocumentsRead::Show { at: None } },
        }));
        for _ in 0..TICKS {
            if let Some(at) = world.documents_reads.iter().position(|(reply, _)| *reply == REPLY) {
                return match world.documents_reads.remove(at).1 {
                    engine::ForgeReadAnswer::DocumentsShow(Ok(version)) => version
                        .files
                        .iter()
                        .map(|file| {
                            (
                                String::from_utf8_lossy(&file.name).into_owned(),
                                String::from_utf8_lossy(&file.bytes).into_owned(),
                            )
                        })
                        .collect(),
                    engine::ForgeReadAnswer::DocumentsShow(Err(_)) => Vec::new(),
                    other => panic!("not a documents version: {other:?}"),
                };
            }
            world.tick();
        }
        panic!("the plan of goal {goal} was not read");
    }

    /// Save the plan the test gave the goal, once, as its designer does: admit the documents' commit, push it to
    /// the documents' ref, and tell the worker it landed. A plan the goal saved before is corrected: the commit
    /// follows the saved one, and the correction's change is its one line replaced.
    pub(crate) fn write_plan(&mut self, run: &engine::Assignment) {
        let Some((name, text)) = self.plans.remove(&run.task) else { return };
        let prior = self.saved_plans.get(&run.task).cloned();
        let world = &mut self.world;
        world.fake_env.limits.limits.content_bytes =
            world.fake_env.limits.limits.content_bytes.max(u32::try_from(text.len()).expect("a bounded file"));
        let item = run.workspace.documents.as_ref().expect("the goal's documents");
        let (version, change) = match &prior {
            None => {
                let version = fake::root_commit(
                    &mut world.fake,
                    &world.fake_env.limits,
                    Box::new([raw::File { path: name.as_bytes().into(), content: text.as_bytes().into() }]),
                )
                .expect("the plan's root commit");
                let edit = wire::EditedDocument { name: name.as_bytes().into(), edit: wire::DocumentEdit::Added };
                let files = skein_lib::List::from_boxed(Box::new([edit]));
                (version, wire::DocumentsChange { files, patch: Box::new([]), cut: 0 })
            }
            Some((parent, before)) => {
                let version = world.worker_commit(*parent, name.as_bytes(), text.as_bytes());
                let edit = wire::EditedDocument { name: name.as_bytes().into(), edit: wire::DocumentEdit::Changed };
                let patch = format!("--- a/{name}\n+++ b/{name}\n@@ -1 +1 @@\n-{before}+{text}");
                let files = skein_lib::List::from_boxed(Box::new([edit]));
                (version, wire::DocumentsChange { files, patch: patch.into_bytes().into(), cut: 0 })
            }
        };
        let commit = translate::commit(version);
        let expected = prior.as_ref().map(|(parent, _)| *parent);
        let admit = wire::Admit {
            merge_base: None,
            finish_hook: false,
            documents_parent: None,
            claims: None,
            tag: item.tag,
            branch: item.reference.clone(),
            expected: expected.map(translate::commit),
            commit,
            offer: None,
            rewind: false,
            documents: Some(change),
        };
        let attempt = (CHANNEL, run.task, run.attempt);
        assert_eq!(world.ask_admission(attempt, admit), Some(wire::Answer::Admitted), "the plan is admitted");
        let push = raw::Git::PushRef { reference: item.reference.clone(), commit: version, expected };
        assert_eq!(
            world.external_at(HOME, 1, raw::Op::Git(push)),
            raw::Answer::Pushed(raw::Pushed::Pushed),
            "the plan reaches its ref"
        );
        let landed = wire::Ask::Documents(wire::DocumentsEnd {
            landing: wire::DocumentsLanding::Landed(wire::Commit { commit }),
            phase: None,
        });
        assert_eq!(world.ask_worker(attempt, &landed), Some(wire::Answer::Kept), "the plan is kept");
        self.saved_plans.insert(run.task, (version, text));
    }
}
