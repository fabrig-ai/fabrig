//! The worker's own lines (temper/docs/design/protocol/services.md, 7).
use temper_shell::directories::Directories;
use temper_worker_service::worker_alone as service;

/// A worker alone has no listening diagnostic; its first drain carries its worker notes.
pub fn worker_listening_line(service: &mut service::Service, binary: &str) -> Option<(String, bool)> {
    worker_note_line(service, binary).map(|line| (line, false))
}
pub fn worker_note_line(service: &mut service::Service, binary: &str) -> Option<String> {
    service.notes().pop().map(|note| note_line(binary, note))
}
#[must_use]
pub fn worker_service_ending(
    service: &service::Service,
    binary: &str,
    failed: bool,
    directories: &Directories,
    store: &[u8],
) -> (String, u8) {
    ending_with_binary(binary, service.end(), failed, directories, store)
}
#[must_use]
#[expect(clippy::too_many_lines, reason = "each worker note has one exhaustive line translation")]
pub fn note_line(binary: &str, note: service::Note) -> String {
    match note {
        service::Note::CopiesByClone => format!("{binary} worker: copies by clone\n"),
        service::Note::CopiesByBytes { why } => copies_by_bytes_line(binary, &why),
        service::Note::Warm(note) => warm_line(binary, &note),
        service::Note::Git { run, attempt, job, repository, what } => {
            use temper_worker_domain::{
                Git,
                checkout::git::{Into, Want},
            };
            let mut line = format!("{binary} worker: run {run} attempt {attempt}");
            if let Some((kind, verb)) = job {
                use std::fmt::Write as _;
                let verb = verb.escape_ascii();
                write!(line, " job {kind} {verb}").expect("format job kind and verb");
            }
            match what {
                Git::Fetch { want, into } => {
                    line.push_str(" fetch ");
                    escape_detail(&mut line, &repository);
                    match want {
                        Want::Branch { branch } => {
                            line.push_str(" branch ");
                            escape_detail(&mut line, &branch);
                        }
                        Want::Commit { commit } => {
                            line.push_str(" commit ");
                            line.push_str(&commit_id(commit));
                        }
                        Want::Default => line.push_str(" default"),
                    }
                    line.push_str(match into {
                        Into::Fetched => " into fetched",
                        Into::Landing => " into landing",
                    });
                }
                Git::Counts => {
                    line.push_str(" counts ");
                    escape_detail(&mut line, &repository);
                }
                Git::CheckOut { commit } => {
                    line.push_str(" check out ");
                    escape_detail(&mut line, &repository);
                    line.push(' ');
                    line.push_str(&commit_id(commit));
                }
            }
            line.push('\n');
            line
        }
        service::Note::FenceReady => "reach: can confine assigned attempts\n".into(),
        service::Note::FenceUnavailable { why } => {
            let mut line = String::from("reach: cannot confine assigned attempts: ");
            escape_detail(&mut line, &why);
            line.push('\n');
            line
        }
        service::Note::ReachPath { path } => {
            let mut line = String::from("reach: the agents' PATH names ");
            escape_detail(&mut line, &path);
            line.push_str(", outside the reach\n");
            line
        }
        service::Note::Memlock { limit_kib, agents, slots } => format!(
            "memlock: ulimit -l is {limit_kib} KiB: room for {agents} agents of this worker's {slots} places, \
             on a kernel that charges io_uring rings to it; raise memlock in /etc/security/limits.conf\n"
        ),
        service::Note::FenceRefused { run, attempt, why } => {
            let why = String::from_utf8_lossy(&why);
            format!("{binary} worker: run {run} attempt {attempt} refused: {why}\n")
        }
        service::Note::FencePlanFailed { run, attempt, detail } => {
            let mut line = format!("run {run} attempt {attempt}: confined spawn failed: ");
            escape_detail(&mut line, &detail);
            line.push('\n');
            line
        }
        service::Note::FenceSpawnFailed { run, attempt, path, why } => {
            use std::fmt::Write as _;
            let mut line = format!("run {run} attempt {attempt}: confined spawn failed");
            if let Some(path) = path {
                line.push_str(" at ");
                escape_detail(&mut line, &path);
            }
            writeln!(line, ": {why}").expect("format failure");
            line
        }
        service::Note::AgentReach { run, attempt, reach } => reach_line(run, attempt, reach),
        service::Note::Paused { state, drain } => pause_line(binary, state, drain),
        service::Note::FiguresTaken { figures } => figure_line("taken live", &figures),
        service::Note::FiguresWaiting { figures } => figure_line("at this worker's next start", &figures),
        service::Note::FiguresRefused { problem } => format!(
            "the engine's figures changed; not taken live: {}; they apply at this worker's next start\n",
            String::from_utf8_lossy(&problem)
        ),
        service::Note::Cancelling { run, attempt } => {
            format!("{binary} worker: run {run} attempt {attempt} cancelled by the engine\n")
        }
        service::Note::Restarting { keep } => format!(
            "{binary} worker: the engine said it restarts: runs kept up to {} ms after the link drops\n",
            keep.as_millis()
        ),
        service::Note::Scratch { path, error } => {
            use std::fmt::Write as _;
            let mut line = format!("{binary} worker: scratch operation failed: ");
            escape_detail(&mut line, &path);
            writeln!(line, ": {error:?}").expect("format scratch error");
            line
        }
        service::Note::Unswept { path, error } => {
            use std::fmt::Write as _;
            let mut line = format!("{binary} worker: trash entry not removed: ");
            escape_detail(&mut line, &path);
            writeln!(line, ": {error:?}").expect("format trash error");
            line
        }
        service::Note::ResultsIgnored { owner, tag, reason } => {
            run_detail_line(format!("{binary} worker: owner {owner} repository {tag} check results ignored: "), &reason)
        }
        service::Note::StopBoundPassed { abandoned } => {
            format!("{binary} worker: stop bound passed; abandoned {abandoned} turns and answers\n")
        }
        service::Note::AgentSignalled { run, attempt, signal, from } => {
            signalled_line(binary, run, attempt, signal, from)
        }
        service::Note::AgentNoRoom { run, attempt } => format!(
            "{binary} worker: run {run} attempt {attempt}: its agent could not start: the user's locked-memory limit, \
             ulimit -l, is full; the run tries again. Raise memlock in /etc/security/limits.conf, or LimitMEMLOCK= for a systemd service\n"
        ),
        service::Note::AgentStopped { run, attempt, failure, no_progress_ms } => {
            let failure = jig_domain_host::Failure::Agent(failure);
            let prefix = format!("{binary} worker: run {run} attempt {attempt} agent stopped {failure:?}");
            match no_progress_ms {
                Some(ms) => format!("{prefix}: no progress for {ms} ms\n"),
                None => format!("{prefix}\n"),
            }
        }
        service::Note::Unprepared { run, attempt, failure, detail } => {
            run_detail_line(format!("{binary} worker: run {run} attempt {attempt} failed {failure:?}: "), &detail)
        }
        service::Note::CopyFailed { run, attempt, detail } => {
            run_detail_line(format!("{binary} worker: run {run} attempt {attempt} copy failed, cloned: "), &detail)
        }
        service::Note::WorkerJob { run, attempt, kind, verb, ending, why } => {
            let verb = verb.escape_ascii();
            let prefix = format!("{binary} worker: run {run} attempt {attempt} job {kind} {verb} ");
            let (class, _) = worker_job_ending(&ending);
            run_detail_line(format!("{prefix}{class}: "), &why)
        }
        service::Note::PreMerge { run, attempt, prepare, text, stderr } => {
            let job = if prepare { "1 prepare" } else { "3 merge pre-merge" };
            let prefix = format!("{binary} worker: run {run} attempt {attempt} job {job}: ");
            let mut line = run_detail_line(prefix, &text);
            if !stderr.is_empty() {
                line.push_str(&run_detail_line("  stderr: ".into(), &stderr));
            }
            line
        }
        service::Note::JobTimeCut { run, attempt, kind, verb, line } => {
            let verb = verb.escape_ascii();
            let line = String::from_utf8_lossy(&line);
            format!("{binary} worker: run {run} attempt {attempt} job {kind} {verb}: {line}\n")
        }
        service::Note::Linked { worker, address } => {
            format!("linked {} {address}\n", String::from_utf8_lossy(&worker))
        }
        service::Note::Lost { worker, address, why } => {
            format!("lost {} {address} {}\n", String::from_utf8_lossy(&worker), worker_loss(why))
        }
        service::Note::CannotSendWhole { wire, version } => format!(
            "{binary} worker: the engine speaks {wire} {version}, below what this worker sends whole: restart the engine first\n"
        ),
        service::Note::OpeningRefused { reason, text } => format!(
            "{binary} worker: the engine refused the opening: {}: {}\n",
            opening_reason(reason),
            String::from_utf8_lossy(&text)
        ),
        service::Note::Refused { worker, address, reason } => {
            let reason = refusal(reason);
            format!("refused {} {address} {reason}\n", String::from_utf8_lossy(&worker))
        }
    }
}
/// One escaped update line, with the timings in update order (temper/docs/design/domain/worker/bases.md, 6).
fn warm_line(binary: &str, note: &temper_worker_domain::warm::Note) -> String {
    use std::fmt::Write as _;
    use temper_worker_domain::warm::{self, Outcome};

    let mut line = format!("{binary} worker: base {} ", note.base.raw());
    escape_detail(&mut line, &note.remote);
    line.push_str(": ");
    if let Some(from) = note.from {
        line.push_str(&commit_id(from));
    } else {
        line.push_str("none");
    }
    write!(line, " -> {}", commit_id(note.to)).expect("format head");
    for (steps, hook) in [(&note.before, note.hook), (&note.after, None)] {
        for took in steps {
            line.push_str("; ");
            escape_detail(&mut line, warm::step_name(took.step));
            write!(line, " {} ms", took.time.as_millis()).expect("format step time");
        }
        if let Some(time) = hook {
            write!(line, "; hook {} ms", time.as_millis()).expect("format hook time");
        }
    }
    if let Some(cut) = note.cut {
        write!(line, "; hook asks {} s, past the project's ceiling: runs at {} s", cut.asked, cut.ceiling)
            .expect("format hook ceiling");
    }
    match &note.outcome {
        Outcome::Warmed => line.push_str("; warmed\n"),
        Outcome::NoHook => line.push_str("; no hook\n"),
        Outcome::Failed { detail } => {
            line.push_str("; failed: ");
            escape_detail(&mut line, detail.get(..detail.len().min(4096)).expect("bounded update detail"));
            line.push('\n');
        }
    }
    line
}

