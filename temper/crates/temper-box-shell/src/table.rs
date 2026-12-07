//! The box's table (temper/docs/design/cli/README.md, 6).
use crate::{box_command, directories, fake};
use skein_shell::{Argument, Command, Reach, Set, Switch, Table};
use temper_engine_shell::commands::{FETCH, FORGE_CHILD, PREPARE, REMOVE, RUN, SIGN_IN, SOURCE};
use temper_shell::{environment, table::HELP};

pub const TABLE: Table = Table {
    binary: "temper-box",
    line: "temper on this machine, as one box.",
    // The identity is main's (temper/docs/design/cli/README.md, 3).
    version: "",
    commit: "",
    commands: &COMMANDS,
    settings: &[],
    variables: &[
        &temper_service_shell::WAIT_CHECK,
        &temper_service_shell::CUT_AT_LISTEN,
        &temper_engine_shell::forge_sign_in::NO_REGISTRATION,
        &super::fake_backends::FAKE_BOX_PORTS,
        &temper_shell::environment::INTERNAL_COMMIT,
        &temper_client_bundle::INTERNAL_BUNDLE,
        &environment::INTERNAL_DUMP_LLM,
        &temper_worker_shell::INTERNAL_WORKSPACE_REUSE,
        &super::scripted::LISTENER,
    ],
    more: "temper-box COMMAND --help prints one command; temper-box help pages lists the pages.",
};
const DIRECTORIES: Argument =
    Argument { shown: temper_shell::commands::DIRECTORIES.shown, line: temper_shell::commands::DIRECTORIES.line };
const FORGE: Argument =
    Argument { shown: temper_engine_shell::forge::FORGE.shown, line: temper_engine_shell::forge::FORGE.line };
const BUNDLE_SETTINGS: skein_shell::Settings = skein_shell::Settings {
    tool: "temper",
    about: "The fake backends' web client bundle.",
    table: &[
        skein_shell::Setting {
            name: "bundle",
            value: "BUNDLE",
            set: Set::Internal,
            twin: None,
            about: "The web client's bundle directory; a relative path is taken from the working directory.",
            fallback: skein_shell::Fallback::Text(""),
            notes: "Requires --fake-backends; absent, use the configured bundle.",
        },
        skein_shell::Setting {
            name: "scripts",
            value: "FILE",
            set: Set::Internal,
            twin: None,
            about: "A JSON script file; repeat to join in order, relative to the working directory.",
            fallback: skein_shell::Fallback::Text(""),
            notes: "Requires --fake-backends; replaces generated model scripts for this start.",
        },
    ],
};
const INTERNAL: Command = Command {
    reach: Reach::Words(&[]),
    set: Set::Internal,
    forms: &[],
    line: "",
    arguments: &[],
    settings: &[],
    switches: &[],
    variables: &[],
    notes: "",
};
const FAKE_GIT: Command = Command {
    reach: Reach::Words(&["fake", "git"]),
    forms: &["ARGS..."],
    line: "Run temper's fake git with git's arguments, as the demo's git does.",
    ..INTERNAL
};
const CONFINE: Switch = Switch {
    name: "confine",
    set: Set::Public,
    line: "Confine this invocation's runs on Linux.",
    notes: "Uses the worker's configured reach paths or the stock ones. Overrides reach.unconfined without changing the configuration file. macOS does not confine commands.",
};

pub(crate) const BOX: Command = Command {
    reach: Reach::Words(&[]),
    set: Set::Public,
    forms: &["[--config DIR] [--data DIR] [--cache DIR] [--echo none|steps] [--record] [--confine]"],
    line: "Run a deployment as one box: the setup steps of each forge it sets up, then temper-box serve, each a child process.",
    arguments: &[DIRECTORIES],
    settings: &[&directories::SETTINGS, &box_command::ECHO_SETTINGS, &BUNDLE_SETTINGS],
    switches: &[
        temper_engine_shell::commands::RECORD,
        CONFINE,
        Switch {
            name: "fake-backends",
            set: Set::Internal,
            line: "Run against temper's fake LLM provider, forge and OAuth issuer.",
            notes: "An isolated deployment under DATA/box/fake-backends, sharing the cache.",
        },
        Switch {
            name: "strict",
            set: Set::Internal,
            line: "Fail a model turn no script answers.",
            notes: "Requires --fake-backends.",
        },
        Switch {
            name: "front",
            set: Set::Internal,
            line: "Run as temper box's child, on its parent's pipes.",
            notes: "",
        },
    ],
    variables: &[
        &environment::PATH,
        &environment::TERM,
        &environment::LISTEN_FDS,
        &environment::SSL_CERT_FILE,
        &environment::XDG_RUNTIME_DIR,
        &environment::JOB,
    ],
    notes: "Without --front, the box runs with no TUI, in a terminal or not. With --front, its local link goes to fd 3, its lines to fd 4 and stdin's end stops it; it writes nothing on its terminal. Steps run in order, each restarted when it exits until it has exited too often within its window, when the box gives up, stops the others and exits 1; they stop in reverse order. Its stdout is its sign-in links, each line whole; its stderr, the block's other lines and errors, and what --echo chooses; the box and each step log under the data directory.",
};

