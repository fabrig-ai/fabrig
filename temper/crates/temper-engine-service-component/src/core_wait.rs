//! Input gates and the settings warnings after start (temper/docs/design/protocol/service-process.md, 1.2;
//! temper/docs/design/protocol/configuration/stock.md, 2; jig/docs/design/domain/engine/settings-store.md, 1).
use alloc::boxed::Box;
use jig_domain_core::{
    settings::{Brought, Lacking, Left, LeftBy, Setting},
    start::Phase,
};
use skein_lib::{Decimal, List, Time, bytes, length::len_u64};
use temper_engine_domain_forge::{hold_words, routing::append};

/// Why the gate keeps a party's input from the root (protocol/service-process.md, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CoreWait {
    Starting { step: Option<Phase> },
    ForgeRecords,
    FirstPeriods,
    Resolving,
    Store { oldest: u64, in_flight: u64 },
    Watermark { backlog: u64, watermark: u32 },
}
impl CoreWait {
    /// The bounded, payload-free reason following the core's not-answering line.
    #[must_use]
    pub fn words(self) -> Box<[u8]> {
        match self {
            Self::Starting { step } => bytes::concat(&[b"starting: ", starting(step)]),
            Self::ForgeRecords => b"loading the forges' records".as_slice().into(),
            Self::FirstPeriods => b"opening the first periods".as_slice().into(),
            Self::Resolving => b"resolving the forges' names".as_slice().into(),
            Self::Store { oldest, in_flight } => bytes::concat(&[
                b"waiting for the store to make commit ",
                Decimal::of(oldest).as_bytes(),
                b" durable, the oldest of ",
                Decimal::of(in_flight).as_bytes(),
                b" in flight",
            ]),
            Self::Watermark { backlog, watermark } => bytes::concat(&[
                b"at its watermark: ",
                Decimal::of(backlog).as_bytes(),
                b" of ",
                Decimal::of(u64::from(watermark)).as_bytes(),
                b" in flight",
            ]),
        }
    }
}
pub(crate) fn starting(step: Option<Phase>) -> &'static [u8] {
    match step {
        None | Some(Phase::LoadCore) => b"loading the core's records",
        Some(Phase::LoadInbox) => b"loading the inbox",
        Some(Phase::RestoreConnector { .. }) => b"loading the forge's records",
        Some(Phase::Link) => b"linking the forge's records",
        Some(Phase::Sweep) => b"sweeping",
        Some(Phase::Switch) => b"switching the store",
        Some(Phase::Wires) => b"committing the wires",
        Some(Phase::AdoptRuns) => b"adopting runs",
        Some(Phase::Open) => b"opening decisions",
    }
}

/// One warning after start, including both kinds of settings kept after a release (jig/docs/design/domain/engine/settings.md, 1).
pub(crate) fn settings_warning(kept: &[Setting], unnamed: &[Setting]) -> Box<[u8]> {
    let mut line: Box<[u8]> = Box::new([]);
    if !kept.is_empty() {
        line = bytes::copy_of(b"settings kept at stock numbers as a deployment's own (the stock's 1 to 32, a deployment's own 33 to 64): ");
        line = setting_list(&line, kept);
        line = bytes::concat(&[
            &line,
            b"; a release whose stock brings one of these numbers refuses its start until each moves to 33 to 64",
        ]);
    }
    if !unnamed.is_empty() {
        let separator: &[u8] = if line.is_empty() { b"" } else { b"; " };
        line = bytes::concat(&[&line, separator, b"settings offered without a name now reserved by the stock: "]);
        line = setting_list(&line, unnamed);
    }
    line
}

fn setting_list(prefix: &[u8], settings: &[Setting]) -> Box<[u8]> {
    let mut line = bytes::copy_of(prefix);
    for (at, setting) in settings.iter().enumerate() {
        let separator: &[u8] = if at == 0 { b"" } else { b", " };
        let (kind, number): (&[u8], u32) = match *setting {
            Setting::Charter(n) => (b"charter", n),
            Setting::Template(n) => (b"template", n),
            Setting::Policy(n) => (b"policy", n),
            Setting::Model(n) => (b"model", n),
            Setting::Rules
            | Setting::Limits
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. } => unreachable!("only ranged kinds are kept"),
        };
        line = bytes::concat(&[&line, separator, kind, b" ", Decimal::of(u64::from(number)).as_bytes()]);
    }
    line
}