fn copies_by_bytes_line(binary: &str, why: &[u8]) -> String {
    let mut line = format!("{binary} worker: copies by bytes: ");
    for character in String::from_utf8_lossy(why).chars() {
        if character.is_control() {
            line.extend(character.escape_debug());
        } else {
            line.push(character);
        }
    }
    line.push('\n');
    line
}

fn reach_line(run: u64, attempt: u64, reach: service::SpawnReach) -> String {
    use skein_io::kernel::Rights;
    use std::fmt::Write as _;

    let mut line = format!("run {run} attempt {attempt}: ");
    match reach {
        service::SpawnReach::Unconfined => line.push_str("unconfined"),
        service::SpawnReach::Confined { paths } => {
            line.push_str("confined: ");
            for (index, path) in paths.iter().enumerate() {
                if index > 0 {
                    line.push_str(", ");
                }
                escape_detail(&mut line, &path.path);
                let rights = match path.rights {
                    Rights::FULL => "full",
                    Rights::FULL_BUT_EXECUTE => "full except execute",
                    Rights::READ => "read",
                    Rights::READ_EXECUTE => "read, execute",
                    Rights::READ_WRITE_FILE => "read, write file",
                    Rights(bits) => {
                        write!(line, " (rights {bits:#06x})").expect("format rights");
                        continue;
                    }
                };
                write!(line, " ({rights})").expect("format rights");
            }
        }
    }
    line.push('\n');
    line
}

