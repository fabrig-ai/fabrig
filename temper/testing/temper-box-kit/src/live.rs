//! A fresh `ChatGPT` sign-in and the native chat/change stories on real Responses.
use super::{
    Process, Seen,
    ctl::{Call, Calls, Step},
    forge_land::{offer, rung::created_chat},
    forgejo::Throwaway,
    person,
};
use jig_protocol_store::{codec, transcripts};
use serde_json::Value;
use skein_io::kernel::Signal;
use skein_lib::{Duration, Time};
use skein_shell::{Clock, Host};
use skein_world::{Referee, real};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};
use temper_box_shell::directories::jig_directories;

#[must_use]
pub fn configure(directory: &Path) -> String {
    let mut value = super::limit_settings::configuration(directory);
    let providers = temper_agent_fixtures::providers::input(&mut value);
    providers["providers"].as_array_mut().expect("providers").retain(|provider| provider["number"] == 1);
    providers["endpoints"].as_array_mut().expect("endpoints").retain(|endpoint| endpoint["provider"] == "openai");
    value.jig_over("documents.rows", 32);
    let owned: Value = serde_json::from_slice(super::owned::EXAMPLE).expect("owned example");
    let data = temper_agent_fixtures::data(directory);
    let programs =
        super::read_file(&directory.join(temper_config_shell::FILE), temper_config_shell::Shape::Standalone).programs;
    let mut agent = temper_agent_fixtures::with_figures_in(
        &owned,
        &temper_service::stock::agents(),
        &data,
        &temper_service::stock::providers(),
        &programs,
    );
    agent["profile"]["policy"]["max_turns"] = 16.into();
    let instructions = "For the initial greeting, reply with plain text exactly Process answer, with no tool. \
        For the request to change README.md, deliver it for the `change` way without editing the copy. \
        Give the offer a title and pass the person's whole implementation request in its body. \
        Reply after delivering, and report a change's landing only when you hear its result."
        .to_owned();
    super::configuration::use_derived(&mut value);
    super::limit_settings::remember(directory, &value);
    temper_agent_fixtures::install(directory, &agent);
    instructions
}