/// The startup note's payload bound, excluding the shell's prefix and newline.
pub(crate) const BROUGHT_BYTES: u32 = 1024;
const LEFT_PREFIX: &[u8] = b"could not bring: ";
const WAY_OUT: &[u8] = b"; once the bound is raised, a restart brings them to projects' policies and live tasks, and the deployment's own rules and policies take them by a change of settings";

/// One report after start. Keep the way out whole even when not all the lists fit.
pub(crate) fn settings_brought(brought: &Brought) -> Option<Box<[u8]>> {
    if brought.executors.is_empty() && brought.left.is_empty() {
        return None;
    }
    let mut line = List::with_capacity(BROUGHT_BYTES);
    if !brought.executors.is_empty() {
        let reserve = if brought.left.is_empty() {
            0
        } else {
            b"; "
                .len()
                .saturating_add(LEFT_PREFIX.len())
                .saturating_add(omitted_bytes(brought.left.len()))
                .saturating_add(WAY_OUT.len())
        };
        append_gains(&mut line, brought, skein_lib::usize_of(BROUGHT_BYTES).saturating_sub(reserve));
    }
    if !brought.left.is_empty() {
        if !line.is_empty() {
            append(&mut line, b"; ");
        }
        append(&mut line, LEFT_PREFIX);
        let room = skein_lib::usize_of(line.room()).saturating_sub(WAY_OUT.len());
        let mut entries = Entries::new(brought.left.len(), room);
        // One extra byte distinguishes an oversized entry from one that just fits.
        let mut item = List::with_capacity(BROUGHT_BYTES.saturating_add(1));
        for left in &brought.left {
            item.clear();
            left_words(&mut item, left);
            if !entries.add(item.as_slice(), b", ") {
                break;
            }
        }
        append(&mut line, &entries.finish());
        append(&mut line, WAY_OUT);
    }
    Some(line.into_boxed())
}

fn append_gains(line: &mut List<u8>, brought: &Brought, limit: usize) {
    let mut projects = 0_usize;
    for setting in &brought.gained {
        if let Setting::ProjectPolicy { .. } = setting {
            projects = projects.saturating_add(1);
        }
    }
    let holders = brought
        .gained
        .len()
        .saturating_sub(projects)
        .saturating_add(usize::from(projects != 0))
        .saturating_add(usize::from(brought.tasks != 0));
    append(line, b"brought ");
    let room = limit.saturating_sub(line.as_slice().len()).saturating_sub(b" to ".len());
    let mut executors = Entries::new(brought.executors.len(), room.saturating_sub(omitted_bytes(holders)));
    let mut item = List::with_capacity(BROUGHT_BYTES);
    for executor in &brought.executors {
        item.clear();
        hold_words::executor(&mut item, *executor);
        if !executors.add(item.as_slice(), executors.conjunction()) {
            break;
        }
    }
    let executors = executors.finish();
    append(line, &executors);
    append(line, b" to ");
    let mut gains = Entries::new(holders, room.saturating_sub(executors.len()));
    for setting in &brought.gained {
        if let Setting::ProjectPolicy { .. } = setting {
            continue;
        }
        item.clear();
        holder_words(&mut item, *setting);
        if !gains.add(item.as_slice(), gains.conjunction()) {
            append(line, &gains.finish());
            return;
        }
    }
    if projects != 0 {
        item.clear();
        number(&mut item, len_u64(projects));
        append(&mut item, if projects == 1 { b" project's policy" } else { b" projects' policies" });
        if !gains.add(item.as_slice(), gains.conjunction()) {
            append(line, &gains.finish());
            return;
        }
    }
    if brought.tasks != 0 {
        item.clear();
        number(&mut item, u64::from(brought.tasks));
        append(&mut item, if brought.tasks == 1 { b" live task" } else { b" live tasks" });
        gains.add(item.as_slice(), gains.conjunction());
    }
    append(line, &gains.finish());
}

