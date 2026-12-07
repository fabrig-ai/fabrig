//! The deployment owner's status read (temper/docs/design/client/ctl/tools-reads.md, 1).
use crate::jig::{
    self,
    render::{self, Text},
    runner::reads::Reading,
    table::{Keyed, Tool},
};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Readable, Readout, contract as c};
use skein_json::writer::{Encoder, Limits as JsonLimits};
use temper_client_protocol_wire::{self as wire, v1 as w};

pub(crate) const AT: u8 = 142;
pub(crate) const ROW: Tool = Tool {
    name: b"status",
    line: b"Read what the deployment's owner must act on",
    prints: b"A line per repository whose .temper/ waits for a restart, or no restart needed",
    result: b"status",
    forms: &[&[]],
    keyed: Keyed::Never,
    area: 3,
    notes: b"Only the deployment's owner may read it; the engine's refusal exits 2.\nJSON gives restart rows with repository, revision and full commit, then more, the count beyond the first 32.\n",
};

pub(crate) fn read() -> Readable {
    Readable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 0, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: wire::reading(&w::Reading { read: w::Read::Restart }),
        },
    }
}

pub(crate) fn print(
    reading: &Reading,
    client: &Client,
    handle: Handle,
    limits: &jig::Limits,
    parts: &dyn render::Parts,
) -> jig::Printed {
    let json = reading.called.json;
    let Some(page) = reading.pages.get(&1) else { return render::failure(b"missing restart document", json, 1) };
    let answer = match page {
        Readout::Family { family: wire::FORGE, record: Some(bytes) } => {
            wire::decode_restart_answer(bytes, &w::CEILINGS)
        }
        Readout::Jig(c::ReadResult::None(_)) | Readout::Limit | Readout::NotServed { .. } => {
            return render::read(page, client, handle, json, limits, parts);
        }
        Readout::Family { .. } | Readout::Jig(c::ReadResult::Value(_)) => None,
    };
    let Some(answer) = answer else { return render::failure(b"malformed restart document", json, 1) };
    let stdout = if json {
        let bounds = JsonLimits { depth: 3, length: u32::try_from(limits.result_bytes).expect("result bound") };
        let mut measure = Encoder::measure(&bounds);
        encode(&answer, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        encode(&answer, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(&answer, &mut measure);
        let size = skein_lib::len_u64(measure.written());
        if size > u64::from(limits.text) || size > limits.result_bytes {
            return render::failure(b"result limit", json, 1);
        }
        let mut out = Text::writing_exact(measure);
        text(&answer, &mut out);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout, stderr: Box::default() }
}

fn text(answer: &w::RestartAnswer, out: &mut Text) {
    if answer.rows.is_empty() {
        out.put(b"no restart needed\n");
    }
    for row in &answer.rows {
        out.put(b"restart temper to take ");
        out.put(&row.name);
        out.put(b"'s .temper/ at ");
        out.put(crate::settings::short_commit(&row.revision.commit));
        out.put(b": its landing and gates wait for the next start\n");
    }
    if answer.more > 0 {
        out.put(b"and ");
        out.number(u64::from(answer.more));
        out.put(b" more wait for the next start\n");
    }
}

fn encode(answer: &w::RestartAnswer, out: &mut Encoder) {
    out.object_start();
    out.key(b"restart");
    out.array_start();
    for row in &answer.rows {
        out.object_start();
        out.key(b"repository");
        out.string(&row.name);
        out.key(b"revision");
        out.unsigned(row.revision.number);
        out.key(b"commit");
        out.string(&row.revision.commit);
        out.object_end();
    }
    out.array_end();
    out.key(b"more");
    out.unsigned(u64::from(answer.more));
    out.object_end();
}
