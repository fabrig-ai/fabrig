//! A change's recorded word (temper/docs/design/domain/ways/doing.md, 3 and 4).
use super::{encode, forge};
use temper_client_protocol_wire::v1::ChangeStep;
use temper_engine_domain_forge_change as change;

pub(crate) fn display<'a>(
    forge: &forge::Domain,
    row: &'a forge::ChangeRow,
    hot: Option<&'a forge::ChangeHot>,
) -> (Option<ChangeStep>, Option<&'a [u8]>) {
    let (state, delegate, children) = match hot {
        Some(hot) => (&hot.change.state, hot.delegate.as_ref(), hot.child_recipes.as_ref()),
        None => (&row.change.state, row.delegate.as_ref(), row.child_recipes.as_ref()),
    };
    let step = encode::display_step(state);
    let doing = word(forge, row, step.as_ref(), delegate, children);
    (step, doing)
}

fn word<'a>(
    forge: &forge::Domain,
    row: &'a forge::ChangeRow,
    step: Option<&ChangeStep>,
    delegate: Option<&(u64, change::Delegate)>,
    children: &'a [forge::ChildRecipe],
) -> Option<&'a [u8]> {
    let way = row.way_policy.as_deref()?;
    // A handed change has no producer recipe.
    way.producer.as_ref()?;
    match step {
        Some(ChangeStep::Building) => way.producer_doing.as_deref(),
        Some(ChangeStep::Reviewing) => {
            // The change owns one live delegate slot and clears it when the gate ends.
            let (task, kind) = delegate?;
            let change::Delegate::Gate { number, .. } = kind else { return None };
            if let Some(child) = forge::ChildRecipe::for_task(children, *task) {
                return child.doing.as_deref();
            }
            // The bounded child account need not contain the current delegate.
            forge::change_way::delegate_gate(row, *number, forge.review_touched(row))?.doing.as_deref()
        }
        Some(ChangeStep::Repairing | ChangeStep::Resolving) | None => None,
    }
}