fn holder_words(words: &mut List<u8>, setting: Setting) {
    match setting {
        Setting::Rules => append(words, b"the deployment's rules"),
        Setting::Policy(policy) => {
            append(words, b"policy ");
            number(words, u64::from(policy));
        }
        Setting::ProjectPolicy { project } => {
            append(words, b"project ");
            number(words, u64::from(project));
            append(words, b"'s policy");
        }
        Setting::Limits
        | Setting::Worker(_)
        | Setting::Provider(_)
        | Setting::Charter(_)
        | Setting::Template(_)
        | Setting::Model(_)
        | Setting::Application { .. } => unreachable!("only rules and policies gain delegation on start"),
    }
}

fn left_words(words: &mut List<u8>, left: &Left) {
    match left.list {
        Lacking::Ceiling(setting) => holder_words(words, setting),
        Lacking::Role { setting, role } => {
            append(words, b"role ");
            number(words, u64::from(role));
            append(words, b" of ");
            holder_words(words, setting);
        }
        Lacking::Task(task) => {
            append(words, b"task ");
            number(words, task);
        }
    }
    append(words, if let Lacking::Ceiling(Setting::Rules) = left.list { b" lack " } else { b" lacks " });
    for (at, executor) in left.executors.iter().enumerate() {
        append(words, join(at, left.executors.len().saturating_sub(at)));
        hold_words::executor(words, *executor);
    }
    append(
        words,
        match left.why {
            LeftBy::Check => b" failing its check",
            LeftBy::Bound => {
                if let Lacking::Task(_) = left.list {
                    b" at tasks.executor_kinds"
                } else {
                    b" at authority.executors"
                }
            }
        },
    );
}

fn number(words: &mut List<u8>, n: u64) {
    append(words, Decimal::of(n).as_bytes());
}

fn join(at: usize, left: usize) -> &'static [u8] {
    if at == 0 {
        b""
    } else if left == 1 {
        b" and "
    } else {
        b", "
    }
}

fn omitted_bytes(left: usize) -> usize {
    if left == 0 {
        0
    } else {
        b" and ".len().saturating_add(Decimal::of(len_u64(left)).as_bytes().len()).saturating_add(b" more".len())
    }
}

/// A prefix of whole entries, budgeting room for its omitted count.
struct Entries {
    words: List<u8>,
    left: usize,
}
impl Entries {
    fn new(total: usize, limit: usize) -> Self {
        Self { words: List::with_capacity(u32::try_from(limit).expect("within the startup note")), left: total }
    }
    fn conjunction(&self) -> &'static [u8] {
        join(usize::from(!self.words.is_empty()), self.left)
    }
    fn add(&mut self, item: &[u8], separator: &[u8]) -> bool {
        let separator: &[u8] = if self.words.is_empty() { b"" } else { separator };
        let rest = self.left.saturating_sub(1);
        if separator.len().saturating_add(item.len()).saturating_add(omitted_bytes(rest))
            > skein_lib::usize_of(self.words.room())
        {
            return false;
        }
        append(&mut self.words, separator);
        append(&mut self.words, item);
        self.left = rest;
        true
    }
    fn finish(mut self) -> Box<[u8]> {
        if self.left != 0 {
            if !self.words.is_empty() {
                append(&mut self.words, b" ");
            }
            append(&mut self.words, b"and ");
            number(&mut self.words, len_u64(self.left));
            append(&mut self.words, b" more");
        }
        self.words.into_boxed()
    }
}

/// One reason held; a line when it has kept inputs 1 s, again on change,
/// and once when the gate passes again.
pub(crate) struct Watch {
    since: Option<Time>,
    written: Option<CoreWait>,
}
impl Watch {
    pub(crate) const fn new() -> Self {
        Self { since: None, written: None }
    }
    pub(crate) fn kept(&mut self, now: Time, why: CoreWait) -> Option<crate::Note> {
        let since = *self.since.get_or_insert(now);
        if now.saturating_since(since) < crate::long_pass::LONG_PASS || self.written == Some(why) {
            return None;
        }
        self.written = Some(why);
        Some(crate::Note::CoreWaiting { why })
    }
    pub(crate) fn passed(&mut self) -> Option<crate::Note> {
        self.since = None;
        match self.written.take() {
            Some(_) => Some(crate::Note::CoreAnswers),
            None => None,
        }
    }
}
