//! Sharing a landing, in recipes and work texts (temper/docs/design/protocol/way-file.md, 4.5 and 7.1).
use crate::way_names::Place;
use crate::way_toml::File;
use crate::{Combine, Share};
use skein_toml::Value;

pub(crate) enum Source {
    Recipe,
    Record,
}

pub(crate) fn read_share(file: &mut File, raw: Value, source: Source) -> Option<Share> {
    let table = file.table(raw, b"share", b"a share table")?;
    // A record writes `alone` only where true, so an explicitly false-only
    // recipe is retained as an empty [share], distinct from no share.
    if let Source::Recipe = source
        && file.entries(table).is_empty()
    {
        file.bad(raw, b"share", b"a nonempty table");
        return None;
    }
    file.keys(table, Place::Share);
    let alone = file.boolean(table, b"alone").unwrap_or(false);
    let with = file.value(table, b"with");
    let at_most = file.value(table, b"at_most");
    if alone && (with.is_some() || at_most.is_some()) {
        file.bad(raw, b"share", b"`alone` lands on its own; `with` and `at_most` share a landing");
    }
    let with = match with {
        Some(value) => file.names(value, b"with", b"an array of 1 to 16 distinct way names", 1, 16),
        None => None,
    };
    let mut limit = None;
    if let Some(value) = at_most
        && let Some(count) = file.whole(value, b"at_most", 1, u32::from(u16::MAX), b"a whole number from 1 to 65,535")
    {
        limit = Some(u16::try_from(count).expect("the reader bounded the count"));
    }
    let combine = match file.value(table, b"combine") {
        Some(value) => match file.string(value) {
            Some(b"merge") => Some(Combine::Merge),
            Some(b"squash") => Some(Combine::Squash),
            Some(_) | None => {
                file.bad(value, b"combine", b"`merge` or `squash`");
                None
            }
        },
        None => None,
    };
    Some(Share { alone, with, at_most: limit, combine })
}
