//! A written change: the home's ways written by a job. The deployment whose worker takes the write job, the word
//! that asks for the write, and the job that commits the files.
use crate::palette::HOME;
use crate::script::{Act, Who};
use crate::{CHANNEL, D, Duration, Person, deploy_with};
use jig_domain_host as host;
use jig_domain_people as people;
use skein_fake_forge_domain::{self as fake, api as raw};
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_boundary::WaysBatchRead;
use temper_engine_domain_forge::{self as forge_top, WRITE_KIND};
use temper_engine_domain_world::forge_routes::StoryLimits;
use temper_engine_domain_world::protocol;
use temper_engine_service_vocabulary::limits::write_bound;
use temper_protocol_worker_wire::v1::{self, Record as _};

/// The forge user who owns the home repository, as the written change names the sign-off's person.
const FORGE_OWNER: u64 = 7;

/// A deployment of its own whose worker takes the write job, and whose project's ways are written by it.
#[must_use]
pub fn deploy_writing() -> D {
    deploy_writing_with(|_| ())
}

/// The same, with the limits `limits` changes as well: a project that keeps its people's roles, for one.
#[must_use]
pub fn deploy_writing_with(limits: impl FnOnce(&mut StoryLimits)) -> D {
    let mut d = deploy_with(|story| {
        // The world configures its jobs in the order it lists them: the write job's kind goes before the land job's.
        story.land_job = false;
        story.write_job = true;
        story.create_branches = true;
        story.settings_owner = Some(forge_top::user_key(1, FORGE_OWNER));
        limits(story);
    });
    // A first write installs the stock charter text in full.
    let limits = &mut d.world.fake_env.limits.limits;
    limits.files = limits.files.max(16);
    limits.content_bytes = limits.content_bytes.max(16_384);
    fake::grant(&mut d.world.fake, b"org/repo", FORGE_OWNER, raw::Permission::Write);
    d.write_worker();
    d.run_until_quiet();
    d
}

