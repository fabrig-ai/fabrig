//! A project’s areas and finding rows (temper/docs/design/domain/areas.md, 7).
use super::{held_json, holder, row_fields, row_text, success, tier_no_longer_run};
use crate::revision::{revision_json, short_commit};
use skein_json::writer::Encoder;
use temper_client_protocol_wire::v1 as w;
use temper_client_tools_jig::jig::{self, render::Text};

fn owner(value: &w::AreaOwner, out: &mut Text) {
    match value {
        w::AreaOwner::Task(task) => {
            out.put(b"task ");
            out.number(task.number);
        }
        w::AreaOwner::Party(party) => {
            out.put(b"party ");
            out.number(party.number);
        }
        w::AreaOwner::Role(role) => {
            out.put(b"role ");
            out.number(u64::from(role.number));
        }
        w::AreaOwner::Charter(charter) => {
            out.put(b"charter ");
            out.number(u64::from(charter.number));
        }
        w::AreaOwner::CharterNamed(charter) => {
            out.put(b"charter ");
            out.put(&charter.name);
        }
    }
}
fn list_text(findings: &w::Findings, out: &mut Text) {
    if let Some(revision) = &findings.areas_from {
        out.put(b"areas from .temper/areas.toml at ");
        out.put(short_commit(&revision.commit));
        out.put(b"\n");
    }
    for area in &findings.areas {
        out.put(&area.name);
        if let Some(value) = &area.owner {
            out.put(b" owner ");
            owner(value, out);
            out.put(b", held by ");
            match &area.holder {
                Some(value) => holder(value, out),
                None => out.put(b"-"),
            }
            out.put(b": ");
        } else {
            out.put(b" no owner: ");
        }
        out.put(&area.words);
        out.put(b"\n");
    }
    out.put(b"triager owner ");
    match &findings.triager {
        Some(value) => owner(value, out),
        None => out.put(b"role 0"),
    }
    out.put(b", held by ");
    holder(&findings.holder, out);
    out.put(b"\n");
    for row in &findings.rows {
        row_text(findings.project, row, true, out);
        if row.cleared.is_none()
            && let Some(tier) = &row.no_longer_run
        {
            out.put(b" \xc2\xb7 ");
            tier_no_longer_run(tier, out);
        }
        out.put(b"\n");
    }
    if findings.cut {
        out.put(b"[cut]\n");
    }
}
#[must_use]
pub fn list(findings: &w::Findings, json: bool, limits: &jig::Limits) -> jig::Printed {
    if json {
        let bounds =
            skein_json::writer::Limits { depth: 16, length: u32::try_from(limits.result_bytes).expect("output bound") };
        let mut measure = Encoder::measure(&bounds);
        list_json(findings, &mut measure);
        let Ok(size) = measure.measured() else { return jig::render::failure(b"result limit", true, 1) };
        let mut out = Encoder::write(size, &bounds);
        list_json(findings, &mut out);
        success(out.finish())
    } else {
        let mut measure = Text::measure();
        list_text(findings, &mut measure);
        let mut out = Text::writing_exact(measure);
        list_text(findings, &mut out);
        success(out.finish())
    }
}
fn owner_json(value: &w::AreaOwner, out: &mut Encoder) {
    out.object_start();
    match value {
        w::AreaOwner::Task(value) => {
            out.key(b"task");
            out.unsigned(value.number);
        }
        w::AreaOwner::Party(value) => {
            out.key(b"party");
            out.unsigned(value.number);
        }
        w::AreaOwner::Role(value) => {
            out.key(b"role");
            out.unsigned(u64::from(value.number));
        }
        w::AreaOwner::Charter(value) => {
            out.key(b"charter");
            out.unsigned(u64::from(value.number));
        }
        w::AreaOwner::CharterNamed(value) => {
            out.key(b"charter");
            out.string(&value.name);
        }
    }
    out.object_end();
}
fn list_json(findings: &w::Findings, out: &mut Encoder) {
    out.object_start();
    out.key(b"project");
    out.unsigned(u64::from(findings.project));
    out.key(b"areas");
    out.array_start();
    for area in &findings.areas {
        out.object_start();
        out.key(b"name");
        out.string(&area.name);
        out.key(b"words");
        out.string(&area.words);
        out.key(b"owner");
        match &area.owner {
            Some(value) => owner_json(value, out),
            None => out.null(),
        }
        out.key(b"holder");
        match &area.holder {
            Some(value) => held_json(value, out),
            None => out.null(),
        }
        out.object_end();
    }
    out.array_end();
    out.key(b"triager");
    match &findings.triager {
        Some(value) => owner_json(value, out),
        None => out.null(),
    }
    out.key(b"holder");
    held_json(&findings.holder, out);
    out.key(b"rows");
    out.array_start();
    for row in &findings.rows {
        out.object_start();
        row_fields(findings.project, row, true, out);
        out.object_end();
    }
    out.array_end();
    out.key(b"cut");
    out.boolean(findings.cut);
    out.key(b"areas_from");
    match &findings.areas_from {
        Some(value) => {
            out.object_start();
            revision_json(value, out);
            out.object_end();
        }
        None => out.null(),
    }
    out.object_end();
}