pub struct Pushed {
    pub seen: Seen,
    pub branch: Box<[u8]>,
    pub pushed: Box<[u8]>,
    pub wall_seconds: u64,
}
type Push = super::forgejo::BranchHead;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting,
    Signing,
    Running,
    Stopping,
    Settled,
}
enum Story {
    Adopting,
    GreetingStarted,
    GreetingReply,
    ChangeStarted,
    Offered,
    Accepted,
    Work(u64),
    Branch,
    Pushed,
}
struct Judge<'a> {
    directory: &'a Path,
    forge: &'a Throwaway,
    baseline: Box<[u8]>,
    branch: Option<Box<[u8]>>,
    adopted: u32,
    greeted: u32,
    story: Story,
    pushed: Rc<RefCell<Option<Push>>>,
    poll: Time,
    deadline: Time,
    phase: Phase,
    signing_until: Time,
    signing: Option<super::patience::Patience>,
    checked: usize,
    finding: Option<String>,
}
fn files(directory: &Path, output: &mut Vec<PathBuf>) -> Result<(), String> {
    if !directory.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(directory).map_err(|error| format!("proof directory: {error}"))? {
        let entry = entry.map_err(|error| format!("proof entry: {error}"))?;
        let path = entry.path();
        if entry.file_type().map_err(|error| format!("proof file type: {error}"))?.is_dir() {
            files(&path, output)?;
        } else {
            output.push(path);
        }
    }
    Ok(())
}
fn pushed(directory: &Path, forge: &Throwaway, branch: &[u8], baseline: &[u8]) -> Result<Option<Push>, String> {
    let Some(head) = forge.branch_head(branch).filter(|head| head.as_ref() != baseline) else {
        return Ok(None);
    };
    let mut paths = Vec::new();
    files(&directory.join("workspaces"), &mut paths)?;
    for path in paths {
        if path.file_name().is_none_or(|name| name != "HEAD") {
            continue;
        }
        let git = path.parent().ok_or("HEAD parent")?;
        if git.file_name().is_none_or(|name| name != ".git") {
            continue;
        }
        let output = std::process::Command::new("/usr/bin/git")
            .env_clear()
            .arg("--git-dir")
            .arg(git)
            .args(["cat-file", "--batch-all-objects", "--batch-check=%(objectname) %(objecttype)"])
            .output()
            .map_err(|error| format!("git's object database: {error}"))?;
        if !output.status.success() {
            return Err("the run's git objects can be read".into());
        }
        for line in output.stdout.split(|byte| *byte == b'\n') {
            let Some(commit) = line.strip_suffix(b" commit") else { continue };
            if head.as_ref() == commit {
                return Ok(Some((branch.into(), head)));
            }
        }
    }
    Ok(None)
}
pub fn account_ready(value: &Value) {
    ready_account(value).unwrap_or_else(|message| panic!("{message}"));
}
pub fn ready_account(value: &Value) -> Result<(), String> {
    let account = value["accounts"]["party"]
        .as_array()
        .ok_or("person's accounts missing")?
        .iter()
        .find(|account| account["provider"] == 1)
        .ok_or("ChatGPT account missing")?;
    if account["plan"] != true {
        return Err("ChatGPT is not a plan".into());
    }
    let sources = account["sources"].as_array().ok_or("account sources missing")?;
    if !sources
        .iter()
        .any(|source| source["kind"] == "sign_in" && source["usable"] == true && source["state"]["kind"] == "granted")
    {
        return Err(format!("live account {} has no usable granted sign-in", account["number"]));
    }
    Ok(())
}
fn tasks_ready(value: &Value) -> Result<(), String> {
    match value {
        Value::Object(fields) => {
            if fields.get("phase").and_then(Value::as_str).is_some_and(|phase| matches!(phase, "failed" | "cancelled"))
            {
                return Err(format!("live task cannot answer: {value}"));
            }
            for child in fields.values() {
                tasks_ready(child)?;
            }
        }
        Value::Array(items) => {
            for child in items {
                tasks_ready(child)?;
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
    Ok(())
}
impl Judge<'_> {
    fn running(&self) -> bool {
        matches!(self.phase, Phase::Running | Phase::Stopping | Phase::Settled)
    }
    fn stopping(&self) -> bool {
        matches!(self.phase, Phase::Stopping | Phase::Settled)
    }
    fn account(&mut self, now: Time, procs: &mut [Process]) -> Result<(), String> {
        let Process::Calls(calls) = &mut procs[2] else { return Err("live ctl".into()) };
        if self.phase == Phase::Starting
            && let [_, connected, ..] = calls.ends()
        {
            if connected.exit != Some(skein_io::kernel::Exit::Code(0)) {
                return Err(format!("connect: {}", String::from_utf8_lossy(&connected.stderr)));
            }
            // This is the authorization address, never the browser's final callback or a token.
            notice(&String::from_utf8_lossy(&connected.stdout));
            client_notice(&String::from_utf8_lossy(calls.link()));
            self.phase = Phase::Signing;
        }
        if !self.running() && calls.ends().len() >= SETUP_CALLS {
            for ended in calls.ends() {
                if ended.exit != Some(skein_io::kernel::Exit::Code(0)) {
                    return Err(format!("live sign-in: {}", String::from_utf8_lossy(&ended.stderr)));
                }
            }
            let [_, _, _, account, ..] = calls.ends() else { return Err("live setup calls".into()) };
            ready_account(&super::ctl::try_json(account)?)?;
            let link = calls.link().to_vec();
            self.checked = SETUP_CALLS;
            self.phase = Phase::Running;
            let Process::Person(person) = &mut procs[1] else { return Err("native person".into()) };
            person.ctl_ready(&link);
        }
        if !self.running() {
            return Ok(());
        }
        let [_, Process::Person(person), Process::Calls(calls)] = procs else { return Err("live drivers".into()) };
        for ended in &calls.ends()[self.checked..] {
            if ended.exit != Some(skein_io::kernel::Exit::Code(0))
                && !(matches!(self.story, Story::Offered) && ended.exit == Some(skein_io::kernel::Exit::Code(3)))
            {
                return Err(format!("live ctl: {}", String::from_utf8_lossy(&ended.stderr)));
            }
            let value = super::ctl::try_json(ended)?;
            if value.get("accounts").is_some() {
                ready_account(&value)?;
            } else if let Err(why) = tasks_ready(&value) {
                return Err(if matches!(self.story, Story::Offered) { self.no_offer(&why) } else { why });
            }
        }
        self.checked = calls.ends().len();
        if self.phase == Phase::Running && calls.idle() && !self.chat_steps(person, calls)? && now >= self.poll {
            for arguments in [
                &["account", "list", "--json"][..],
                &["task", "list", "--project", "1", "--json"],
                &["task", "list", "--project", "1", "--ended", "--json"],
            ] {
                calls.push(Step::Run(Call::new(arguments)));
            }
        }
        Ok(())
    }
}
impl Judge<'_> {
    fn chat_steps(&mut self, person: &person::Person, calls: &mut Calls) -> Result<bool, String> {
        let last = || super::ctl::try_json(calls.ends().last().ok_or("live chat read")?);
        let start = |words, key| Call::new(&["chat", "start", "--project", "1", "--key", key, words, "--json"]);
        let (next, call) = match self.story {
            Story::Adopting if person.script_at() >= self.adopted => {
                (Story::GreetingStarted, start("Hello", "live-greeting"))
            }
            Story::GreetingStarted => {
                if created_chat(&last()?)? != 1 {
                    return Err("first copy chat must be the greeting the native client watches".into());
                }
                self.story = Story::GreetingReply;
                return Ok(false);
            }
            Story::GreetingReply if person.script_at() >= self.greeted => (
                Story::ChangeStarted,
                start(
                    &format!(
                        "Append exactly Changed by temper. followed by a newline to README.md in acme/widget. Keep the existing lines and change no other file. {}",
                        offer::REQUEST
                    ),
                    "live-change-chat",
                ),
            ),
            Story::ChangeStarted => {
                if created_chat(&last()?)? != 2 {
                    return Err("second copy chat must be the change chat the native client watches".into());
                }
                (Story::Offered, Call::new(&["task", "show", "2", "--until", "offered", "--timeout", "5s", "--json"]))
            }
            Story::Offered => {
                let waited = last()?;
                match offer::change_offer(&waited) {
                    Ok(number) => {
                        let args = offer::accept("2", number);
                        (Story::Accepted, Call::new(&args.iter().map(String::as_str).collect::<Vec<_>>()))
                    }
                    Err(why) => {
                        if waited["met"] == true || super::forge_land::require_chat_progress(&waited["task"]).is_err() {
                            return Err(self.no_offer(&why));
                        }
                        (
                            Story::Offered,
                            Call::new(&["task", "show", "2", "--until", "offered", "--timeout", "5s", "--json"]),
                        )
                    }
                }
            }
            Story::Accepted => {
                let change = offer::accepted_task(&last()?)?;
                (Story::Work(change), Call::new(&["task", "show", &change.to_string(), "--json"]))
            }
            Story::Work(change) => {
                let work = last()?;
                if offer::change_task(&work)? != change || work["requester"]["task"] != 2 {
                    return Err("the accepted work is the change beneath the second chat".into());
                }
                (Story::Branch, Call::new(&["change", "show", &change.to_string(), "--json"]))
            }
            Story::Branch => {
                let read = last()?;
                self.branch = Some(
                    read["branch"]
                        .as_str()
                        .filter(|branch| !branch.is_empty())
                        .ok_or("the change's branch")?
                        .as_bytes()
                        .into(),
                );
                self.story = Story::Pushed;
                return Ok(false);
            }
            Story::Adopting | Story::GreetingReply | Story::Pushed => return Ok(false),
        };
        self.story = next;
        calls.push(Step::Run(call));
        Ok(true)
    }

    fn no_offer(&self, reason: &str) -> String {
        let mut rows = Vec::new();
        let mut before = None::<String>;
        for _ in 0..32 {
            let mut args = vec!["task", "activity", "2", "--json"];
            if let Some(cursor) = &before {
                args.extend(["--before", cursor]);
            }
            let Ok(page) =
                super::ctl::try_alone(self.directory, Call::new(&args)).and_then(|call| super::ctl::try_json(&call))
            else {
                break;
            };
            rows.extend(page["rows"].as_array().into_iter().flatten().cloned());
            before = page["before"]["value"].as_str().map(str::to_owned);
            if before.is_none() {
                break;
            }
        }
        offer::no_offer(reason, &serde_json::json!({"rows":rows}))
    }
}

// Sign-in/account setup, inventory, copy charter read and its settings change.
const SETUP_CALLS: usize = 7;
fn sign_in_within() -> Duration {
    jig_protocol_config_fixtures::small().driver.client.sign_in_time
}
impl Judge<'_> {
    fn drive(&mut self, now: Time, procs: &mut [Process]) -> Result<(), String> {
        self.account(now, procs)?;
        if self.phase == Phase::Running && now >= self.poll {
            if check_completions(self.directory)? > 25 {
                return Err("live completion budget exceeded".into());
            }
            if self.pushed.borrow().is_none()
                && let Some(branch) = &self.branch
            {
                *self.pushed.borrow_mut() = pushed(self.directory, self.forge, branch, &self.baseline)?;
            }
            self.poll = now.saturating_add(Duration::from_millis(500));
        }
        let Process::Person(person) = &procs[1] else { return Err("native person".into()) };
        if !self.stopping()
            && person.finished
            && person.client.as_ref().is_some_and(Host::is_empty)
            && self.pushed.borrow().is_some()
        {
            let Process::Calls(calls) = &mut procs[2] else { return Err("live ctl".into()) };
            if !calls.idle() {
                return Ok(());
            }
            calls.release();
            let Process::Binary(binary) = &mut procs[0] else { return Err("binary".into()) };
            binary.signal(Signal::Terminate);
            self.phase = Phase::Stopping;
        }
        Ok(())
    }
}
impl Referee<Process> for Judge<'_> {
    fn act(&mut self, now: Time, procs: &mut [Process]) {
        if self.finding.is_none()
            && let Err(why) = self.drive(now, procs)
        {
            self.finding = Some(why);
        }
    }
    fn watch(&mut self, now: Time, procs: &[Process]) -> Result<(), String> {
        super::ctl::check(procs)?;
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        if self.stopping() && procs.iter().all(Host::is_empty) {
            self.phase = Phase::Settled;
        }
        let Process::Binary(binary) = &procs[0] else { return Err("binary".into()) };
        let Process::Person(person) = &procs[1] else { return Err("native person".into()) };
        if person.failed.is_some() {
            return Err(person.failed.as_deref().unwrap_or("person").to_owned());
        }
        if !self.stopping() && binary.exit_status().is_some() {
            return Err(format!("serve failed: {}", String::from_utf8_lossy(binary.stderr())));
        }
        if !self.running()
            && let Some(patience) = &mut self.signing
            && let Some(figures) = patience.failed()
        {
            return Err(format!("ChatGPT sign-in deadline: {figures}"));
        }
        if !self.running() && self.signing.is_none() && now >= self.signing_until {
            return Err("ChatGPT sign-in deadline".into());
        }
        if now >= self.deadline && self.phase != Phase::Settled {
            return Err(format!("live story deadline; pushed={}", self.pushed.borrow().is_some()));
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        (self.phase != Phase::Settled).then_some(if !self.running() {
            self.signing
                .as_ref()
                .and_then(super::patience::Patience::until)
                .unwrap_or(if self.signing.is_some() { self.deadline } else { self.signing_until })
                .min(self.deadline)
        } else if self.stopping() {
            self.deadline
        } else {
            self.poll.min(self.deadline)
        })
    }
    fn overdue(&self, now: Time) -> Option<String> {
        (self.phase != Phase::Settled && now >= self.deadline).then(|| "live native stories did not settle".into())
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && self.phase == Phase::Settled
    }
}