const COMMANDS: [Command; 35] = [
    BOX,
    Command {
        reach: Reach::Words(&["init"]),
        set: Set::Public,
        forms: &["[DIRECTORIES]"],
        line: "Write a deployment that starts, with temper's default configuration, into the three directories.",
        arguments: &[DIRECTORIES],
        settings: &[&directories::SETTINGS],
        switches: &[Switch { name: "box", set: Set::Internal, line: "Also write the box's parts: the welcome, the owned Forgejo and the playground.", notes: "" }],
        variables: &[&environment::PATH],
        notes: "Init reserves loopback 8367 for clients and 8371 for webhooks, using kernel ports when taken. The file keeps those addresses, not LLM providers or the scripted model's port. `--box` prepares playground directories and its git launcher. At start the box chooses the scripted listener: 8370 when free, else the kernel's; forges choose their places at setup. Worker figures come from the engine; init writes no agent configuration.

To choose ports for another box, keep the first running and give init separate empty configuration, data and cache directories; no port flag or coordinated edits. See temper help box, step 1.

Saved addresses are fixed; later starts reuse them or refuse an occupied address. Separate `temper-box init` closes its reservations on exit. On empty directories `temper-box` runs init itself and keeps both reservations through startup, avoiding a selection/startup gap.

Refused unchanged if the configuration directory holds a current or former configuration file.",
    },
    Command {
        reach: Reach::Words(&["serve"]),
        set: Set::Public,
        forms: &["[DIRECTORIES] [--record] [--confine]"],
        line: "Run the engine and its worker in one process until stopped.",
        arguments: &[DIRECTORIES],
        settings: &[&directories::SETTINGS],
        switches: &[temper_engine_shell::commands::RECORD, CONFINE],
        variables: &[
            &environment::PATH,
            &environment::TERM,
            &environment::LISTEN_FDS,
            &environment::XDG_RUNTIME_DIR,
            &environment::JOB,
            &environment::CLOSE_REFUSAL,
            &environment::CLOSE_RESULT_BYTES,
            &environment::CLOSE_OUTDATED,
        ],
        notes: "Its stdout carries only sign-in links, one a line; its stderr, its startup notes and the reason of a failure. A first termination signal settles the engine's forge writes and drains it; a second aborts. Exit 0 after a drained stop, 1 on a refused start or any failure.",
    },
    temper_service_shell::config_upgrade::COMMAND,
    temper_worker_shell::PROGRAM_LOGIN,
    HELP,
    temper_engine_shell::commands::VERSIONS,
    temper_engine_shell::commands::UPGRADE_CHECK,
    temper_engine_shell::commands::UPGRADE_WORKERS,
    temper_engine_shell::commands::UPGRADE_BACK,
    temper_engine_shell::commands::CHECKPOINT,
    temper_engine_shell::commands::RESTORE,
    FETCH,
    PREPARE,
    RUN,
    REMOVE,
    SOURCE,
    SIGN_IN,
    temper_shell::table::CTL,
    Command {
        reach: Reach::Words(&["open"]),
        set: Set::Internal,
        forms: &["DIR LINK_OR_ADDRESS"],
        line: "Open a person's terminal client on a deployment.",
        arguments: &[
            Argument { shown: "DIR", line: "The client's private directory, never one that ctl uses." },
            Argument {
                shown: "LINK_OR_ADDRESS",
                line: "A sign-in link temper serve printed, or the address of an engine the directory is signed in to.",
            },
        ],
        settings: &[],
        switches: &[],
        variables: &[],
        notes: "For people; an agent works through temper ctl.",
    },
    Command {
        reach: Reach::Words(&["internal", "agent"]),
        set: Set::Internal,
        forms: &["AGENT.json"],
        line: "Run one agent for a worker's run, on smith's agent configuration.",
        arguments: &[Argument {
            shown: "AGENT.json",
            line: "The agent's configuration, written and pinned under the worker's root.",
        }],
        settings: &[],
        switches: &[],
        variables: &[],
        notes: "",
    },
    Command {
        reach: Reach::Words(&["internal", "agent-list"]),
        set: Set::Internal,
        forms: &["AGENT.json"],
        line: "Read one endpoint's model list, on smith's agent configuration.",
        arguments: &[Argument {
            shown: "AGENT.json",
            line: "The agent's configuration, written and pinned under the worker's root.",
        }],
        settings: &[],
        switches: &[],
        variables: &[],
        notes: "",
    },
    Command {
        reach: Reach::Words(&["internal", "serve"]),
        set: Set::Internal,
        forms: &["[DIRECTORIES] --box [--record] [--confine]"],
        line: "Run temper-box serve as the box's step, on the listeners and the pipe the box gives it.",
        arguments: &[DIRECTORIES],
        settings: &[&directories::SETTINGS],
        switches: &[temper_engine_shell::commands::RECORD, CONFINE, Switch { name: "box", set: Set::Internal, line: "Take the box's listeners and pipe.", notes: "" }],
        variables: &[
            &environment::PATH,
            &environment::TERM,
            &environment::LISTEN_FDS,
            &environment::XDG_RUNTIME_DIR,
            &environment::JOB,
            &environment::CLOSE_REFUSAL,
            &environment::CLOSE_RESULT_BYTES,
            &environment::CLOSE_OUTDATED,
        ],
        notes: "",
    },
    FORGE_CHILD,
    Command {
        reach: Reach::Words(&["internal", "fetch-ripgrep"]),
        forms: &["[DIRECTORIES]"],
        line: "Fetch the box's pinned ripgrep into its cache.",
        arguments: &[DIRECTORIES],
        settings: &[&directories::SETTINGS],
        variables: &[&environment::SSL_CERT_FILE],
        ..INTERNAL
    },
    Command {
        reach: Reach::Words(&["fake", "llm"]),
        set: Set::Internal,
        forms: &[
            "[DIRECTORIES] [--ready PREFIX] [--seed N] [--observations FILE] [--strict]",
            "--document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--scripts SCRIPTS] [--strict]",
        ],
        line: "Serve a fake LLM provider: the demo's, from the configuration, or one from a JSON document.",
        arguments: &[DIRECTORIES],
        settings: &[&fake::LLM_SETTINGS, &directories::SETTINGS],
        switches: &[Switch {
            name: "strict",
            set: Set::Internal,
            line: "Fail a turn no script answers.",
            notes: "",
        }],
        variables: &[&environment::LISTEN_FDS],
        notes: "",
    },
    Command {
        reach: Reach::Words(&["fake", "forge"]),
        set: Set::Internal,
        forms: &[
            "[DIRECTORIES] FORGE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]",
            "--document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]",
        ],
        line: "Serve a fake forge: forge FORGE of the configuration, or one from a JSON document.",
        arguments: &[DIRECTORIES, FORGE],
        settings: &[&fake::FORGE_SETTINGS, &directories::SETTINGS],
        switches: &[],
        variables: &[&environment::LISTEN_FDS],
        notes: "",
    },
    Command {
        reach: Reach::Words(&["fake", "forge", "check"]),
        set: Set::Internal,
        forms: &["[DIRECTORIES] FORGE OBSERVATIONS STORE"],
        line: "Judge a fake forge's observations against a stopped deployment's store.",
        arguments: &[
            DIRECTORIES,
            FORGE,
            Argument { shown: "OBSERVATIONS", line: "The observations file the fake forge wrote." },
            Argument { shown: "STORE", line: "A copy of the deployment's store." },
        ],
        settings: &[&directories::SETTINGS],
        switches: &[],
        variables: &[],
        notes: "",
    },
    Command {
        reach: Reach::Words(&["fake", "oauth"]),
        set: Set::Internal,
        forms: &["--document FILE [--ready PREFIX] [--seed N]"],
        line: "Serve a fake OAuth issuer from a JSON document.",
        arguments: &[],
        settings: &[&fake::OAUTH_SETTINGS],
        switches: &[],
        variables: &[&environment::LISTEN_FDS],
        notes: "",
    },
    FAKE_GIT,
    Command { reach: Reach::RunAs("git"), ..FAKE_GIT },
    temper_agent_shell::CLAUDE,
    temper_agent_shell::RELAY,
    temper_agent_shell::PROGRAM_CHILD,
    Command { reach: Reach::Words(&["--list", "internal", "agent-list"]), forms: &["AGENT.json"], line: "Read one endpoint's model list, on smith's agent configuration.", ..INTERNAL },
];
