//! A delegate offer's goals from the delivered documents (temper/docs/design/domain/copies/goals-file.md, 1).
use alloc::boxed::Box;
use jig_domain_contract::settings::Budgets;
use jig_domain_core_vocabulary::spend::SpendAmount;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_forge as forge;
use temper_protocol_ways::Way;
use temper_protocol_ways::goals;

pub fn milestone_goals(
    way: &Way,
    title: &[u8],
    directory: &[u8],
    delivery: goals::Delivery,
    recipe_budget: Option<u64>,
    budgets: Budgets,
) -> Result<Box<[forge::OfferGoal]>, Box<[u8]>> {
    let file = bytes::concat(&[directory, b"/", goals::FILE]);
    let read = match delivery {
        goals::Delivery::NotRead => return Err(bytes::concat(&[b"the worker did not read ", &file])),
        goals::Delivery::None => {
            return Err(bytes::concat(&[
                b"way `",
                &way.name,
                b"` makes its goals from ",
                &file,
                b", which you haven't written",
            ]));
        }
        goals::Delivery::Fault(fault) => return Err(goal_refusal(&file, fault.line, &fault.why)),
        goals::Delivery::Read(goals) => goals,
    };
    let mut kept = List::uncapped();
    for goal in read.goals {
        let (budget, budget_line) = if let Some(budget) = goal.budget {
            (budget, goal.budget_line)
        } else if let Some(budget) = recipe_budget {
            (budget, None)
        } else if budgets == Budgets::Off {
            (0, None)
        } else {
            let why = bytes::concat(&[
                b"goal `",
                &goal.name,
                b"` gives no `Budget:`, and way `",
                &way.name,
                b"` sets none for its goals",
            ]);
            return Err(goal_refusal(&file, goal.line, &why));
        };
        kept.push(forge::OfferGoal {
            name: goal.name,
            title: goal.title,
            after: goal.after,
            budget,
            budget_line,
            words: goal.words,
        })
        .expect("at most the goals read on the wire");
    }
    let mut characters = 0_u64;
    for byte in title {
        if byte & 0xc0 != 0x80 {
            characters = characters.saturating_add(1);
        }
    }
    if characters > 60 {
        return Err(bytes::concat(&[
            b"way `",
            &way.name,
            b"` names its milestone by your title, at most 60 characters; yours has ",
            Decimal::of(characters).as_bytes(),
        ]));
    }
    Ok(kept.into_boxed())
}

fn goal_refusal(file: &[u8], line: u32, why: &[u8]) -> Box<[u8]> {
    bytes::concat(&[file, b":", Decimal::of(u64::from(line)).as_bytes(), b": ", why])
}

#[must_use]
pub fn amount(units: u128) -> Box<[u8]> {
    let whole = u64::try_from(units.checked_div(100).expect("hundredths")).expect("at most sixteen goal budgets");
    let whole = Decimal::of(whole);
    let cents = u64::try_from(units.checked_rem(100).expect("hundredths")).expect("less than a whole unit");
    if cents == 0 {
        return bytes::copy_of(whole.as_bytes());
    }
    let amount = SpendAmount::of(cents);
    let [_, fraction] = amount.parts();
    bytes::concat(&[whole.as_bytes(), fraction])
}

#[must_use]
pub fn missing_budget(call: forge::AcceptOffer, goals: &[forge::OfferGoal]) -> Option<Box<[u8]>> {
    for goal in goals {
        if goal.budget_line.is_none() {
            return Some(bytes::concat(&[
                b"offer ",
                Decimal::of(u64::from(call.offer)).as_bytes(),
                b"'s goal `",
                &goal.name,
                b"` has no budget: it was offered while budgets were off; the chat delivers it again",
            ]));
        }
    }
    None
}

#[must_use]
pub fn short_budget(call: forge::AcceptOffer, goals: &[forge::OfferGoal]) -> Option<Box<[u8]>> {
    let forge::OpenBudget::Amount(asked) = call.budget else { return None };
    let mut needed = 0_u128;
    for goal in goals {
        needed = needed.checked_add(u128::from(goal.budget)).expect("bounded goals");
    }
    if needed <= u128::from(asked) {
        return None;
    }
    Some(bytes::concat(&[
        b"offer ",
        Decimal::of(u64::from(call.offer)).as_bytes(),
        b"'s goals need ",
        &amount(needed),
        b"; --budget gives ",
        &amount(u128::from(asked)),
    ]))
}