#[must_use]
pub fn ending_with_binary(
    binary: &str,
    end: Option<&service::End>,
    failed: bool,
    _directories: &Directories,
    _store: &[u8],
) -> (String, u8) {
    let lines = match end {
        Some(service::End::Stopped(service::Stop::Start(found))) => {
            use temper_service_core::startup::problems::{Problems, SharedWhat};
            temper_service_shell::problems(
                binary,
                &Problems::<SharedWhat>::jig(found.clone(), &jig_protocol_config::Path::root()),
            )
        }
        None | Some(service::End::Drained | service::End::Aborted) => String::new(),
    };
    (lines, u8::from(failed || end != Some(&service::End::Drained)))
}
fn worker_job_ending(ending: &temper_worker_service::WorkerJobEnding) -> (String, &[u8]) {
    use jig_domain_host::{JobInvalid, JobRefusal};
    use temper_worker_service::WorkerJobEnding;
    match ending {
        WorkerJobEnding::Failed { failure, detail } => (format!("failed {failure:?}"), detail),
        WorkerJobEnding::Refused(JobRefusal::Invalid(JobInvalid::Start { why })) => {
            (String::from("refused Invalid(Start)"), why)
        }
        WorkerJobEnding::Refused(JobRefusal::Untranslated(words)) => (String::from("refused"), words),
        WorkerJobEnding::Refused(
            reason @ (JobRefusal::Busy
            | JobRefusal::Invalid(
                JobInvalid::Kind | JobInvalid::Spec | JobInvalid::Deadline | JobInvalid::Grants,
            )),
        ) => (format!("refused {reason:?}"), b""),
    }
}

// One bounded line per part (temper/docs/design/protocol/configuration/figures.md, 3.2).
fn figure_line(part: &str, figures: &[jig_protocol_worker_wire::Limit]) -> String {
    use std::fmt::Write as _;
    const SHOWN: usize = 8;
    let mut line = format!("the engine's figures changed; {part}: ");
    for (index, figure) in figures.iter().take(SHOWN).enumerate() {
        if index != 0 {
            line.push_str(", ");
        }
        escape_detail(&mut line, &figure.name);
        write!(line, " {}", figure.value).expect("format figure");
    }
    if figures.len() > SHOWN {
        write!(line, ", and {} more", figures.len() - SHOWN).expect("format remaining figures");
    }
    line.push('\n');
    line
}