pub fn run(directory: &Path, forge: &Throwaway, instructions: &str, deadline: Duration) -> Result<Pushed, String> {
    let instructions = instructions.to_owned();
    let file = directory.join("settings.json");
    let clock = Clock::new();
    let started = clock.now().now;
    let mut binary = super::serve(directory);
    let streams = binary.take_streams().expect("binary pipes");
    let mut fds = streams.descriptors();
    let ctl_root = skein_shell::open_root(directory).expect("ctl parent root");
    fds.push(ctl_root);
    let root = skein_shell::open_root(directory).expect("native parent root");
    let pushed = Rc::new(RefCell::new(None));
    let (script, adopted, greeted) = person::live_adopt_and_change();
    let mut world = real::World::new(Judge {
        directory,
        forge,
        baseline: forge.branch_head(b"main").expect("initial main"),
        branch: None,
        adopted,
        greeted,
        story: Story::Adopting,
        pushed: pushed.clone(),
        poll: started,
        deadline: started.saturating_add(deadline),
        phase: Phase::Starting,
        signing_until: started.saturating_add(sign_in_within()),
        signing: (sign_in_within() < deadline).then(|| {
            super::patience::Patience::watching("the live story's ChatGPT sign-in", sign_in_within(), &binary)
        }),
        checked: 0,
        finding: None,
    });
    world.spawn_with_fds(binary.descriptors(), || Process::Binary(Box::new(binary)));
    world.spawn_with_fds(vec![root], || Process::Person(Box::new(person::Person::waiting_for_ctl(root, script))));
    world.spawn_with_fds(fds, || {
        let mut calls = Calls::new(
            ctl_root,
            vec![
                Step::Run(Call::sign_in()),
                Step::Run(Call::new(&["account", "connect", "1", "--key", "live-sign-in"])),
                Step::Run(Call::new(&["account", "list", "--until", "settled", "--json"])),
                Step::Run(Call::new(&["account", "list", "--json"])),
                Step::Run(Call::new(&["settings", "show", "--json"])),
                Step::Run(Call::new(&["settings", "show", "charter", "17", "--json"])),
                Step::Then(Box::new(move |calls| {
                    let charter = super::ctl::json(&calls[5]);
                    let mut value = charter["value"].clone();
                    value["turns"] = 5.into();
                    value["instructions"] = instructions.into();
                    let change = serde_json::json!({"items":[{"setting":charter["setting"],"set":value}]});
                    fs::write(&file, serde_json::to_vec(&change).expect("live settings JSON")).expect("settings FILE");
                    super::ctl::settings_change(&calls[4], &file, "live-settings")
                })),
            ],
            Some(&streams),
            None,
        );
        calls.hold();
        Process::Calls(Box::new(calls))
    });
    let outcome = world.try_run(&clock, deadline)?;
    if !outcome.procs.iter().all(Host::is_empty) {
        return Err("all real io settles".into());
    }
    let Process::Binary(binary) = &outcome.procs[0] else { return Err("binary".into()) };
    if binary.exit_status() != Some(skein_io::kernel::Exit::Code(0)) {
        return Err(format!(
            "assertion failed: left == right; left: {:?}; right: {:?}",
            binary.exit_status(),
            Some(skein_io::kernel::Exit::Code(0))
        ));
    }
    let Process::Person(person) = &outcome.procs[1] else { return Err("native person".into()) };
    let (branch, pushed) = pushed.borrow_mut().take().ok_or("a new run commit was pushed")?;
    Ok(Pushed {
        seen: Seen { signed_in: 1, finished: person.finished, stderr: binary.stderr().to_vec() },
        branch,
        pushed,
        wall_seconds: clock.now().now.saturating_since(started).as_nanos() / 1_000_000_000,
    })
}

