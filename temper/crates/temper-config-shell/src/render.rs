//! The file's canonical spelling, with comments from the rows (file.md, 7).
use crate::{
    File, Reach, Shape, Transport, binary,
    formats::{FIRST, Formats, KEY, PRODUCTION},
    rows::{self, Form, Row},
};
use std::{fmt::Write, path::Path};
use toml::{Table, Value};

#[must_use]
pub fn render(file: &File, shape: Shape) -> Box<[u8]> {
    render_at(file, shape, PRODUCTION)
}

pub(crate) fn render_at(file: &File, shape: Shape, formats: Formats) -> Box<[u8]> {
    let about = match shape {
        Shape::Standalone => "configuration",
        Shape::EngineAlone => "engine",
        Shape::WorkerAlone => "worker",
    };
    let mut out = format!("# temper's {about}. `{} help config` says what each line does.\n", binary(shape));
    if shape != Shape::WorkerAlone {
        out.push_str("# Everything else is changed by asking temper.\n");
    }
    out.push('\n');
    let mut value = values(file);
    if formats.newest > FIRST {
        value.insert(KEY.into(), Value::Integer(formats.newest));
    }
    table(&mut out, &value, &children("", shape), "", shape, file);
    out.into_bytes().into_boxed_slice()
}
fn children(template: &str, shape: Shape) -> Vec<(&'static str, &'static Row)> {
    rows::ROWS
        .iter()
        .filter_map(|row| {
            let (parent, key) = row.key.rsplit_once('.').unwrap_or(("", row.key));
            (parent == template && row.shapes.contains(&shape)).then_some((key, row))
        })
        .collect()
}

fn table(out: &mut String, value: &Table, fields: &[(&str, &Row)], path: &str, shape: Shape, file: &File) {
    for &(key, row) in fields {
        if let Some(value) = value.get(key)
            && !matches!(row.form, Form::Table | Form::AgentKindMarks | Form::Environment)
            && !row.form.is_records()
        {
            writeln!(out, "{key} = {}   # {}", spelling(value), row.line).expect("string");
        }
    }
    for &(key, row) in fields {
        let Some(value) = value.get(key) else {
            continue;
        };
        let path = if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
        match row.form {
            Form::Table => {
                let value = value.as_table().expect("typed table");
                let fields = children(row.key, shape);
                let direct = fields.iter().any(|&(key, row)| row.form != Form::Table && value.contains_key(key));
                if direct || value.is_empty() {
                    writeln!(out, "\n[{path}]   # {}", row.line).expect("string");
                }
                table(out, value, &fields, &path, shape, file);
            }
            Form::Members | Form::Records(_) => {
                let fields = children(&format!("{}[]", row.key), shape);
                for value in value.as_array().expect("typed records") {
                    writeln!(out, "\n[[{path}]]   # {}", row.line).expect("string");
                    table(out, value.as_table().expect("typed record"), &fields, &path, shape, file);
                }
            }
            Form::AgentKindMarks => {
                writeln!(out, "\n[{path}]   # {}", row.line).expect("string");
                for (key, mark) in value.as_table().expect("typed kind marks") {
                    writeln!(out, "{} = {}", quote(key), spelling(mark)).expect("string");
                }
            }
            Form::Environment => {
                writeln!(out, "\n[{path}]   # {}", row.line).expect("string");
                for (key, value) in &file.environment {
                    writeln!(out, "{} = {}", quote(key), quote(value)).expect("string");
                }
            }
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
            | Form::Services => {}
        }
    }
}
pub(super) fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                write!(out, "\\u{:04X}", u32::from(c)).expect("string");
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn spelling(value: &Value) -> String {
    match value {
        Value::String(s) => quote(s),
        Value::Integer(n) => n.to_string(),
        Value::Array(a) => format!("[{}]", a.iter().map(spelling).collect::<Vec<_>>().join(", ")),
        Value::Table(t) => {
            format!("{{ {} }}", t.iter().map(|(k, v)| format!("{k} = {}", spelling(v))).collect::<Vec<_>>().join(", "))
        }
        Value::Boolean(b) => b.to_string(),
        Value::Float(_) | Value::Datetime(_) => unreachable!("typed configuration values"),
    }
}
fn put(table: &mut Table, key: &str, value: Option<String>) {
    if let Some(value) = value {
        table.insert(key.into(), Value::String(value));
    }
}
fn path(table: &mut Table, key: &str, value: Option<&Path>) {
    put(table, key, value.map(|p| p.to_str().expect("file paths are UTF-8").into()));
}
fn group(table: &mut Table, key: &str, value: Table) {
    table.insert(key.into(), Value::Table(value));
}
fn transport(value: &Transport) -> Value {
    match value {
        Transport::Plaintext => Value::String("plaintext".into()),
        Transport::Tls { server_name, trust } => {
            let mut t = Table::new();
            put(&mut t, "server_name", Some(server_name.clone()));
            path(&mut t, "trust", trust.as_deref());
            Value::Table(t)
        }
    }
}
fn strings(values: &[String]) -> Value {
    Value::Array(values.iter().cloned().map(Value::String).collect())
}
fn reach_values(reach: &Reach) -> Table {
    let mut table = Table::new();
    if let Some(unconfined) = reach.unconfined {
        table.insert("unconfined".into(), Value::Boolean(unconfined));
    }
    put(&mut table, "scratch", reach.scratch.clone());
    if let Some(machine) = &reach.machine {
        table.insert("machine".into(), strings(machine));
    }
    if !reach.toolchains.is_empty() {
        table.insert(
            "toolchains".into(),
            Value::Array(
                reach
                    .toolchains
                    .iter()
                    .map(|entry| Value::Table(reach_entry(Some(&entry.path), &entry.variables)))
                    .collect(),
            ),
        );
    }
    if !reach.caches.is_empty() {
        table.insert(
            "caches".into(),
            Value::Array(
                reach
                    .caches
                    .iter()
                    .map(|entry| {
                        let mut item = reach_entry(entry.path.as_deref(), &entry.variables);
                        put(&mut item, "name", Some(entry.name.clone()));
                        put(&mut item, "way", Some(entry.way.word().into()));
                        Value::Table(item)
                    })
                    .collect(),
            ),
        );
    }
    table
}