fn run_detail_line(mut line: String, detail: &[u8]) -> String {
    let from = detail.len().saturating_sub(4096);
    escape_detail(&mut line, detail.get(from..).expect("bounded diagnostic tail"));
    line.push('\n');
    line
}

fn escape_detail(line: &mut String, detail: &[u8]) {
    use std::fmt::Write as _;
    for byte in detail {
        for escaped in core::ascii::escape_default(*byte) {
            line.write_char(char::from(escaped)).expect("format escaped diagnostic");
        }
    }
}

/// Full ids use git's SHA-1 padding rule (protocol/git.md, section 3).
fn commit_id(commit: temper_worker_domain::checkout::git::Commit) -> String {
    use std::fmt::Write as _;
    let raw = commit.raw();
    let length = if raw[20..].iter().all(|byte| *byte == 0) { 20 } else { 32 };
    let mut text = String::new();
    for byte in &raw[..length] {
        write!(text, "{byte:02x}").expect("format commit id");
    }
    text
}
fn opening_reason(code: u16) -> String {
    match code {
        1 => "version".into(),
        2 => "limits".into(),
        3 => "framing".into(),
        code => refusal(temper_worker_service::Refusal::Peer(code)),
    }
}

fn loss_refusal(code: u16) -> String {
    refusal(match code {
        2 => temper_worker_service::Refusal::Terms,
        3 => temper_worker_service::Refusal::Malformed,
        code => temper_worker_service::Refusal::Peer(code),
    })
}
fn worker_loss(why: temper_worker_service::WorkerLoss) -> String {
    use temper_worker_service::{WorkerClosed as Closed, WorkerLoss as Loss};
    match why {
        Loss::Closed(Closed::Stream) => "stream".into(),
        Loss::Closed(Closed::Truncated) => "truncated".into(),
        Loss::Closed(Closed::Framing) => "framing".into(),
        Loss::Closed(Closed::Owner) => "owner".into(),
        Loss::Closed(Closed::RefusedHere(reason)) => format!("refused {}", loss_refusal(reason)),
        Loss::Closed(Closed::RefusedPeer(reason)) => format!("refused-by-peer {}", loss_refusal(reason)),
        Loss::Silence => "silence".into(),
        Loss::Stall => "stall".into(),
        Loss::Handshake => "handshake".into(),
        Loss::Full => "full".into(),
        Loss::Busy => "busy".into(),
        Loss::Fault => "fault".into(),
        Loss::Unreachable => "unreachable".into(),
    }
}

fn refusal(reason: temper_worker_service::Refusal) -> String {
    use temper_worker_service::WorkerRefusalReason as Reason;
    match reason {
        temper_worker_service::Refusal::Terms => "terms".into(),
        temper_worker_service::Refusal::Malformed => "malformed".into(),
        temper_worker_service::Refusal::Peer(code) => match Reason::from_code(code) {
            Some(Reason::Unauthorized) => "unauthorized".into(),
            Some(Reason::Wires) => "wires".into(),
            Some(Reason::Busy) => "busy".into(),
            Some(Reason::Replaced) => "replaced".into(),
            Some(Reason::NotAdmitted) => "not-admitted".into(),
            Some(Reason::Stopping) => "stopping".into(),
            Some(Reason::Starting) => "starting".into(),
            None => format!("code-{code}"),
        },
    }
}

#[cfg(test)]
#[path = "worker_lines_tests.rs"]
mod tests;

fn pause_line(binary: &str, state: jig_domain_link::PauseState, drain: skein_lib::Duration) -> String {
    let words = match state {
        jig_domain_link::PauseState::Taking => "taking work again, as the engine asked".to_owned(),
        jig_domain_link::PauseState::Paused => "paused: no new run or job, as the engine asked".to_owned(),
        jig_domain_link::PauseState::Draining => format!(
            "draining: each run stops at its turn's end, the rest cut in {} s, as the engine asked",
            drain.as_nanos() / 1_000_000_000
        ),
        jig_domain_link::PauseState::Drained => "drained: no run or job left; a stop now loses nothing".to_owned(),
    };
    format!("{binary} worker: {words}\n")
}

fn signalled_line(binary: &str, run: u64, attempt: u64, signal: &str, from: Option<u32>) -> String {
    let sender = match from {
        Some(pid) => format!("pid {pid}"),
        None => "an unknown sender".into(),
    };
    format!(
        "{binary} worker: run {run} attempt {attempt}: its agent heard {signal} from {sender}; its stop is the worker's\n"
    )
}
