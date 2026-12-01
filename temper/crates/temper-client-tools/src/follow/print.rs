//! Bound and print a follow read (temper/docs/design/domain/forge/follows.md, 7).
use super::{Box, Limits, Text, jig, render, w};
use skein_json::writer::Encoder;
use temper_client_domain_forge::readout::follow::{json, text};

pub(super) fn print(
    panel: &w::FollowsPanel,
    row: Option<&w::FollowView>,
    projects: &[jig_client::contract::MeProject],
    is_json: bool,
    limits: &Limits,
) -> jig::Printed {
    let bytes = if is_json {
        let bounds = skein_json::writer::Limits { depth: 10, length: limits.tools.text };
        let mut measure = Encoder::measure(&bounds);
        json(panel, row, &mut measure);
        let Ok(size) = measure.measured() else { return render::failure(b"result limit", is_json, 1) };
        let mut out = Encoder::write(size, &bounds);
        json(panel, row, &mut out);
        out.finish()
    } else {
        let mut measure = Text::measure();
        text(panel, row, projects, &mut measure);
        if measure.written() > usize::try_from(limits.tools.text).expect("text fits") {
            return render::failure(b"result limit", is_json, 1);
        }
        let mut out = Text::writing_exact(measure);
        text(panel, row, projects, &mut out);
        out.finish()
    };
    jig::Printed { file: jig::FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
}
