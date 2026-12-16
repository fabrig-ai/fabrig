//! A real client keeps the fixture's LLM key before its task is admitted.
use crate::{processes::Proc, stories::Story};
use jig_client::{Asker, Key, accounts, contract as c};
use jig_client_protocol_kit::native::Received;
use skein_lib::Secret;

#[derive(Default)]
enum SourceKind {
    #[default]
    Key,
    Program,
    ProgramAndKey,
}
#[derive(Default)]
pub(crate) struct Setup {
    kind: SourceKind,
    phase: u32,
    answers: usize,
    source: Option<u32>,
    linked: bool,
    finished: bool,
    quiet: bool,
    work_answers: usize,
    work_to: Option<u64>,
    work_pending: Option<jig_fake_parties::Up>,
}
impl Setup {
    pub(crate) fn program() -> Self {
        Self { kind: SourceKind::Program, ..Self::default() }
    }

    pub(crate) fn program_and_key() -> Self {
        Self { kind: SourceKind::ProgramAndKey, ..Self::default() }
    }

    pub(crate) fn source(&self) -> Option<u32> {
        self.source
    }
    pub(crate) fn ready(&self) -> bool {
        self.phase == 3
    }
    #[expect(
        clippy::too_many_lines,
        reason = "one public client handshake serializes source setup before admitting the task"
    )]
    pub(crate) fn act(&mut self, procs: &mut [Proc], story: Story, done: bool) -> Result<(), String> {
        let link = if self.linked { None } else { ready_link(procs) };
        let Some(client) = procs.iter_mut().find_map(|p| if let Proc::Client(c) = p { Some(c) } else { None }) else {
            return Ok(());
        };
        if let Some(link) = link {
            client.sign_in(&link).map_err(|why| format!("printed fixture link: {why:?}"))?;
            self.linked = true;
        }
        if done && !self.finished {
            client.finish_account_sign_in();
            self.finished = true;
            return Ok(());
        }
        if self.phase == 0 && client.account_sign_in_ready() {
            let value = if matches!(story, Story::Key { .. }) { crate::fixtures::KEY } else { crate::fixtures::TOKEN };
            if matches!(self.kind, SourceKind::Program | SourceKind::ProgramAndKey) {
                client.account_request(accounts::declare_program(
                    key(1),
                    [71; 16],
                    c::AskAccountHolder::Own,
                    1,
                    None,
                    b"alice".as_slice().into(),
                ));
            } else {
                client.account_request(accounts::add_key(
                    key(1),
                    [71; 16],
                    c::AskAccountHolder::Deployment,
                    1,
                    None,
                    Secret::new(value.into()),
                ));
            }
            self.phase = 1;
        }
        let replies: Vec<_> = client
            .received
            .iter()
            .filter_map(|r| {
                if let Received::Answer {
                    answer:
                        answer @ c::Answer::Done(c::Outcome::Document(
                            c::DocumentOutcome::AccountKeyKept { .. }
                            | c::DocumentOutcome::AccountProgramDeclared { .. },
                        )),
                    ..
                } = r
                {
                    Some(answer.clone())
                } else {
                    None
                }
            })
            .collect();
        for answer in &replies[self.answers..] {
            let c::Answer::Done(c::Outcome::Document(
                c::DocumentOutcome::AccountKeyKept { source }
                | c::DocumentOutcome::AccountProgramDeclared { source, .. },
            )) = answer
            else {
                return Err(format!("fixture source admitted: {answer:?}"));
            };
            if !matches!(self.kind, SourceKind::ProgramAndKey) || self.source.is_none() {
                self.source = Some(*source);
            }
            if self.phase == 1 && matches!(self.kind, SourceKind::ProgramAndKey) {
                client.account_request(accounts::add_key(
                    key(2),
                    [72; 16],
                    c::AskAccountHolder::Own,
                    1,
                    // The fixture's first declared program made account 0.
                    Some(0),
                    Secret::new(crate::fixtures::KEY.into()),
                ));
                self.phase = 2;
            } else if self.phase == 1 && matches!(story, Story::Providers) {
                client.account_request(accounts::add_key(
                    key(2),
                    [72; 16],
                    c::AskAccountHolder::Deployment,
                    2,
                    None,
                    Secret::new(crate::fixtures::NEXT_KEY.into()),
                ));
                self.phase = 2;
            } else if self.phase == 1 && matches!(story, Story::Key { .. }) {
                client.account_request(accounts::replace_key(
                    key(2),
                    [72; 16],
                    c::AskAccountHolder::Deployment,
                    *source,
                    Secret::new(crate::fixtures::KEY.into()),
                ));
                self.phase = 2;
            } else {
                self.phase = 3;
            }
        }
        self.answers = replies.len();
        if self.ready() && !self.quiet {
            client.idle_fixture_view();
            self.quiet = true;
        }
        Ok(())
    }
    pub(crate) fn party(
        &mut self,
        now: skein_lib::Time,
        procs: &mut [Proc],
        party: &mut jig_fake_parties::Party,
        views: &mut crate::world::Views,
        story: Story,
    ) -> Result<(), String> {
        use jig_fake_parties::{Ask, Reply, Task, Up};
        if !self.ready() || matches!(story, Story::Cuts { .. }) {
            return Ok(());
        }
        let client = procs
            .iter_mut()
            .find_map(|p| if let Proc::Client(c) = p { Some(c) } else { None })
            .ok_or("native client")?;
        let answers: Vec<_> = client
            .received
            .iter()
            .filter_map(|r| match r {
                Received::Answer {
                    answer: c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Created { first, .. })),
                    ..
                } => Some(Reply::Started { task: *first }),
                Received::Answer {
                    answer: c::Answer::Done(c::Outcome::Document(c::DocumentOutcome::Said { task, message })),
                    ..
                } => Some(Reply::Said { task: *task, message: *message }),
                Received::SignedIn { .. }
                | Received::Sent { .. }
                | Received::Answer { .. }
                | Received::Delivery(_)
                | Received::Read(_) => None,
            })
            .collect();
        for reply in &answers[self.work_answers..] {
            party.reply(self.work_to.take().ok_or("one scripted request")?, reply.clone());
        }
        self.work_answers = answers.len();
        observe(client, views)?;
        let Some(up) = self.work_pending.take().or_else(|| party.tick(now)) else {
            return Ok(());
        };
        let (to, name, ask) = match &up {
            Up::SignIn { to, .. } => {
                let person = client
                    .received
                    .iter()
                    .find_map(|r| if let Received::SignedIn { person } = r { Some(*person) } else { None })
                    .ok_or("real native sign-in")?;
                // The script only needs an authenticated marker; the native client owns the credential.
                party.reply(*to, Reply::SignedIn { person, sign_in: 1 });
                return Ok(());
            }
            Up::Request { to, project, key, ask: Ask::Chat { words }, .. } => {
                let Some(me) = client
                    .received
                    .iter()
                    .rev()
                    .find_map(|r| if let Received::Delivery(c::Delivery::Me(me)) = r { Some(me) } else { None })
                else {
                    self.work_pending = Some(up);
                    return Ok(());
                };
                let Ok(mut ask) = jig_client::shapes::chat(me, *project, text(words)?) else {
                    self.work_pending = Some(up);
                    return Ok(());
                };
                if let c::Ask::Create { tasks, .. } = &mut ask {
                    prepare_chat(tasks.get_mut(0).ok_or("chat")?, story)?;
                }
                (*to, *key, ask)
            }
            Up::Request { to, project, key, ask: Ask::Say { task, words, release: None }, .. } => {
                let task = match task {
                    Task::Number(number) => *number,
                    Task::Last => party.last_task.ok_or("created chat")?,
                    Task::Waiting => return Err(String::from("channel has no person tasks")),
                };
                (*to, *key, c::Ask::Message { project: *project, task, words: text(words)? })
            }
            Up::Request { .. } => return Err(format!("channel public request {up:?}")),
        };
        client.account_request(jig_client::Event::Send {
            key: Key { asker: Asker(78), number: to },
            name: Some(name),
            request: jig_client::Ask::Jig(Box::new(ask)),
        });
        self.work_to = Some(to);
        Ok(())
    }
    pub(crate) fn replace(&self, procs: &mut [Proc]) -> Result<(), String> {
        let Some(client) = procs.iter_mut().find_map(|p| if let Proc::Client(c) = p { Some(c) } else { None }) else {
            return Err(String::from("fixture client"));
        };
        client.account_request(accounts::replace_key(
            key(3),
            [73; 16],
            c::AskAccountHolder::Deployment,
            self.source.ok_or("kept key")?,
            Secret::new(crate::fixtures::NEXT_KEY.into()),
        ));
        Ok(())
    }
}
fn ready_link(procs: &mut [Proc]) -> Option<Box<[u8]>> {
    procs.iter_mut().find_map(|p| {
        if let Proc::Engine(e) = p
            // A printed link may precede the mark; this fixture signs in once.
            && e.service.account_startup(0, 1, skein_lib::Time::ZERO).is_some_and(|state| state.durable)
        {
            e.service.links().pop()
        } else {
            None
        }
    })
}

