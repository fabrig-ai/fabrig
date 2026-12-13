//! A chat's Exits section (temper/docs/design/domain/copies/README.md, 4).
use super::{BriefWords, append, bounds, brief_part};
use crate::{BriefRead, Domain, routing::documents_directory};
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use temper_engine_domain_ways::work::{Refusal, offers};
use temper_protocol_ways::{Executor, ExitKind, Way, exit_kind, goals, judgement::find, lands_first};

pub(super) fn read(
    domain: &Domain,
    project: u32,
    documents: Option<u64>,
    budgets: Budgets,
    parts: u32,
    bytes: u32,
) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    match project_ways(domain, project) {
        Ok(ways) => {
            let landing = landing(&ways);
            let directory = documents_directory(documents.unwrap_or(1));
            let mut first = true;
            for way in &ways {
                let Some(kind) = exit_kind(way) else { continue };
                if !first {
                    append(&mut words, b"\n");
                }
                first = false;
                line(&mut words, way, kind, landing, &directory, budgets);
            }
            if first {
                append(
                    &mut words,
                    b"- None: this project's ways offer no exit, so nothing you deliver can be offered.",
                );
            }
        }
        Err(_) => append(&mut words, b"- Exits unavailable: this project's `.temper/` could not be read."),
    }
    brief_part(&words, 1, bytes)
}

fn project_ways(domain: &Domain, project: u32) -> Result<Box<[Way]>, Refusal> {
    let catalog = offers::catalog(domain.home(project), domain.temper_in_force(project))?;
    offers::read_offered(&catalog)
}

/// The project's landing exit, the first landing exit in `offer` order,
/// through which an exit that lands first lands the chat's commits
/// (temper/docs/design/protocol/way-file.md, 4.4).
fn landing(ways: &[Way]) -> Option<&[u8]> {
    for way in ways {
        if exit_kind(way) == Some(ExitKind::Landing) {
            return Some(&way.name);
        }
    }
    None
}

fn line(words: &mut BriefWords, way: &Way, kind: ExitKind, landing: Option<&[u8]>, directory: &[u8], budgets: Budgets) {
    append(words, b"- `");
    append(words, &way.name);
    append(
        words,
        match kind {
            ExitKind::Landing => b"`, a landing exit: ",
            ExitKind::Delegate => b"`, a delegate exit: ",
        },
    );
    append(words, &way.headline);
    append(words, b". ");
    if let Some(line) = &way.line {
        append(words, line);
        append(words, b" ");
    }
    if lands_first(way)
        && let Some(landing) = landing
    {
        append(words, b"Accepting it lands what you made through `");
        append(words, landing);
        append(words, b"` first, then starts the work. ");
    }
    goals_file(words, way, directory, budgets);
    append(words, b"Deliver with way `");
    append(words, &way.name);
    append(words, b"`.");
}

fn goals_file(words: &mut BriefWords, way: &Way, directory: &[u8], budgets: Budgets) {
    let start = find(&way.tasks, &way.start).expect("an exit names its start");
    if start.executor != Executor::Gathering {
        return;
    }
    let name = start.gathers.as_deref().expect("a gathering names its goal recipe");
    let goal = find(&way.tasks, name).expect("a judged gathering names a recipe in its way");
    append(words, b"Write its goals in `");
    append(words, directory);
    append(words, b"/");
    append(words, goals::FILE);
    append(
        words,
        b"` first: a line `## name: Title` for each; straight under it, before its words, \
        `After: name, name` where it waits for goals above it",
    );
    if budgets == Budgets::On && goal.budget.is_none() {
        append(words, b", and `Budget: AMOUNT`");
    }
    append(words, b"; then its words. ");
}

#[cfg(test)]
mod tests;
