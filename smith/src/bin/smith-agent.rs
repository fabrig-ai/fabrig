//! The spawned agent's glue: configuration path, inherited channel and exit.
//! It keeps no service state or credentials; `smith_agent_shell::run` owns
//! startup and progression. Contract: smith/docs/design/protocol/agent.md, section 6.

use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    skein_fail_stop::install();
    let mut arguments = env::args_os().skip(1);
    let Some(configuration) = arguments.next() else {
        eprintln!("smith-agent: usage: smith-agent CONFIG.json");
        return ExitCode::FAILURE;
    };
    if configuration == smith_agent_shell::PROGRAM_CHILD_FLAG {
        return smith_agent_shell::program_child::main();
    }
    if configuration == smith_agent_shell::relay::FLAG {
        return smith_agent_shell::relay::main();
    }
    if configuration == smith_agent_shell::list::FLAG {
        let Some(path) = arguments.next() else {
            eprintln!("smith-agent: usage: smith-agent --list CONFIG.json");
            return ExitCode::FAILURE;
        };
        if arguments.next().is_some() {
            eprintln!("smith-agent: usage: smith-agent --list CONFIG.json");
            return ExitCode::FAILURE;
        }
        let result = smith_agent_shell::list::run(Path::new(&path), Box::new(std::io::stderr()))
            .map_err(smith_agent_shell::StartupError::Other);
        return ExitCode::from(smith_agent_shell::command_exit(&result));
    }
    if arguments.next().is_some() {
        eprintln!("smith-agent: usage: smith-agent CONFIG.json");
        return ExitCode::FAILURE;
    }
    let result = smith_agent_shell::run(Path::new(&configuration), Box::new(std::io::stderr()));
    ExitCode::from(smith_agent_shell::command_exit(&result))
}