#[must_use]
pub fn completions(directory: &Path) -> u32 {
    check_completions(directory).unwrap_or_else(|why| panic!("{why}"))
}
pub fn check_completions(directory: &Path) -> Result<u32, String> {
    count_completions(directory, &super::configuration::directories(directory))
}

/// Committed transcript turns, grouped by task and attempt (temper/docs/design/testing/live-tier.md, 2).
#[derive(Default)]
pub struct CompletionTurns(std::collections::BTreeMap<(u64, u64), std::collections::BTreeSet<u64>>);

impl CompletionTurns {
    pub fn read(&mut self, task: u64, activity: &Value) -> Result<(), String> {
        for row in activity["rows"].as_array().ok_or("completion rows missing")? {
            let Some(turn) = row.pointer("/event/owner/source/line/turn") else { continue };
            let attempt = turn["attempt"].as_u64().ok_or("completion attempt missing")?;
            let number = turn["turn"].as_u64().ok_or("completion turn missing")?;
            self.0.entry((task, attempt)).or_default().insert(number);
        }
        Ok(())
    }

    pub fn summary(&self, chat: u64, change: u64) -> Result<(u32, String), String> {
        let mut count = 0u32;
        let mut groups = Vec::new();
        for ((task, attempt), turns) in &self.0 {
            let size = u32::try_from(turns.len()).map_err(|_| "completion count overflow")?;
            count = count.checked_add(size).ok_or("completion count overflow")?;
            groups.push(format!("{task}/{attempt}:{size}"));
        }
        Ok((count, format!("COMPLETIONS chat={chat} change={change} count={count} turns={}", groups.join(" "))))
    }
}

