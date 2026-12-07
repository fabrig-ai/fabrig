//! Help and the reference from the file's rows (protocol/configuration/file.md, 7).
use crate::{
    File, Reach, Shape, SignIn, binary,
    formats::{FIRST, Formats, PRODUCTION},
    reach::MACHINE,
    render::{quote, render_at},
    rows::{self, Form, Row, Set},
};
use std::fmt::Write;

const RESTART: &str = "Every key is read at a start; changing any key needs a restart.\n";

#[must_use]
pub fn help(shape: Shape) -> Box<[u8]> {
    help_at(shape, PRODUCTION)
}

pub(crate) fn help_at(shape: Shape, formats: Formats) -> Box<[u8]> {
    let mut out = format!("# {}: {}\n\n{RESTART}\n", binary(shape), crate::FILE);
    out.push_str("| Key | Default | What it says |\n|---|---|---|\n");
    for row in rows::ROWS {
        if row.set == Set::Public && row.shapes.contains(&shape) {
            writeln!(out, "| `{}` | {} | {} |", key(row), row.default, row.line).expect("string");
        }
    }
    out.push_str("\n## Example file\n\n```toml\n");
    let example = example(shape);
    out.push_str(std::str::from_utf8(&render_at(&example, shape, formats)).expect("rendered UTF-8"));
    if example.reach.present {
        out.push_str("# To replace the stock machine paths, uncomment and edit this list.\n# machine = [\n");
        for path in MACHINE {
            writeln!(out, "#     {},", quote(path)).expect("string");
        }
        out.push_str("# ]\n");
    }
    out.push_str("```\n\n## Formats\n\n");
    format_help(&mut out, shape, formats);
    format_moves(&mut out, formats);
    out.into_bytes().into_boxed_slice()
}

fn example(shape: Shape) -> File {
    match shape {
        Shape::Standalone => File {
            listen: Some("127.0.0.1:7100".parse().expect("socket")),
            reach: Reach::confined(),
            ..File::default()
        },
        Shape::EngineAlone => File {
            listen: Some("127.0.0.1:7100".parse().expect("socket")),
            public: Some("https://temper.example.com".into()),
            workers: Some("10.0.0.1:7200".parse().expect("socket")),
            owner: Some("sam@example.com".into()),
            sign_in: Some(SignIn {
                client: "1234.apps.googleusercontent.com".into(),
                secret: "secrets/google.secret".into(),
                members: Vec::new(),
                forges: Vec::new(),
            }),
            ..File::default()
        },
        Shape::WorkerAlone => File {
            engine: Some("10.0.0.1:7200".parse().expect("socket")),
            name: Some("w1".into()),
            reach: Reach::confined(),
            ..File::default()
        },
    }
}

fn key(row: &Row) -> String {
    match row.form {
        Form::Table | Form::AgentKindMarks | Form::Environment => format!("[{}]", row.key),
        Form::Members | Form::Records(_) => format!("[[{}]]", row.key),
        Form::Format
        | Form::Boolean
        | Form::Socket
        | Form::Origin
        | Form::Address
        | Form::Name
        | Form::Visible(_)
        | Form::DataPath
        | Form::AbsolutePath(_)
        | Form::ReachMachine
        | Form::ReachVariables
        | Form::ReachVariable
        | Form::CacheName
        | Form::CacheWay
        | Form::Restrict
        | Form::ConfigPath
        | Form::Login
        | Form::Forge
        | Form::Addresses
        | Form::Redirect
        | Form::Subject
        | Form::Endpoint
        | Form::Api
        | Form::Base
        | Form::Transport
        | Form::Services => row.key.into(),
    }
}

#[must_use]
pub fn reference() -> Box<[u8]> {
    reference_at(PRODUCTION)
}

pub(crate) fn reference_at(formats: Formats) -> Box<[u8]> {
    let mut out = format!(
        "# Configuration\n\nKind: reference\n\nThe configuration file's keys, their shapes, bounds and defaults.\n\n{RESTART}\n"
    );
    out.push_str("Set the live deployment limits `forge.hook_timeout_max_ms` and `forge.live_copies_per_person` in `temper-limits`, not in this file or `.temper/landing.toml`. See `help limits`.\n\n");
    out.push_str("S: `temper-box`; E: `temper-engine`; W: `temper-worker`. Help lists public keys alone.\n\n## Keys\n\n| Key | Shapes | Set | Form and bound | Default | What it says |\n|---|---|---|---|---|---|\n");
    for row in rows::ROWS {
        let shapes = row
            .shapes
            .iter()
            .map(|shape| match shape {
                Shape::Standalone => "S",
                Shape::EngineAlone => "E",
                Shape::WorkerAlone => "W",
            })
            .collect::<Vec<_>>()
            .join(" ");
        let set = match row.set {
            Set::Public => "public",
            Set::Internal => "internal",
            Set::Test => "test",
        };
        writeln!(out, "| `{}` | {shapes} | {set} | {} | {} | {} |", key(row), row.form.words(), row.default, row.line)
            .expect("string");
    }
    writeln!(out, "\n## Where each member of {} went\n", crate::FORMER).expect("string");
    for row in rows::ROWS {
        for member in row.members {
            // A table and its leaf can give the same member; name the leaf once.
            if !rows::ROWS.iter().any(|other| other.key.len() > row.key.len() && other.members.contains(member)) {
                writeln!(out, "- `{member}` → `{}`.", key(row)).expect("string");
            }
        }
    }
    for member in temper_service_core::startup::moved::MEMBERS {
        writeln!(out, "- `{}`: {}.", member.path, member.words).expect("string");
    }
    for (path, name) in [("workers[].slots", "slots"), ("workers[].secret", "secret"), ("workers[].agent", "agent")] {
        let (_, words) = rows::MOVED.iter().find(|(key, _)| *key == name).expect("moved key");
        writeln!(out, "- `{path}`: {words}.").expect("string");
    }
    out.push_str("\n## Formats\n");
    for shape in [Shape::Standalone, Shape::EngineAlone, Shape::WorkerAlone] {
        out.push('\n');
        format_help(&mut out, shape, formats);
    }
    format_moves(&mut out, formats);
    crate::merge::command(&mut out);
    out.into_bytes().into_boxed_slice()
}

fn format_help(out: &mut String, shape: Shape, formats: Formats) {
    writeln!(
        out,
        "Format {} is the newest {} reads; a file without format is format {FIRST}.",
        formats.newest,
        binary(shape)
    )
    .expect("string");
}

fn format_moves(out: &mut String, formats: Formats) {
    if !formats.moves.is_empty() {
        out.push('\n');
        for movement in formats.moves {
            writeln!(out, "- format {}: {}: {}", movement.format, movement.key, movement.description())
                .expect("string");
        }
    }
}

#[cfg(test)]
mod tests;
