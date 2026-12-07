use super::*;
use jig_client_protocol_link::{Limits, translate};
use skein_lib::{List, Reader, RequestRecord};
pub const KEPT_KEY: [u8; 16] = [9; 16];
const PARTY: u64 = 7;
const PROJECT: u32 = 3;
const TASK_RECORD_NUMBER: u64 = 7; // The chip in jig_client_test_records::task_record().
const BUDGET: u64 = 7; // Fits the shared authority's spend, exposing an admitted chat.
/// The engine's membership offer for recovery and project-setup stories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offers {
    /// A single project offering chat.
    Chat,
    /// A deployment with this many project memberships.
    Projects(u32),
}
fn link_limits() -> Limits {
    let limits = crate::limits::native().root.domain.client;
    Limits::new(limits.domain, limits.exchanges).expect("native link limits")
}
fn piece(bytes: &[u8]) -> Box<[u8]> {
    let mut out = u32::try_from(bytes.len()).expect("piece length").to_be_bytes().to_vec();
    out.extend_from_slice(bytes);
    out.into_boxed_slice()
}
pub fn chat_me() -> w::Me {
    let text = jig_client_test_records::wire_text;
    let template = w::Template {
        cadence: None,
        name: Some(b"chat".as_slice().into()),
        resources: List::with_capacity(0),
        number: jig_client::shapes::CHAT,
        shown: text(b"chat"),
        executor: w::TemplateExecutor::Charter(w::TemplateCharter { value: 1 }),
        contract: w::TaskContractDocument::Report(w::TaskContractDocumentReport { words: 32 }),
        shallower: 1,
        budget: w::TemplateBudget::Amount(w::TemplateAmount { value: BUDGET }),
        deadline: w::TemplateDeadline::None,
        tracked: None,
        flags: w::TaskFlags {
            ended_by: w::EndedBy::Result,
            conversation: true,
            listed: false,
            retention: w::Retention::Kept,
        },
        label: jig_client::shapes::CHAT,
        grace: None,
        llm: None,
    };
    let asking = w::Template {
        name: Some(b"ask-temper".as_slice().into()),
        number: 5,
        shown: text(b"Ask temper"),
        executor: w::TemplateExecutor::Charter(w::TemplateCharter { value: 11 }),
        ..template.clone()
    };
    let charters = List::from_boxed(Box::new([1, 11]));
    let templates = [piece(&encode!(template)), piece(&encode!(asking))].concat();
    let creating = w::CreatingBounds {
        within: w::BoundsCreate {
            authority: jig_client_test_records::wire_owner_authority_document(),
            pool_left: BUDGET,
            charters,
            procedures: List::with_capacity(0),
            latest: None,
            budget: BUDGET,
            maximum_budget: BUDGET,
            maximum_deadline: None,
        },
        beyond: w::Beyond::Proposed(w::BeyondProposed { to: w::Recipient::Party(w::RecipientParty { value: PARTY }) }),
    };
    let project = w::MeProject {
        left_out: 0,
        members: 0,
        defaults: List::with_capacity(0),
        public: None,
        project: PROJECT,
        name: text(b"shop"),
        role: w::HeldRole::Owner,
        pool: None,
        templates: templates.into(),
        creating: Some(creating),
        models: List::with_capacity(0),
    };
    let mut parts = jig_client_test_records::frame_record();
    parts.projects = piece(&encode!(project));
    parts.retention = Duration::from_secs(3600);
    parts
}
pub(super) fn record(party: u64) -> jig_client::Record {
    let lim = link_limits();
    let me = translate::documents::frame(chat_me(), &lim).expect("chat me");
    let request = jig_client::shapes::chat_from(
        &me,
        PROJECT,
        5,
        jig_client::contract::Text::new(b"hello".as_slice().into(), crate::limits::native().root.tools.text)
            .expect("words"),
    )
    .expect("chat shape");
    stored_request(party, jig_client::Ask::Jig(Box::new(request)))
}
pub(super) fn stored_request(party: u64, request: jig_client::Ask) -> jig_client::Record {
    let lim = link_limits();
    let table = translate::store::table(
        &RequestRecord {
            key: KEPT_KEY,
            scope: party,
            first_sent: None,
            request: jig_client::Held {
                key: jig_client::Key { asker: temper_client_tools::root::RUNNER.asker(), number: 9 << 32 | 1 },
                request,
            },
        },
        &lim,
    )
    .expect("kept table");
    let kept = w::Kept { layout: w::LAYOUT, record: encode!(table) };
    jig_client::Record { key: KEPT_KEY.into(), bytes: encode!(kept) }
}
pub fn small_store(records: &[jig_client::Record]) -> Box<[u8]> {
    let mut bytes = u32::try_from(records.len()).expect("record count").to_be_bytes().to_vec();
    for record in records {
        bytes.extend_from_slice(&piece(&record.key));
        bytes.extend_from_slice(&piece(&record.bytes));
    }
    bytes.into_boxed_slice()
}
pub fn kept_chat() -> Box<[u8]> {
    small_store(&[record(PARTY)])
}
pub fn other_party() -> Box<[u8]> {
    small_store(&[record(PARTY + 1)])
}
pub fn dropped() -> Box<[u8]> {
    small_store(&[jig_client::Record { key: KEPT_KEY.into(), bytes: b"unread".as_slice().into() }])
}
impl Frame {
    pub fn act_with(store: Box<[u8]>) -> Self {
        Self::act_words_with(CHAT, store)
    }
    pub fn act_words_with(words: &[&[u8]], store: Box<[u8]>) -> Self {
        let mut frame = Self::act(words);
        frame.store = Some(store);
        frame.offers = Some(Offers::Chat);
        frame
    }
    pub fn answer_kept(&mut self) {
        self.answer_kept = Some(());
        self.sign_in_then_deliver_me();
    }
    pub fn answer_new_act(&mut self) {
        self.answer_new = Some(());
        self.sign_in_then_deliver_me();
    }
    pub fn store_erase(&mut self) {
        self.hold_stores = None;
        self.run();
    }
    pub fn drop_stream(&mut self) {
        self.deliver = None;
        self.sockets.get_mut(&self.stream.expect("open stream")).expect("stream socket").eof = Some(());
        self.run();
    }
    pub fn fail_erase(&mut self) {
        self.fail_store = Some(());
        self.store_erase();
    }
    pub fn root_kept(&self) -> u32 {
        self.host.root.kept()
    }
    pub fn act_sent(&self) -> bool {
        self.acts.iter().any(|key| !self.is_kept(key))
    }
    pub fn store_count(&self) -> u32 {
        self.store_writes
    }
    pub fn kept_records(&self) -> u32 {
        let bytes = self.stored(b"store").or(self.store.as_deref()).expect("store");
        Reader::new(bytes).u32().expect("small store")
    }
    pub(super) fn act_reply(&mut self, fd: Fd, body: &[u8]) {
        let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(body)).expect("keyed request");
        self.acts.push(keyed.key);
        if self.playground.is_some() {
            self.playground_start_reply(fd, &keyed);
            return;
        }
        if let Some(value) = &keyed.value {
            self.carried_keys.push(value.clone());
        }
        if self.move_mode && matches!(&keyed.owner, w::Owner::Jig) {
            self.move_reply(fd, &keyed);
            return;
        }
        if !if self.is_kept(&keyed.key) { self.answer_kept.is_some() } else { self.answer_new.is_some() } {
            return;
        }
        if self.project_make_reply(fd, &keyed) || self.setup_reply(fd, &keyed) {
            return;
        }
        self.hold_stores = Some(());
        if matches!(&keyed.owner, w::Owner::Family(_)) {
            self.adopt_reply(fd, &keyed);
            return;
        }
        let value = w::DocumentOutcome::Created(w::OutcomeCreated { first: 41, last: 41, given: None });
        self.document_reply(fd, value);
    }
    fn document_reply(&mut self, fd: Fd, value: w::DocumentOutcome) {
        let outcome = w::Outcome::Document(w::OutcomeDocument { value });
        let answer = w::Final::Done(w::Done { outcome });
        let owned = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(answer) };
        let answer = w::KeyedAnswer::FinalAnswer(owned);
        self.reply(fd, &encode!(answer));
    }
    pub(super) fn reply(&mut self, fd: Fd, body: &[u8]) {
        let reply = &mut self.sockets.get_mut(&fd).expect("socket").reply;
        reply.extend(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).bytes());
        reply.extend(body.iter().copied());
    }
}