/// Read this story's committed turns through ctl, including restarted
/// attempts. Each source turn names one transcript frame, as the fresh
/// story's file counter does, without opening any kept deployment file.
pub fn ctl_completions(client: &Path, tasks: &[u64]) -> Result<CompletionTurns, String> {
    let mut turns = CompletionTurns::default();
    for task in tasks {
        let number = task.to_string();
        let mut before = None::<String>;
        for page in 0..32 {
            let mut args = vec!["task", "activity", &number, "--limit", "32", "--json"];
            if let Some(before) = &before {
                args.extend(["--before", before]);
            }
            let read = super::ctl::try_alone(client, super::ctl::Call::new(&args))?;
            if read.exit != Some(skein_io::kernel::Exit::Code(0)) {
                return Err("completion read failed".into());
            }
            let activity: Value = serde_json::from_slice(&read.stdout).map_err(|error| error.to_string())?;
            turns.read(*task, &activity)?;
            before = activity["before"]["value"].as_str().map(str::to_owned);
            if before.is_none() {
                break;
            }
            if page == 31 {
                return Err("completion pagination exceeded 32 pages".into());
            }
        }
    }
    Ok(turns)
}

fn count_completions(config: &Path, directories: &temper_box_shell::directories::Directories) -> Result<u32, String> {
    use std::os::unix::ffi::OsStrExt;
    let value =
        super::read_start(&config.join(temper_config_shell::FILE), temper_config_shell::Shape::Standalone).document;
    let document = jig_protocol_config::document(
        &value,
        &jig_protocol_config::DocumentLimits { bytes: 1 << 20, tokens: 1 << 20, depth: 32 },
    )
    .map_err(|error| format!("document: {error:?}"))?;
    let at = jig_protocol_config::read::Object::new(&document, 0)
        .map_err(|error| format!("object: {error:?}"))?
        .member(&document, b"engine")
        .ok_or("engine member")?;
    let engine = temper_service::startup::engine(&document, at, &jig_directories(directories))
        .map_err(|error| format!("engine configuration: {error:?}"))?;
    let limits = codec::limits(&engine.limits.core).ok_or("store codec limits")?;
    let mut paths = Vec::new();
    let deployment = Path::new(std::ffi::OsStr::from_bytes(&engine.deployment.directory));
    files(&deployment.join("transcripts"), &mut paths)?;
    let mut count = 0;
    for path in paths {
        let bytes = fs::read(path).map_err(|error| format!("transcript: {error:?}"))?;
        let mut at = 0;
        while at + 4 <= bytes.len() {
            let length = usize::try_from(u32::from_be_bytes(
                bytes[at..at + 4].try_into().map_err(|error| format!("frame length: {error:?}"))?,
            ))
            .map_err(|error| format!("u32 fits: {error:?}"))?;
            if length < 12 || at + length > bytes.len() {
                break;
            }
            transcripts::frame::decode(&bytes[at..at + length], &limits)
                .map_err(|error| format!("durable turn: {error:?}"))?;
            count += 1;
            at += length;
        }
    }
    Ok(count)
}

