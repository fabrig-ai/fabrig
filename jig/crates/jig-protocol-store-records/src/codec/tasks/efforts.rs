//! Translate the task-owned effort vocabulary (jig/docs/design/protocol/store/records.md, 1).

use super::{domain, mapped, wire};
use alloc::boxed::Box;
use skein_codec::Reason;
use skein_lib::{List, Name};

#[must_use]
pub(crate) fn effort_name_to_record(name: &Name<32>) -> Box<[u8]> {
    skein_lib::bytes::copy_of(name.as_bytes())
}

pub(crate) fn effort_name_to_domain(bytes: Box<[u8]>) -> Result<Name<32>, Reason> {
    Name::from_checked(&bytes).ok_or(Reason::Bound)
}

fn check(
    choice: Option<&domain::LlmChoice>,
    names: Option<&[domain::SavedEffort]>,
    path: wire::Path,
) -> Result<(), wire::Problem> {
    if let Some(names) = names
        && names.len() > skein_lib::usize_of(domain::SAVED_EFFORTS)
    {
        return Err(path.problem(Reason::Bound));
    }
    if !domain::SavedEffort::valid_for(choice, names) {
        return Err(path.problem(Reason::Malformed));
    }
    Ok(())
}

pub(super) fn check_history(history: &domain::History) -> Result<(), wire::Problem> {
    if let Some(amendment) = &history.amendment {
        for settings in [&amendment.before, &amendment.after] {
            check(settings.llm.as_ref(), settings.effort_names.as_deref(), wire::paths::SETTINGS_EFFORT_NAMES)?;
        }
    }
    Ok(())
}

pub(super) fn encode(
    choice: Option<&domain::LlmChoice>,
    names: Option<&[domain::SavedEffort]>,
    path: wire::Path,
) -> Result<Option<List<wire::SavedEffort>>, wire::Problem> {
    check(choice, names, path)?;
    let Some(names) = names else { return Ok(None) };
    let count = u32::try_from(names.len()).expect("entry count was checked");
    let mut list = List::with_capacity(count);
    for name in names {
        list.push(mapped::saved_effort_to_record(name)).expect("list has room for every entry");
    }
    Ok(Some(list))
}

pub(super) fn decode(
    choice: Option<&domain::LlmChoice>,
    names: Option<List<wire::SavedEffort>>,
    path: wire::Path,
) -> Result<Option<Box<[domain::SavedEffort]>>, wire::Problem> {
    let Some(names) = names else { return Ok(None) };
    let mut saved = List::with_capacity(names.len());
    for name in names.into_boxed() {
        saved.push(mapped::saved_effort_to_domain(name)?).expect("list has room for every entry");
    }
    check(choice, Some(saved.as_slice()), path)?;
    Ok(Some(saved.into_boxed()))
}
