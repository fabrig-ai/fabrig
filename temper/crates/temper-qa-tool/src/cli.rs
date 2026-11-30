//! The table and command boundary (testing/tools.md, 4; qa/README.md, 2).
use crate::{
    CaseInput, Home, Refusal,
    faces::{
        ArchiveFace, ClockFace, DriveFace, FilesFace, GitFace, Processes, RealArchive, RealClock, RealDrive, RealFiles,
        RealGit, RealProcesses, ResolveMode,
    },
    place::{PassPlace, RecipeInput},
    refused,
};
use skein_shell::{Argument, Command, Front, Reach, Set, Table, Variable, Way};
use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(crate) type Environment = [(Box<[u8]>, Box<[u8]>)];

pub const HOME: Variable = Variable {
    name: "TEMPER_INTERNAL_QA_HOME",
    set: Set::Internal,
    form: "DIR",
    line: "The deployment's QA home, holding qa.json and ledger.json.",
    absent: "Required by every command but the front's.",
    notes: "",
    way: Way::Reads,
};
pub const SESSION: Variable = Variable {
    name: "TEMPER_INTERNAL_QA_SESSION",
    set: Set::Internal,
    form: "N",
    line: "The running triage or pass session the agent's commands record for.",
    absent: "Triage and pass commands are refused.",
    notes: "Set by the loop for the agent it starts.",
    way: Way::Reads,
};
pub const AREA: Variable = Variable {
    name: "TEMPER_INTERNAL_QA_AREA",
    set: Set::Internal,
    form: "AREA",
    line: "The area under which the deployment starts a request's goal.",
    absent: "Set by the loop from request.area, or owner when absent.",
    notes: "Given to request.command and request.state; never read by the tool.",
    way: Way::Sets,
};
const KEEP: Command = Command {
    reach: Reach::Words(&["build", "keep"]),
    set: Set::Internal,
    forms: &["COMMIT DIR"],
    line: "Every executable must print that commit as its version, the files are moved into the builds directory under the commit, a manifest names the commit and each file's checksum, and the ledger records the build.",
    arguments: &[
        Argument { shown: "COMMIT", line: "The landed tip, 40 or 64 lowercase hexadecimal digits." },
        Argument { shown: "DIR", line: "The staged build, on the builds directory's filesystem." },
    ],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "",
};
const NONE: Command = Command {
    reach: Reach::Words(&["triage", "none"]),
    set: Set::Internal,
    forms: &["WHY"],
    line: "Answer no QA for the session's landing, with a line saying why.",
    arguments: &[Argument { shown: "WHY", line: "One nonempty argument saying why no QA is needed." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "",
};
const CASE: Command = Command {
    reach: Reach::Words(&["triage", "case"]),
    set: Set::Internal,
    forms: &["FILE"],
    line: "Queue a checked case, or join the queued case for its surface and page.",
    arguments: &[Argument { shown: "FILE", line: "A case JSON file, or - to read stdin." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "",
};
const OUTCOME: Command = Command {
    reach: Reach::Words(&["pass", "outcome"]),
    set: Set::Internal,
    forms: &["CASE RESULT NOTES [--finding N]..."],
    line: "Record a case's outcome at once; the session's last outcome is the one its end reads.",
    arguments: &[
        Argument { shown: "CASE", line: "A case assigned to the session's pass." },
        Argument { shown: "RESULT", line: "passed, failed or blocked." },
        Argument { shown: "NOTES", line: "One argument, nonempty for blocked, saying why." },
        Argument {
            shown: "[--finding N]...",
            line: "A finding of this case; repeat for each finding. A failed case names at least one.",
        },
    ],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "",
};
const FINDING: Command = Command {
    reach: Reach::Words(&["pass", "finding"]),
    set: Set::Internal,
    forms: &["FILE"],
    line: "Record a finding, copying its evidence and linking it to a matching open finding.",
    arguments: &[Argument { shown: "FILE", line: "A finding JSON file, or - to read stdin." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "Evidence: at most 16 regular files, each at most 16 MiB, with distinct file names. An absent area takes the surface's configured area, else owner.",
};
const CHECK: Command = Command {
    reach: Reach::Words(&["pass", "check"]),
    set: Set::Internal,
    forms: &["FINDING RESULT NOTES"],
    line: "Check an open finding of the pass in a resumed session.",
    arguments: &[
        Argument { shown: "FINDING", line: "An open finding of the session's pass." },
        Argument { shown: "RESULT", line: "holds or gone." },
        Argument { shown: "NOTES", line: "One argument with the check's notes, possibly empty." },
    ],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "",
};
const NOTE: Command = Command {
    reach: Reach::Words(&["pass", "note"]),
    set: Set::Internal,
    forms: &["WORDS"],
    line: "Record what the pass noticed off the green path.",
    arguments: &[Argument { shown: "WORDS", line: "One nonempty argument." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "",
};
const TRIAGE_GAP: Command = drive_command(
    &["triage", "gap"],
    &["KIND WHY"],
    "Record what keeps QA from judging the landing; file it without a goal.",
    &[
        Argument { shown: "KIND", line: "ctl, fake or qa." },
        Argument {
            shown: "WHY",
            line: "One nonempty argument saying what a person would do or see and what is missing.",
        },
    ],
    "A gap may accompany cases; otherwise it answers the landing as gap.",
);
const PASS_GAP: Command = drive_command(
    &["pass", "gap"],
    &["CASE KIND WHY"],
    "Record why no line or setup reaches a case's state, and take it out of the queue.",
    &[
        Argument { shown: "CASE", line: "A case assigned to the session's pass." },
        Argument { shown: "KIND", line: "ctl, fake or qa." },
        Argument { shown: "WHY", line: "One nonempty argument saying what is missing." },
    ],
    "Filed without a goal. A landing with QA-gap: N queues the case again.",
);
const GAPS: Command = Command {
    reach: Reach::Words(&["gaps"]),
    set: Set::Internal,
    forms: &["[--open]"],
    line: "List gaps newest first, with --open omitting closed gaps; each line at most 200 bytes.",
    arguments: &[Argument { shown: "[--open]", line: "Only gaps not closed, including filed ones." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "",
};
const RUN: Command = Command {
    reach: Reach::Words(&["run"]),
    set: Set::Internal,
    forms: &[""],
    line: "Watch main and triage its landings, one service per QA home.",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "Holds run.lock for its life; reads qa.json once at start.",
};
const WAKE: Command = Command {
    reach: Reach::Words(&["wake"]),
    set: Set::Internal,
    forms: &[""],
    line: "Wake the QA loop after moving main's ref.",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "Connects to run.sock and closes; no running loop is no error.",
};
const SHOW: Command = Command {
    reach: Reach::Words(&["show"]),
    set: Set::Internal,
    forms: &[""],
    line: "Print the ledger's landings, cases, builds, sessions, passes, findings and notes, oldest first.",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "",
};
const TUNE: Command = Command {
    reach: Reach::Words(&["tune"]),
    set: Set::Internal,
    forms: &[""],
    line: "Print figures and suggestions for tuning bounds and places, without recording anything.",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "Session times and tokens, waits for builds, and waits for places in the last 7 days. See testing/qa/ledger.md, 6.",
};
const LINES: Command = Command {
    reach: Reach::Words(&["lines"]),
    set: Set::Internal,
    forms: &[""],
    line: "Print the ledger's lines, oldest first.",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "",
};
const REPORT: Command = Command {
    reach: Reach::Words(&["report"]),
    set: Set::Internal,
    forms: &["PASS"],
    line: "Print a pass's JSON report from the ledger.",
    arguments: &[Argument { shown: "PASS", line: "The pass number." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME],
    notes: "",
};
const OPEN: Command = drive_command(
    &["pass", "open"],
    &["[--ctl]"],
    "Start a holder for the restored setup and print the drive session's start.",
    &[],
    "Requires setup and no live holder. Exit 0: ready; 3: store refused; 4: box failed or start exceeded 300 seconds; 1: refused.",
);
const LINE: Command = drive_command(
    &["pass", "line"],
    &["LINE"],
    "Give the open drive session one line and print its answer.",
    &[Argument { shown: "LINE", line: "One drive line, as one argument." }],
    "Prints the answer unchanged. Exit 0: ok; 5: failed line; 4: the session ended with the box's failure; 1: no holder.",
);
const CLOSE: Command = drive_command(
    &["pass", "close"],
    &[""],
    "End the drive session and print its kept lines.",
    &[],
    "Waits for the holder's exit; prints the session's end and kept lines: followed by the place's box/session/lines or deployment/session/lines, by kind. Exit 0: clean stop; 4: box failed; 1: no holder.",
);
const HOLD: Command = drive_command(
    &["pass", "hold"],
    &["[--ctl]"],
    "Hold the drive session on the place's socket until closed or the pass session ends.",
    &[],
    "Owns drive.lock for its life and drive.sock at mode 0600. Watches the ledger every five seconds. Gives end, then kills only the drive session's process group past 70 seconds.",
);
const fn drive_command(
    words: &'static [&'static str],
    forms: &'static [&'static str],
    line: &'static str,
    arguments: &'static [Argument],
    notes: &'static str,
) -> Command {
    Command {
        reach: Reach::Words(words),
        set: Set::Internal,
        forms,
        line,
        arguments,
        settings: &[],
        switches: &[],
        variables: &[&HOME, &SESSION],
        notes,
    }
}
const SETUP: Command = Command {
    reach: Reach::Words(&["pass", "setup"]),
    set: Set::Internal,
    forms: &["NAME"],
    line: "Restore a pass setup at its place, or make it again from the nearest restoring copy.",
    arguments: &[Argument { shown: "NAME", line: "fresh, or a recipe of the pass's setups." }],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "The drive session must be closed. Walks use the place's build with --strict. A copy refused by its store or at startup is made again from the next ancestor up. Exit 4: the box failed; 5: stopped at a recipe line; 1: refused. Cache stays across restores.",
};
const RECIPE: Command = Command {
    reach: Reach::Words(&["pass", "recipe"]),
    set: Set::Internal,
    forms: &["NAME FILE"],
    line: "Write a recipe in the pass's setups and prove it by walking from its parent.",
    arguments: &[
        Argument {
            shown: "NAME",
            line: "A recipe name not among the build's setups; a pass-added recipe may be replaced.",
        },
        Argument {
            shown: "FILE",
            line: "A JSON object with after, lines, readme and optional scripts; - reads stdin.",
        },
    ],
    settings: &[],
    switches: &[],
    variables: &[&HOME, &SESSION],
    notes: "The drive session must be closed. A failed proof removes the recipe. Exits are pass setup's.",
};
pub const TABLE: Table = Table {
    binary: "temper-qa",
    line: "QA after landing: main's landings triaged into cases, and passes run on builds kept for them.",
    version: "",
    commit: "",
    commands: &[
        RUN, WAKE, KEEP, NONE, CASE, TRIAGE_GAP, PASS_GAP, GAPS, SETUP, RECIPE, OPEN, LINE, CLOSE, HOLD, OUTCOME,
        FINDING, CHECK, NOTE, SHOW, LINES, REPORT, TUNE,
    ],
    settings: &[],
    variables: &[&HOME, &SESSION, &AREA],
    more: "temper-qa COMMAND --help prints a command; read temper/docs/design/testing/qa/README.md.",
};

/// The command entry's answer before it takes any effect (temper/docs/design/testing/qa/README.md, 6).
#[derive(Debug, PartialEq, Eq)]
pub enum Admission<'a> {
    /// A page on stdout (0) or a refusal on stderr (2).
    Answer { code: u8, stdout: String, stderr: String },
    /// A command and the captured arguments it accepts.
    Run { command: Command, arguments: &'a [Box<[u8]>] },
}

/// Answer the front or check the command's arguments, without opening a home.
#[must_use]
pub fn admit<'a>(version: &'static str, commit: &'static str, arguments: &'a [Box<[u8]>]) -> Admission<'a> {
    let stderr = match (Table { version, commit, ..TABLE }).front(arguments) {
        Front::Print(stdout) => return Admission::Answer { code: 0, stdout, stderr: String::new() },
        Front::Refuse(text) => text,
        Front::Run { command, rest } => {
            // The front borrows its suffix through the table's lifetime; borrow it from the capture instead.
            let rest = &arguments[arguments.len() - rest.len()..];
            match argument(command, rest) {
                Ok(arguments) => return Admission::Run { command: *command, arguments },
                Err(why) => TABLE.refusal(command, &why),
            }
        }
    };
    Admission::Answer { code: 2, stdout: String::new(), stderr }
}

/// The six faces supplied to one command invocation.
pub struct CommandFaces<G, P, C, F, D, A> {
    pub git: G,
    pub processes: P,
    pub clock: C,
    pub files: F,
    pub drive: D,
    pub archive: A,
}

/// Answer the command table first, then run an admitted command over its faces.
#[expect(
    clippy::too_many_arguments,
    reason = "the entry takes its identity, capture, faces and all three streams explicitly"
)]
pub fn answer(
    faces: CommandFaces<impl GitFace, impl Processes, impl ClockFace, impl FilesFace, impl DriveFace, impl ArchiveFace>,
    version: &'static str,
    commit: &'static str,
    arguments: &[Box<[u8]>],
    environment: &Environment,
    stdin: &mut impl Read,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> u8 {
    let result = match admit(version, commit, arguments) {
        Admission::Answer { code, stdout: page, stderr: refusal } => {
            write_reply(stdout, page.as_bytes());
            write_reply(stderr, refusal.as_bytes());
            return code;
        }
        Admission::Run { command, arguments } => execute(faces, &command, arguments, environment, stdin, stdout),
    };
    match result {
        Ok((code, text)) => {
            write_reply(stdout, text.as_bytes());
            code
        }
        Err(why) => {
            write_reply(stderr, format!("temper-qa: {why}\n").as_bytes());
            1
        }
    }
}

fn write_reply(output: &mut impl Write, bytes: &[u8]) {
    // Like print!/eprint!, a failed write of the command's reply is not a command refusal.
    if !bytes.is_empty() {
        output.write_all(bytes).expect("write the QA command's reply");
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the binary's capture: temper-qa's arguments and environment, once (skein/docs/foundation/cli.md, 6)"
)]
pub fn main(version: &'static str, commit: &'static str) -> ExitCode {
    let arguments = skein_shell::arguments();
    let environment = skein_shell::environment();
    let faces = CommandFaces {
        git: RealGit { directory: PathBuf::new(), environment: environment.to_vec() },
        processes: RealProcesses::new(environment.to_vec()),
        clock: RealClock::default(),
        files: RealFiles,
        drive: RealDrive { environment: environment.to_vec() },
        archive: RealArchive { environment: environment.to_vec() },
    };
    ExitCode::from(answer(
        faces,
        version,
        commit,
        &arguments,
        &environment,
        &mut io::stdin(),
        &mut io::stdout(),
        &mut io::stderr(),
    ))
}
fn argument<'a>(command: &Command, rest: &'a [Box<[u8]>]) -> Result<&'a [Box<[u8]>], String> {
    if command == &TRIAGE_GAP || command == &PASS_GAP {
        return gap_arguments(command, rest);
    }
    if command == &GAPS {
        return match rest {
            [] => Ok(rest),
            [flag] if flag.as_ref() == b"--open" => Ok(rest),
            _ => Err("expected [--open]".into()),
        };
    }
    if command == &KEEP {
        return match rest {
            [commit, directory] if !commit.starts_with(b"--") && !directory.starts_with(b"--") => Ok(rest),
            [] => Err("COMMIT and DIR are not given".into()),
            [_] => Err("DIR is not given".into()),
            _ => Err("expected COMMIT and DIR".into()),
        };
    }
    if command == &SETUP {
        return match rest {
            [name] if !name.starts_with(b"--") => Ok(rest),
            [] => Err("NAME is not given".into()),
            _ => Err("expected NAME".into()),
        };
    }
    if command == &RECIPE {
        return match rest {
            [name, file] if !name.starts_with(b"--") && !file.starts_with(b"--") => Ok(rest),
            [] => Err("NAME and FILE are not given".into()),
            [_] => Err("FILE is not given".into()),
            _ => Err("expected NAME and FILE".into()),
        };
    }
    if command == &OUTCOME || command == &CHECK {
        let [number, result, notes, tail @ ..] = rest else {
            return Err(format!("expected {} RESULT NOTES", if command == &OUTCOME { "CASE" } else { "FINDING" }));
        };
        if !is_number(number) {
            return Err(format!("expected a {} number", if command == &OUTCOME { "case" } else { "finding" }));
        }
        if std::str::from_utf8(result).is_err() || std::str::from_utf8(notes).is_err() {
            return Err("RESULT and NOTES must be UTF-8".into());
        }
        if command == &CHECK && !tail.is_empty() {
            return Err("expected FINDING RESULT NOTES".into());
        }
        let mut tail = tail;
        while !tail.is_empty() {
            let [flag, number, rest @ ..] = tail else { return Err("expected --finding N".into()) };
            if flag.as_ref() != b"--finding" || !is_number(number) {
                return Err("expected --finding N".into());
            }
            tail = rest;
        }
        return Ok(rest);
    }
    if command == &REPORT {
        return match rest {
            [value]
                if std::str::from_utf8(value)
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .is_some_and(|number| number > 0) =>
            {
                Ok(rest)
            }
            [] => Err("PASS is not given".into()),
            _ => Err("expected a pass number".into()),
        };
    }
    if command == &OPEN || command == &HOLD {
        return match rest {
            [] => Ok(rest),
            [flag] if flag.as_ref() == b"--ctl" => Ok(rest),
            _ => Err("expected [--ctl]".into()),
        };
    }
    if command == &NONE || command == &CASE || command == &FINDING || command == &NOTE || command == &LINE {
        let name = if command == &NONE {
            "WHY"
        } else if command == &LINE {
            "LINE"
        } else if command == &NOTE {
            "WORDS"
        } else {
            "FILE"
        };
        match rest {
            [value] if !value.starts_with(b"--") => Ok(rest),
            [] => Err(format!("{name} is not given")),
            _ => Err("expected one argument".into()),
        }
    } else if rest.is_empty() {
        Ok(rest)
    } else {
        Err("no arguments are taken".into())
    }
}
fn drive_command_run(
    command: &Command,
    arguments: &[Box<[u8]>],
    environment: &Environment,
    files: &mut impl FilesFace,
    processes: &mut impl Processes,
    clock: &mut impl ClockFace,
) -> Result<crate::hold::Reply, Refusal> {
    let value = SESSION
        .value(environment)
        .ok_or_else(|| refused("TEMPER_INTERNAL_QA_SESSION is not set: pass commands run in a pass session"))?;
    let session = std::str::from_utf8(value)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| refused("TEMPER_INTERNAL_QA_SESSION is not a session number"))?;
    let directory = HOME.value(environment).ok_or_else(|| refused("TEMPER_INTERNAL_QA_HOME is not set"))?;
    let home = Home::open(Path::new(OsStr::from_bytes(directory)), files)?;
    let drive = crate::hold::Drive::for_session(&home, session, files, clock)?
        .with_ctl(arguments.iter().any(|argument| argument.as_ref() == b"--ctl"));
    if command == &OPEN {
        return drive.open(environment, files, processes, clock);
    }
    if command == &CLOSE {
        return drive.close(files, clock);
    }
    if command == &LINE {
        let line = std::str::from_utf8(arguments.first().expect("line argument"))
            .map_err(|_| refused("a drive line must be UTF-8"))?;
        return drive.line(line, files, clock);
    }
    crate::hold::Holder::start(drive, environment, crate::hold::WATCH, std::process::id(), files, processes, clock)?
        .serve()?;
    Ok(crate::hold::Reply { status: 0, text: String::new() })
}
fn execute(
    mut faces: CommandFaces<
        impl GitFace,
        impl Processes,
        impl ClockFace,
        impl FilesFace,
        impl DriveFace,
        impl ArchiveFace,
    >,
    command: &Command,
    arguments: &[Box<[u8]>],
    environment: &Environment,
    stdin: &mut impl Read,
    stdout: &mut impl Write,
) -> Result<(u8, String), Refusal> {
    if [&OPEN, &LINE, &CLOSE, &HOLD].contains(&command) {
        return drive_command_run(
            command,
            arguments,
            environment,
            &mut faces.files,
            &mut faces.processes,
            &mut faces.clock,
        )
        .map(|reply| (reply.status, reply.text));
    }
    if command != &SETUP && command != &RECIPE {
        return run(faces, command, arguments, environment, stdin).map(|text| (0, text));
    }
    let session = read_session(environment, "pass")?;
    let directory = HOME.value(environment).ok_or_else(|| refused("TEMPER_INTERNAL_QA_HOME is not set"))?;
    let home = Home::open(Path::new(OsStr::from_bytes(directory)), &mut faces.files)?;
    let mut place = PassPlace::for_session(&home, session, faces.drive, faces.archive, faces.files, faces.processes)?;
    let name = std::str::from_utf8(arguments.first().expect("checked name"))
        .map_err(|_| refused("recipe name must be UTF-8"))?;
    let code = if command == &SETUP {
        place.setup(name, stdout)?
    } else {
        let file = arguments.get(1).expect("checked file");
        let bytes = read_argument(file, &mut place.files, stdin).map_err(|why| {
            let label = if file.as_ref() == b"-" { "stdin".into() } else { String::from_utf8_lossy(file) };
            refused(format!("recipe {name}: {label}: {why}"))
        })?;
        let input = RecipeInput::decode(&bytes)?;
        faces.git.set_directory(&home.configuration.git.directory);
        let directory = crate::catalogue::at_commit(&mut faces.git, &place.pass.build)?;
        let names = faces
            .git
            .entries(&place.pass.build, directory)?
            .into_iter()
            .filter(|entry| entry.directory)
            .map(|entry| entry.name)
            .collect::<Vec<_>>();
        place.recipe(name, &input, &names, stdout)?
    };
    Ok((code, String::new()))
}
fn record(
    home: &Home,
    session: u64,
    command: &Command,
    arguments: &[Box<[u8]>],
    files: &mut impl FilesFace,
    clock: &impl ClockFace,
) -> Result<String, Refusal> {
    home.transact(files, |ledger, _| {
        ledger.pass_command_session(session)?;
        let now = clock.now().wall;
        if command == &NOTE {
            let words = std::str::from_utf8(arguments.first().expect("note words"))
                .map_err(|_| refused("note words must be UTF-8"))?;
            return ledger.record_note(session, words, now).map(|number| format!("note {number}\n"));
        }
        let [number, result, notes, tail @ ..] = arguments else { unreachable!("checked recording arguments") };
        let number = std::str::from_utf8(number).expect("checked number").parse().expect("checked number");
        let result = std::str::from_utf8(result).expect("checked result");
        let notes = std::str::from_utf8(notes).expect("checked notes");
        if command == &OUTCOME {
            let findings = tail
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| {
                    std::str::from_utf8(pair.get(1).expect("finding value"))
                        .expect("checked finding")
                        .parse()
                        .expect("checked finding")
                })
                .collect::<Vec<_>>();
            ledger.record_outcome(session, number, result, notes, &findings, now)?;
            return Ok(format!("case {number} {result}\n"));
        }
        ledger.record_check(session, number, result, notes, now)?;
        let check = ledger
            .findings
            .iter()
            .find(|finding| finding.number == number)
            .expect("checked finding")
            .checks
            .last()
            .expect("recorded check");
        Ok(if result == "holds" {
            format!("finding {number} holds\n")
        } else {
            format!("finding {number} gone at {}\n", check.commit.chars().take(12).collect::<String>())
        })
    })
}
fn is_number(value: &[u8]) -> bool {
    std::str::from_utf8(value).ok().and_then(|value| value.parse::<u64>().ok()).is_some()
}
fn run(
    faces: CommandFaces<impl GitFace, impl Processes, impl ClockFace, impl FilesFace, impl DriveFace, impl ArchiveFace>,
    command: &Command,
    arguments: &[Box<[u8]>],
    environment: &Environment,
    stdin: &mut impl Read,
) -> Result<String, Refusal> {
    let CommandFaces { mut git, mut processes, clock, mut files, .. } = faces;
    let pass =
        command == &OUTCOME || command == &FINDING || command == &CHECK || command == &NOTE || command == &PASS_GAP;
    let session = if command == &NONE || command == &CASE || command == &TRIAGE_GAP || pass {
        Some(read_session(environment, if pass { "pass" } else { "triage" })?)
    } else {
        None
    };
    let directory = HOME.value(environment).ok_or_else(|| refused("TEMPER_INTERNAL_QA_HOME is not set"))?;
    let directory = Path::new(OsStr::from_bytes(directory));
    if command == &WAKE {
        crate::events::poke(directory, &mut files)?;
        return Ok(String::new());
    }
    // Session commands run from another working directory, so the home placed
    // in their environment must not depend on this command's working directory.
    let absolute = if command == &RUN {
        Some(
            files
                .resolve(directory, ResolveMode::Canonical)
                .map_err(|why| refused(format!("{}: {why}", directory.display())))?,
        )
    } else {
        None
    };
    let home = Home::open(absolute.as_deref().unwrap_or(directory), &mut files)?;
    if command == &RUN {
        git.set_directory(&home.configuration.git.directory);
        crate::runner::Run::start(home, git, processes, clock, files, environment.to_vec())?.serve()?;
        return Ok(String::new());
    }
    if command == &REPORT {
        let number = std::str::from_utf8(arguments.first().expect("report argument"))
            .expect("checked UTF-8")
            .parse()
            .expect("checked pass number");
        return home.read(&mut files, |ledger| {
            serde_json::to_string_pretty(&ledger.report(number)?)
                .map(|text| format!("{text}\n"))
                .map_err(|why| refused(format!("report: {why}")))
        });
    }
    if command == &GAPS {
        return home.read(&mut files, |ledger| Ok(ledger.gaps_text(!arguments.is_empty())));
    }
    if command == &SHOW {
        return home.read(&mut files, |ledger| Ok(ledger.show()));
    }
    if command == &TUNE {
        let now = clock.now().wall;
        return home.read(&mut files, |ledger| Ok(ledger.tune(&home.configuration, now)));
    }
    if command == &LINES {
        return home.read(&mut files, |ledger| Ok(ledger.lines_text()));
    }
    if command == &KEEP {
        let [commit, directory] = arguments else { unreachable!("checked keep arguments") };
        let commit = std::str::from_utf8(commit)
            .map_err(|_| refused(format!("{} is no commit id", String::from_utf8_lossy(commit))))?;
        return crate::build::keep_with(
            &home,
            commit,
            Path::new(OsStr::from_bytes(directory)),
            environment,
            &mut files,
            &mut processes,
            &clock,
        );
    }
    let session = session.expect("session command");
    if command == &FINDING {
        return crate::recording::finding(
            &home,
            session,
            arguments.first().expect("finding file"),
            &mut files,
            &clock,
            stdin,
        );
    }
    if command == &TRIAGE_GAP || command == &PASS_GAP {
        return record_gap(&home, session, command, arguments, &mut files, &clock);
    }
    if pass {
        return record(&home, session, command, arguments, &mut files, &clock);
    }
    let argument = arguments.first().expect("triage argument").as_ref();
    home.transact(&mut files, |ledger, files| {
        ledger.command_session(session)?;
        if command == &NONE {
            let why = std::str::from_utf8(argument).map_err(|_| refused("no QA why must be UTF-8"))?;
            let landing = ledger.answer_none(session, why)?;
            return Ok(format!("landing {landing}: no QA\n"));
        }
        let file = String::from_utf8_lossy(argument);
        let bytes =
            read_argument(argument, files, stdin).map_err(|why| refused(format!("case refused: {file}: {why}")))?;
        let input = CaseInput::decode(&bytes, &file)?;
        let now = clock.now().wall;
        Ok(format!("{}\n", ledger.add_case(session, &input, now)?))
    })
}

fn read_session(environment: &Environment, kind: &str) -> Result<u64, Refusal> {
    let value = SESSION.value(environment).ok_or_else(|| {
        refused(format!("TEMPER_INTERNAL_QA_SESSION is not set: {kind} commands run in a {kind} session"))
    })?;
    std::str::from_utf8(value)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| refused("TEMPER_INTERNAL_QA_SESSION is not a session number"))
}

pub(crate) fn read_argument(file: &[u8], files: &mut impl FilesFace, stdin: &mut impl Read) -> io::Result<Vec<u8>> {
    if file == b"-" {
        let mut bytes = Vec::new();
        stdin.read_to_end(&mut bytes)?;
        Ok(bytes)
    } else {
        files.read(Path::new(OsStr::from_bytes(file)))
    }
}

fn gap_arguments<'a>(command: &Command, rest: &'a [Box<[u8]>]) -> Result<&'a [Box<[u8]>], String> {
    let words = if command == &PASS_GAP {
        let [case, words @ ..] = rest else { return Err("expected CASE KIND WHY".into()) };
        if !is_number(case) {
            return Err("expected a case number".into());
        }
        words
    } else {
        rest
    };
    match words {
        [kind, why] if std::str::from_utf8(kind).is_ok() && std::str::from_utf8(why).is_ok() => Ok(rest),
        _ => Err("expected KIND WHY as UTF-8 arguments".into()),
    }
}

fn record_gap(
    home: &Home,
    session: u64,
    command: &Command,
    arguments: &[Box<[u8]>],
    files: &mut impl FilesFace,
    clock: &impl ClockFace,
) -> Result<String, Refusal> {
    let (case, words) = if command == &PASS_GAP {
        let (case, words) = arguments.split_first().expect("checked case");
        (Some(std::str::from_utf8(case).expect("checked number").parse().expect("checked number")), words)
    } else {
        (None, arguments)
    };
    let [kind, why] = words else { unreachable!("checked gap arguments") };
    let kind = std::str::from_utf8(kind).expect("checked kind");
    let why = std::str::from_utf8(why).expect("checked why");
    let owner = home.configuration.gap_owner(kind);
    home.transact(files, |ledger, _| {
        let now = clock.now().wall;
        let number = if let Some(case) = case {
            ledger.pass_gap(session, case, kind, why, owner, now)?
        } else {
            ledger.triage_gap(session, kind, why, owner, now)?
        };
        Ok(format!("gap {number}\n"))
    })
}