fn key(number: u64) -> Key {
    Key { asker: Asker(77), number }
}

fn text(value: &[u8]) -> Result<c::Text, String> {
    c::Text::new(value.into(), 512).map_err(|why| format!("bounded fixture value: {why:?}"))
}

fn prepare_chat(task: &mut c::NewTask, story: Story) -> Result<(), String> {
    // Only the live conversation views need the conversation flag. The other
    // result-ended scripts drive ordinary Finite runs through to finish.
    if task.flags.ended_by == c::EndedBy::Result && !matches!(story, Story::Facts | Story::Input) {
        task.flags.conversation = false;
    }
    if matches!(story, Story::ApplicationGeneration) {
        task.spec.parameters = skein_lib::List::with_capacity(1);
        task.spec
            .parameters
            .push(c::Parameter::Resource { name: 1, connector: 1, resource: 1 })
            .map_err(|why| format!("bounded fixture value: {why:?}"))?;
    }
    if matches!(story, Story::Providers) {
        let mut subagents = skein_lib::List::with_capacity(1);
        subagents
            .push(c::ModelEffort { model: text(b"other")?, effort: None, speed: None })
            .map_err(|why| format!("bounded fixture value: {why:?}"))?;
        task.llm = Some(c::LlmChoice {
            later: None,
            account: None,
            main: Some(c::ModelEffort { model: text(b"fake")?, effort: None, speed: None }),
            subagents: Some(subagents),
        });
    }
    Ok(())
}

fn observe(
    client: &jig_client_protocol_kit::native::NativeClient,
    views: &mut crate::world::Views,
) -> Result<(), String> {
    if let Some(text) = client.text(crate::live_text::RUN) {
        views.text_bytes = views.text_bytes.max(text.text.bytes().len());
    }
    for received in &client.received {
        match received {
            Received::Delivery(c::Delivery::Task(task)) => {
                views.activity_seen |= task.chip.details.details.observation.is_some();
            }
            Received::Delivery(c::Delivery::Run(text)) => {
                views.text_bytes = views.text_bytes.max(text.text.bytes().len());
            }
            Received::Delivery(c::Delivery::RunState(state)) => {
                if let Some(writing) = &state.writing
                    && (writing.turn.number <= state.committed_turn)
                {
                    return Err(String::from("committed turns have no writing"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}