pub const ADOPT: &[&[u8]] = &[
    b"repository",
    b"adopt",
    b"--project",
    b"shop",
    b"--owner",
    b"o",
    b"--name",
    b"n",
    b"--landing",
    b"main",
    b"--key",
    b"adopt-repo",
];
pub fn unanswered_adopt() -> Box<[u8]> {
    let mut first = Frame::act_words_with(ADOPT, small_store(&[]));
    first.sign_in_then_deliver_me();
    first.store_snapshot()
}
impl Frame {
    fn is_kept(&self, key: &[u8; 16]) -> bool {
        self.initial_records().iter().any(|record| record.key.as_ref() == key)
    }
    pub fn initial_records(&self) -> Vec<jig_client::Record> {
        let Some(bytes) = &self.store else { return Vec::new() };
        let count = Reader::new(bytes).u32().expect("store count");
        let mut rest = &bytes[4..];
        let mut records = Vec::new();
        for _ in 0..count {
            let length = Reader::new(rest).u32().expect("key length") as usize;
            let key = rest[4..4 + length].into();
            rest = &rest[4 + length..];
            let length = Reader::new(rest).u32().expect("record length") as usize;
            let bytes = rest[4..4 + length].into();
            rest = &rest[4 + length..];
            records.push(jig_client::Record { key, bytes });
        }
        records
    }
    pub fn answer_restored(&mut self) {
        self.reply_to_restored();
        self.run();
    }
    pub(super) fn reply_to_restored(&mut self) {
        self.answer_kept = Some(());
        let mut requests = Vec::new();
        for (fd, socket) in &self.sockets {
            if !socket.closed
                && socket.reply.is_empty()
                && let Some(end) = skein_lib::bytes::find(&socket.request, b"\r\n\r\n")
                && socket.request.starts_with(b"POST /jig/v1/request ")
            {
                requests.push((*fd, socket.request[end + 4..].to_vec()));
            }
        }
        for (fd, bytes) in requests {
            self.act_reply(fd, &bytes);
        }
    }
    fn adopt_reply(&mut self, fd: Fd, keyed: &w::Keyed) {
        use temper_client_protocol_wire::{self as wire, v1 as f};
        let answer = f::Answer {
            outcome: if self.setting_up_projects() {
                let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(keyed.request.as_ref()))
                    .expect("adoption envelope");
                let request = wire::decode_requesting(envelope.record.as_ref(), &f::CEILINGS).expect("forge request");
                let f::Request::Adopt(adopt) = request.request else { panic!("expected adoption") };
                assert_eq!(adopt.project, 3);
                assert_eq!(
                    (adopt.owner.as_ref(), adopt.name.as_ref(), adopt.landing.as_ref()),
                    (b"o".as_slice(), b"n".as_slice(), b"main".as_slice())
                );
                adopted()
            } else {
                f::Outcome::ForgeRefused(f::ForgeRefused { reason: f::ForgeReason::NotFound })
            },
        };
        let owned = w::Owned {
            owner: w::Owner::Family(w::Family { number: wire::FORGE }),
            version: wire::CLIENT_VERSION,
            record: wire::answer(&answer),
        };
        self.reply(fd, &encode!(w::KeyedAnswer::FinalAnswer(owned)));
    }
}