impl D {
    /// The worker connects again with room for the write job beside the jobs the stock sends it.
    fn write_worker(&mut self) {
        let spend = self.spend;
        let world = &mut self.world;
        world.send(protocol::lost(CHANNEL));
        let model = temper_engine_domain_world::stock::box_model();
        let mut event = protocol::hello_at(CHANNEL, 0, 8, Box::new([]));
        let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) =
            &mut event
        else {
            panic!("hello")
        };
        hello.bounds.turns = 800;
        hello.bounds.time = Duration::from_secs(28_800);
        hello.bounds.spend = spend;
        hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
        hello.bounds.inbox = world.env.limits.tasks.run_inbox;
        hello.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
            endpoint: model.endpoint,
            window: model.window,
            output: model.output,
        }]);
        let mut jobs = vec![protocol::prepare_bound(), protocol::merge_bound(), write_bound()];
        jobs.sort_by_key(|job| job.kind.0);
        hello.jobs = jobs.into_boxed_slice();
        world.send(event);
    }

    /// The owner asks to write the home's ways: the ways offered, the default among them and the files of
    /// `.temper/` they change (the rest the world composes from the stock). Returns the written change.
    pub fn write_ways(&mut self, offer: &[&str], default: Option<&str>, files: &[(&str, &str)]) -> u64 {
        match self.try_write_ways(offer, default, files) {
            Ok(task) => task,
            Err(why) => panic!("the write was not opened: {why:?}"),
        }
    }

    /// The owner asks to write the home's ways, as `write_ways` does: the change written, or the refusal in
    /// words, one for each fault of the batch, where the save opens nothing.
    pub fn try_write_ways(
        &mut self,
        offer: &[&str],
        default: Option<&str>,
        files: &[(&str, &str)],
    ) -> Result<u64, Vec<String>> {
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        self.save_ways(sign_in, offer, default, files)
    }

    /// The person asks to write the home's ways, as `try_write_ways` does for the owner.
    pub fn try_write_ways_as(
        &mut self,
        person: Person,
        offer: &[&str],
        default: Option<&str>,
        files: &[(&str, &str)],
    ) -> Result<u64, Vec<String>> {
        self.save_ways(person.sign_in, offer, default, files)
    }

    fn save_ways(
        &mut self,
        sign_in: u64,
        offer: &[&str],
        default: Option<&str>,
        files: &[(&str, &str)],
    ) -> Result<u64, Vec<String>> {
        let key = self.next_key();
        let batch = WaysBatchRead {
            project: HOME,
            offer: offer.iter().map(|name| Box::from(name.as_bytes())).collect(),
            default: default.map(|name| Box::from(name.as_bytes())),
            files: files
                .iter()
                .map(|(path, bytes)| forge_top::DotTemperFile {
                    path: path.as_bytes().into(),
                    bytes: bytes.as_bytes().into(),
                })
                .collect(),
        };
        let reply = Token::new(u64::from(key));
        let (answers, adopted) = (self.world.work_answers.as_ref().map_or(0, Vec::len), self.world.adopted.len());
        self.world.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Own,
            reply_to: ReplyTo::new(reply),
            sign_in,
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::WriteWays(Box::new(batch)),
        }));
        for _ in 0..crate::TICKS {
            let adopted = self.world.adopted.get(adopted);
            if let Some(forge_top::ApplicationOutcome::Opened { task }) = adopted {
                return Ok(*task);
            }
            let answered =
                self.world.work_answers.as_ref().and_then(|all| all[answers..].iter().find(|(to, _)| *to == reply));
            match (answered, adopted) {
                (Some((_, engine::ApplicationAnswer::WaysRefused { faults, .. })), _) => {
                    return Err(faults.iter().map(|fault| String::from_utf8_lossy(fault).into_owned()).collect());
                }
                (Some((_, other)), _) => return Err(vec![format!("{other:?}")]),
                (None, Some(other)) => return Err(vec![format!("{other:?}")]),
                (None, None) => self.world.tick(),
            }
        }
        panic!("the write got no answer");
    }

    /// The write job: it ends failed or with no change if the test told it so, else commits the files asked of it
    /// over the checkout and pushes them to the change's branch.
    pub(crate) fn write(&mut self, job: &host::JobAssignment) {
        debug_assert_eq!(job.kind.0, WRITE_KIND);
        let told = self.script.iter().position(|(who, act)| {
            matches!(act, Act::Fail(_) | Act::NoChange(_))
                && match who {
                    Who::Task(task) => self.within(job.run.raw(), *task),
                    Who::Charter(_) => false,
                }
        });
        let ending = match told.map(|at| self.script.remove(at).1) {
            Some(Act::Fail(reason)) => host::JobEnding::Failed {
                failure: host::JobFailure::Failed,
                detail: reason.as_bytes().into(),
                work: host::Work { left: None, saved: None },
            },
            Some(_) => finished(),
            None => {
                self.write_files(job);
                finished()
            }
        };
        let end = self.world.protocol.answer_job(CHANNEL, job.run.raw(), job.attempt.raw(), ending);
        self.world.send(end);
    }

    fn write_files(&mut self, job: &host::JobAssignment) {
        let item = self.world.job_workspaces[&job.run.raw()].repositories[0].clone();
        let engine::ForgeStart::Commit(start) = &item.start else {
            panic!("the write job's checkout does not start at a commit: {:?}", item.start)
        };
        let tip = fake::commit_count(start).expect("the checkout's tip is a fake commit");
        let mut reader = skein_lib::Reader::new(&job.spec);
        let spec = v1::JobSpec::decode(&v1::CEILINGS, &mut reader).expect("write job spec");
        let request = temper_protocol_worker_wire::decode_write_request(&spec.request).expect("write request");
        let mut tree: std::collections::BTreeMap<_, _> = self
            .world
            .fake
            .object(tip)
            .expect("checkout tree")
            .tree
            .iter()
            .map(|(path, text)| (path.clone(), text.clone()))
            .collect();
        for file in &request.files {
            tree.insert(file.path.clone(), file.text.clone());
        }
        let files = tree.into_iter().map(|(path, content)| raw::File { path, content }).collect();
        let world = &mut self.world;
        let head = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(tip), None, files, &request.message)
            .expect("a commit with just the requested files over the base");
        let own = item.push.clone().expect("the written change's branch");
        world.job_push(CHANNEL, job, &own, head, 1);
    }
}

fn finished() -> host::JobEnding {
    host::JobEnding::Finished { result: Box::new([]), work: host::Work { left: None, saved: None } }
}
