//! A project's refused trains (temper/docs/design/domain/landing-forming.md, 3).
use super::{Encoder, Text, train_json, train_name, w};
use crate::optional_number;
use skein_lib::Wall;
use temper_client_tools_jig::jig::render::document::clock;

/// Append refused trains and their retry times to the landings list.
pub fn text(panel: &w::LandingsPanel, out: &mut Text) {
    for row in &panel.refused {
        out.put(b"refused: train ");
        train_name(&row.train, out);
        out.put(b" \xc2\xb7 ");
        let retry = match &row.cause {
            w::RefusedTrainCause::Jig(jig) => {
                out.put(b"jig refused landing ");
                out.number(jig.make);
                out.put(b"'s make: ");
                out.put(&jig.why);
                Some(jig.retry)
            }
            w::RefusedTrainCause::Landings(room) => {
                out.put(b"the forge's landings are full, ");
                out.number(u64::from(room.landings));
                out.put(b" of ");
                out.number(u64::from(room.landings));
                if !room.holders.is_empty() {
                    out.put(b", held by landings");
                    numbers(room.holders.as_slice(), out);
                }
                None
            }
        };
        out.put(b" \xc2\xb7 since ");
        clock::deadline(Wall::from_nanos(row.since), out);
        if let Some(retry) = retry {
            out.put(b" \xc2\xb7 next try at ");
            clock::deadline(Wall::from_nanos(retry), out);
        }
        out.put(b" \xc2\xb7 its changes");
        numbers(row.changes.as_slice(), out);
        out.put(b" wait\n");
    }
    if panel.refused_more != 0 {
        out.put(b"\xe2\x80\xa6 ");
        out.number(u64::from(panel.refused_more));
        out.put(b" more refused\n");
    }
}

fn numbers(ids: &[u64], out: &mut Text) {
    let mut separator = b" ".as_slice();
    for id in ids {
        out.put(separator);
        out.number(*id);
        separator = b", ";
    }
}

/// Write the refused-train fields of the landings list object.
pub fn json(panel: &w::LandingsPanel, out: &mut Encoder) {
    out.key(b"refused");
    out.array_start();
    let no_holders: &[u64] = &[];
    for row in &panel.refused {
        let (cause, make, why, retry, landings, holders) = match &row.cause {
            w::RefusedTrainCause::Jig(jig) => {
                (b"jig".as_slice(), Some(jig.make), Some(jig.why.as_ref()), Some(jig.retry), None, no_holders)
            }
            w::RefusedTrainCause::Landings(room) => {
                (b"landings".as_slice(), None, None, None, Some(u64::from(room.landings)), room.holders.as_slice())
            }
        };
        out.object_start();
        out.key(b"train");
        train_json(Some(&row.train), out);
        out.key(b"since");
        out.unsigned(row.since);
        out.key(b"cause");
        out.string(cause);
        out.key(b"make");
        optional_number(make, out);
        out.key(b"why");
        match why {
            Some(why) => out.string(why),
            None => out.null(),
        }
        out.key(b"retry");
        optional_number(retry, out);
        out.key(b"landings");
        optional_number(landings, out);
        out.key(b"holders");
        number_array(holders, out);
        out.key(b"changes");
        number_array(row.changes.as_slice(), out);
        out.object_end();
    }
    out.array_end();
    out.key(b"refused_more");
    out.unsigned(u64::from(panel.refused_more));
}

fn number_array(ids: &[u64], out: &mut Encoder) {
    out.array_start();
    for id in ids {
        out.unsigned(*id);
    }
    out.array_end();
}
