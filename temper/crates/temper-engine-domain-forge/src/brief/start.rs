//! Ways and Recipes in a brief (temper/docs/design/domain/agent/tools-start.md, 5).
use super::{BriefWords, append, bounds, brief_part};
use crate::{BriefGrant, BriefRead, BriefRecipe, Domain};
use skein_lib::Decimal;
use temper_engine_domain_ways::work::{Refusal, offers};
use temper_protocol_temper_dir::Way;

pub(super) fn ways(domain: &Domain, project: u32, grant: &BriefGrant, parts: u32, bytes: u32) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    if way_lines(domain, project, grant, &mut words).is_err() {
        words = BriefWords::with_capacity(bytes, false);
        append(&mut words, b"- Ways unavailable: this project's `.temper/` could not be read.");
    }
    brief_part(&words, 1, bytes)
}

fn way_lines(domain: &Domain, project: u32, grant: &BriefGrant, words: &mut BriefWords) -> Result<(), Refusal> {
    if let BriefGrant::Fault(why) = grant {
        append(words, b"- None: your grant doesn't read: ");
        append(words, why);
        append(words, b"; ask your person.");
        return Ok(());
    }
    let catalog = offers::catalog(domain.home(project), domain.temper_in_force(project))?;
    match grant {
        BriefGrant::ProjectDefault => {
            if let Some(way) = offers::default(&catalog)? {
                way_line(words, &way, true);
            } else {
                append(words, b"- None: this project offers no way a start can name; ask your person.");
            }
        }
        BriefGrant::Named(names) => {
            let offered = offers::names(&catalog);
            let mut first = true;
            for name in names {
                if let Some(way) = offers::granted_way(&catalog, &offered, name)? {
                    if !first {
                        append(words, b"\n");
                    }
                    way_line(words, &way, first);
                    first = false;
                }
            }
            if first {
                append(words, b"- None: no way your grant names is offered here; ask your person.");
            }
        }
        BriefGrant::Fault(_) => unreachable!("grant faults are reported before the catalogue is read"),
    }
    Ok(())
}

fn way_line(words: &mut BriefWords, way: &Way, default: bool) {
    append(words, b"- `");
    append(words, &way.name);
    append(words, if default { b"`, your default: " } else { b"`: " });
    append(words, &way.headline);
    append(words, b". ");
    if let Some(line) = &way.line {
        append(words, line);
        append(words, b" ");
    }
    append(words, b"Starts with ");
    let recipe = offers::start_recipe(way);
    let executor = offers::start_executor(recipe);
    append(words, executor.subject());
    if executor == offers::StartExecutor::Gathering {
        append(words, b", which start proposes to your person");
    }
    for (index, input) in offers::start_inputs(recipe).iter().enumerate() {
        append(words, if index == 0 { b"; takes " } else { b", " });
        append(words, input);
    }
    append(words, b".");
}

pub(super) fn recipes(delegates: &[BriefRecipe], parts: u32, bytes: u32) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    if delegates.is_empty() {
        append(&mut words, b"- None: your recipe delegates no recipe.");
    }
    for (index, delegate) in delegates.iter().enumerate() {
        if index != 0 {
            append(&mut words, b"\n");
        }
        append(&mut words, b"- `");
        append(&mut words, &delegate.name);
        append(&mut words, b"`, ");
        append(&mut words, delegate.subject);
        if let Some(cap) = delegate.at_most {
            append(&mut words, b", at most ");
            append(&mut words, Decimal::of(u64::from(cap)).as_bytes());
        }
        append(&mut words, b".");
    }
    brief_part(&words, 1, bytes)
}