fn reach_entry(path: Option<&str>, variables: &[String]) -> Table {
    let mut entry = Table::new();
    put(&mut entry, "path", path.map(str::to_owned));
    if !variables.is_empty() {
        entry.insert("variables".into(), strings(variables));
    }
    entry
}

fn values(file: &File) -> Table {
    let mut root = Table::new();
    put(&mut root, "listen", file.listen.map(|a| a.to_string()));
    put(&mut root, "public", file.public.clone());
    put(&mut root, "webhooks", file.webhooks.map(|a| a.to_string()));
    put(&mut root, "owner", file.owner.clone());
    put(&mut root, "workers", file.workers.map(|a| a.to_string()));
    put(&mut root, "engine", file.engine.map(|a| a.to_string()));
    put(&mut root, "name", file.name.clone());
    if let Some(sign_in) = &file.sign_in {
        group(&mut root, "sign_in", sign_in_values(sign_in));
    }
    if let Some(openid) = &file.openid {
        let mut t = Table::new();
        path(&mut t, "key", openid.key.as_deref());
        if let Some(addresses) = &openid.addresses {
            t.insert(
                "addresses".into(),
                Value::Array(addresses.iter().map(|n| Value::Integer(i64::from(*n))).collect()),
            );
        }
        if !openid.clients.is_empty() {
            t.insert(
                "clients".into(),
                Value::Array(
                    openid
                        .clients
                        .iter()
                        .map(|c| {
                            let mut t = Table::new();
                            put(&mut t, "id", Some(c.id.clone()));
                            path(&mut t, "secret", c.secret.as_deref());
                            put(&mut t, "redirect", Some(c.redirect.clone()));
                            Value::Table(t)
                        })
                        .collect(),
                ),
            );
        }
        group(&mut root, "openid", t);
    }
    if let Some(push) = &file.push {
        let mut t = Table::new();
        path(&mut t, "key", Some(&push.key));
        put(&mut t, "subject", Some(push.subject.clone()));
        group(&mut root, "push", t);
    }
    if let Some(marks) = &file.agent_kind_marks {
        let table = marks.iter().map(|(key, mark)| (key.clone(), Value::Integer(i64::from(*mark)))).collect();
        group(&mut root, "agent_kind_marks", table);
    }
    let mut t = Table::new();
    path(&mut t, "git", file.programs.git.as_deref());
    path(&mut t, "claude", file.programs.claude.as_deref());
    path(&mut t, "directory", file.programs.directory.as_deref());
    path(&mut t, "forgejo", file.programs.forgejo.as_deref());
    path(&mut t, "runner", file.programs.runner.as_deref());
    if !t.is_empty() {
        group(&mut root, "programs", t);
    }
    if file.reach.present {
        group(&mut root, "reach", reach_values(&file.reach));
    }
    if !file.environment.is_empty() {
        group(&mut root, "environment", Table::new());
    }
    if let Some(bundle) = &file.internal.bundle {
        let mut t = Table::new();
        path(&mut t, "bundle", Some(bundle));
        group(&mut root, "internal", t);
    }
    let mut t = Table::new();
    put(&mut t, "restrict", file.test.restrict.map(|answer| answer.word().into()));
    if let Some(g) = &file.test.github {
        let mut v = Table::new();
        put(&mut v, "api", Some(g.api.clone()));
        v.insert("transport".into(), transport(&g.transport));
        put(&mut v, "remote", Some(g.remote.clone()));
        put(&mut v, "web", Some(g.web.clone()));
        path(&mut v, "git", g.git.as_deref());
        group(&mut t, "github", v);
    }
    if let Some(g) = &file.test.google {
        let mut v = Table::new();
        put(&mut v, "issuer", Some(g.issuer.clone()));
        put(&mut v, "authorization", Some(g.authorization.clone()));
        put(&mut v, "token", Some(g.token.clone()));
        put(&mut v, "keys", Some(g.keys.clone()));
        v.insert("transport".into(), transport(&g.transport));
        group(&mut t, "google", v);
    }
    if let Some(services) = &file.test.push_services {
        let mut v = Table::new();
        v.insert("services".into(), strings(services));
        group(&mut t, "push", v);
    }
    if !t.is_empty() {
        group(&mut root, "test", t);
    }
    root
}

fn sign_in_values(sign_in: &crate::SignIn) -> Table {
    let mut t = Table::new();
    let mut g = Table::new();
    put(&mut g, "client", Some(sign_in.client.clone()));
    path(&mut g, "secret", Some(&sign_in.secret));
    group(&mut t, "google", g);
    t.insert(
        "members".into(),
        Value::Array(
            sign_in
                .members
                .iter()
                .map(|m| {
                    let mut t = Table::new();
                    put(&mut t, "address", Some(m.address.clone()));
                    put(&mut t, "login", Some(m.login.clone()));
                    Value::Table(t)
                })
                .collect(),
        ),
    );
    t.insert(
        "forges".into(),
        Value::Array(
            sign_in
                .forges
                .iter()
                .map(|f| {
                    let mut t = Table::new();
                    t.insert("forge".into(), Value::Integer(i64::from(f.forge)));
                    put(&mut t, "client", Some(f.client.clone()));
                    Value::Table(t)
                })
                .collect(),
        ),
    );
    t
}