/// Redact link secrets, API headers, Anthropic keys and structured credentials before diagnostic output.
#[must_use]
pub fn redact(text: &str) -> String {
    let mut output = text.to_owned();
    for key in ["secret=", "access_token=", "refresh_token=", "id_token=", "token=", "Bearer "] {
        let mut at = 0;
        while let Some(found) = output[at..].find(key) {
            let start = at + found + key.len();
            let end = output[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | '<' | '>'))
                .map_or(output.len(), |n| start + n);
            output.replace_range(start..end, "…");
            at = start + "…".len();
        }
    }
    for key in [
        "secret",
        "token",
        "access_token",
        "refresh_token",
        "id_token",
        "credential",
        "authorization",
        "api_key",
        "password",
    ] {
        let marker = format!("\"{key}\"");
        let mut at = 0;
        while let Some(found) = output[at..].find(&marker) {
            let start = at + found + marker.len();
            at = start;
            let rest = output[start..].trim_start();
            let Some(rest) = rest.strip_prefix(':') else { continue };
            let value = output.len() - rest.trim_start().len();
            let mut stream = serde_json::Deserializer::from_str(&output[value..]).into_iter::<Value>();
            if stream.next().is_some_and(|value| value.is_ok()) {
                let end = value + stream.byte_offset();
                output.replace_range(value..end, "\"…\"");
                at = value + "\"…\"".len();
            }
        }
    }
    let mut at = 0;
    while let Some(found) = output[at..].to_ascii_lowercase().find("x-api-key:") {
        let header = at + found + "x-api-key:".len();
        let start = output.len() - output[header..].trim_start().len();
        let end = output[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | '<' | '>'))
            .map_or(output.len(), |n| start + n);
        output.replace_range(start..end, "…");
        at = start + "…".len();
    }
    let mut at = 0;
    while let Some(found) = output[at..].find("sk-ant-") {
        let start = at + found;
        at = start + "sk-ant-".len();
        if output[..start].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let end = output[at..]
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .map_or(output.len(), |n| at + n);
        output.replace_range(start..end, "…");
        at = start + "…".len();
    }
    output
}

fn append_notice(text: &str) {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let Some(path) = temper_test_env::value(&temper_test_env::LIVE_NOTICE) else { return };
    // The launcher creates this private file before its first build.
    match fs::OpenOptions::new().append(true).mode(0o600).open(path) {
        Ok(mut file) => {
            if let Err(error) = writeln!(file, "{text}") {
                eprintln!("live notice write: {error}");
            }
        }
        Err(error) => eprintln!("live notice open: {error}"),
    }
}

/// The same safe diagnostics reach stderr and, optionally, the person's terminal.
pub fn notice(text: &str) {
    let safe = redact(text);
    eprintln!("{safe}");
    append_notice(&safe);
}

/// Only the transient private notice contains the full sign-in link.
pub fn client_notice(link: &str) {
    eprintln!("CLIENT {}", link.split('?').next().unwrap_or(link));
    append_notice(&format!("CLIENT {link}"));
}