/// Memberships encoded independently of ctl's receiving capacity.
pub fn project_me(count: u32) -> w::Me {
    let mut parts = chat_me();
    let mut reader = Reader::new(&parts.projects);
    let size = reader.u32().expect("membership size");
    let project = w::MeProject::decode(&w::CEILINGS, &mut Reader::new(reader.bytes(size).expect("membership")))
        .expect("membership record");
    let mut projects = Vec::new();
    for number in 1..=count {
        let mut row = project.clone();
        row.project = number;
        let name = if number == 3 { "proof-5-clearer-words".to_owned() } else { format!("project-{number}") };
        row.name = jig_client_test_records::wire_text(name.as_bytes());
        projects.extend_from_slice(&piece(&encode!(row)));
    }
    parts.projects = projects.into();
    parts
}

impl Frame {
    /// Start project creation with two memberships and the shipped ctl preset.
    pub fn project_setup() -> Self {
        let mut frame = Self::read(&["project", "make", "proof-5-clearer-words", "--key", "third-project"]);
        frame.offers = Some(Offers::Projects(2));
        frame.complete_acts = true;
        frame
    }
    /// Invoke ctl afresh with the same client directory and engine memberships.
    pub fn setup_call(&self, words: &[&str]) -> Self {
        let mut frame = Self::read(words);
        frame.offers = self.offers;
        frame.store = self.stored(b"store").or(self.store.as_deref()).map(Into::into);
        frame.address = self.address;
        frame.token = self.token;
        frame.complete_acts = true;
        frame
    }
    fn setting_up_projects(&self) -> bool {
        matches!(self.offers, Some(Offers::Projects(_)))
    }
    fn project_make_reply(&mut self, fd: Fd, keyed: &w::Keyed) -> bool {
        if !self.setting_up_projects() || !matches!(&keyed.owner, w::Owner::Jig) {
            return false;
        }
        let ask = w::Ask::decode(&w::CEILINGS, &mut Reader::new(keyed.request.as_ref())).expect("setup ask");
        let w::Ask::MakeProject(make) = ask else { panic!("expected project creation") };
        assert_eq!(make.name.as_ref(), b"proof-5-clearer-words");
        assert_eq!(self.offers, Some(Offers::Projects(2)));
        self.offers = Some(Offers::Projects(3));
        let value = w::DocumentOutcome::ProjectMade(w::OutcomeProjectMade { project: 3 });
        self.document_reply(fd, value);
        true
    }
    pub(super) fn read_forge(&mut self, fd: Fd, read: w::Owned) {
        use f::Record as _;
        use temper_client_protocol_wire::{self as wire, v1 as f};

        assert_eq!(read.owner, w::Owner::Family(w::Family { number: wire::FORGE }));
        assert_eq!(read.version, wire::CLIENT_VERSION);
        let family = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&read.record)).expect("family read");
        let reading = wire::decode_reading(&family.record, &f::CEILINGS).expect("temper read");
        if reading.read == f::Read::Playground {
            assert_eq!(family.scope, w::Scope::Deployment);
            assert_eq!(family.window, w::Window { rows: 0, after: None });
            self.playground_read_reply(fd, read);
            return;
        }
        if let Some(finding) = &self.finding {
            assert_eq!(family.scope, w::Scope::Project(w::ScopeProject { value: PROJECT }));
            assert_eq!(family.window, w::Window { rows: 0, after: None });
            assert_eq!(reading.read, f::Read::Finding(f::FindingRead { project: PROJECT, number: finding.row.number }));
            let answer = f::FindingAnswer { result: f::FindingResult::Finding(Box::new(finding.clone())) };
            let record = wire::finding_answer(&answer);
            self.reply(fd, &encode!(w::ReadAnswer::Value(w::Owned { record, ..read })));
            return;
        }
        assert_eq!(family.window, w::Window { rows: 1, after: None });
        if let f::Read::HandedFile(file) = reading.read {
            assert_eq!(family.scope, w::Scope::Deployment);
            self.serve_download(fd, read, &file);
            return;
        }
        assert_eq!(family.scope, w::Scope::Project(w::ScopeProject { value: PROJECT }));
        if let f::Read::TaskDetails(details) = reading.read {
            assert_eq!(details.task, TASK_RECORD_NUMBER);
            // The ordinary fixture task holds neither a copy nor documents.
            self.reply(fd, &encode!(w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown })));
            return;
        }
        assert_eq!(reading.read, f::Read::Ways(f::WaysRead { project: PROJECT }));
        // The project has no ways.toml.
        let ways = f::Ways {
            state: f::WaysState::Stock,
            refused: None,
            offered: List::with_capacity(0),
            ignored: List::with_capacity(0),
        };
        let record = ways.encode(&f::CEILINGS).expect("stock ways fit");
        self.reply(fd, &encode!(w::ReadAnswer::Value(w::Owned { record, ..read })));
    }
    /// Answer setup's project read, or the task read used by other stories.
    pub(super) fn read_setup_or_task(&mut self, fd: Fd, record: &[u8]) {
        if !self.setting_up_projects() {
            self.read_task(fd);
            return;
        }
        let read = w::Read::decode(&w::CEILINGS, &mut Reader::new(record)).expect("project read");
        let w::Read::Project(read) = read else { panic!("expected project read") };
        assert_eq!(read.project, 3);
        let mut parts = jig_client_test_records::owner_project_record();
        parts.number = 3;
        parts.name = jig_client_test_records::wire_text(b"proof-5-clearer-words");
        let value = w::ReadValue::Project(parts);
        let owned = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record: encode!(value) };
        self.reply(fd, &encode!(w::ReadAnswer::Value(owned)));
    }
}

fn adopted() -> temper_client_protocol_wire::v1::Outcome {
    use temper_client_protocol_wire::v1 as f;
    f::Outcome::Adopted(f::Adopted {
        landing: b"main".as_slice().into(),
        forge: 3,
        repository: 42,
        owner: b"o".as_slice().into(),
        name: b"n".as_slice().into(),
        role: f::Role::Owned,
        home: true,
        kinds: f::Kinds {
            read: true,
            push: true,
            open: true,
            land: true,
            review: true,
            status: true,
            comment: true,
            issue: true,
            branch: true,
        },
        protection: f::Protection::Unknown,
    })
}
