use super::Dial;
use crate::jig::{
    self, Limits,
    render::{self, Text},
};
use alloc::boxed::Box;
use skein_json::writer::{self, Encoder};
use temper_client_protocol_wire::v1 as w;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    Show,
    Set,
}

pub(super) fn dials(dials: &[Dial], layout: Layout, json: bool, limits: &Limits) -> jig::Printed {
    let bytes = if json {
        let bounds =
            writer::Limits { depth: 4, length: u32::try_from(limits.result_bytes).expect("result bound fits") };
        let mut measure = Encoder::measure(&bounds);
        rows_json(dials, layout, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"dial result limit", json, 1) };
        let mut out = Encoder::write(size, &bounds);
        rows_json(dials, layout, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        rows_text(dials, layout, &mut measure);
        if skein_lib::len_u64(measure.structural()) > limits.result_bytes {
            return render::failure(b"dial result limit", json, 1);
        }
        let mut out = Text::writing_exact(measure);
        rows_text(dials, layout, &mut out);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}

fn rows_text(dials: &[Dial], layout: Layout, out: &mut Text) {
    for dial in dials {
        if layout == Layout::Set {
            out.put(b"dial: ");
        }
        out.put(&dial.name);
        out.put(b" ");
        out.put(word(&dial.position));
        out.put(b"\n");
    }
}

fn rows_json(dials: &[Dial], layout: Layout, out: &mut Encoder) {
    if layout == Layout::Show {
        out.object_start();
        out.key(b"dials");
        out.array_start();
    }
    for dial in dials {
        out.object_start();
        out.key(b"project");
        out.string(&dial.name);
        out.key(b"number");
        out.unsigned(u64::from(dial.number));
        out.key(b"position");
        out.string(word(&dial.position));
        out.object_end();
    }
    if layout == Layout::Show {
        out.array_end();
        out.object_end();
    }
}

fn word(position: &w::ReachDial) -> &'static [u8] {
    match position {
        w::ReachDial::HandsOn => b"hands-on",
        w::ReachDial::AsSet => b"as-set",
        w::ReachDial::HandsOff => b"hands-off",
    }
}
