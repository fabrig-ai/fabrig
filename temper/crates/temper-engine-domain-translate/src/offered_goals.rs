//! A delegate offer's goals from the delivered documents.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn call(offer: u32, budget: forge::OpenBudget) -> forge::AcceptOffer {
        forge::AcceptOffer { project: 1, task: 2, offer, budget }
    }

    fn goal(name: &str, budget: u64, line: Option<u32>) -> forge::OfferGoal {
        forge::OfferGoal {
            name: name.as_bytes().into(),
            title: name.as_bytes().into(),
            after: Box::default(),
            budget,
            budget_line: line,
            words: Box::default(),
        }
    }

    #[test]
    fn a_goal_without_a_budget_line_is_refused_naming_the_first_such_goal_and_its_offer() {
        let words = |offer: u32, name: &str| {
            let text = format!(
                "offer {offer}'s goal `{name}` has no budget: it was offered while budgets were off; the chat delivers it again"
            );
            Some(text.into_bytes().into_boxed_slice())
        };
        let any = call(1, forge::OpenBudget::AsAllowed);
        for (offer, goals, expected) in [
            (1, vec![], None),
            (1, vec![goal("shape", 2_000, Some(4))], None),
            (1, vec![goal("reads", 0, None), goal("pages", 0, None)], words(1, "reads")),
            (7, vec![goal("shape", 2_000, Some(4)), goal("pages", 0, None)], words(7, "pages")),
        ] {
            let call = forge::AcceptOffer { offer, ..any };
            assert_eq!(missing_budget(call, &goals), expected, "offer {offer}: {goals:?}");
        }
    }

    #[test]
    fn an_amount_short_of_the_goals_budgets_is_refused_saying_both_sums() {
        let goals = [goal("shape", 2_000, Some(4)), goal("reads", 2_000, Some(7)), goal("pages", 2_005, Some(9))];
        let say = |needs: &str, gives: &str| {
            Some(format!("offer 1's goals need {needs}; --budget gives {gives}").into_bytes().into_boxed_slice())
        };
        for (budget, expected) in [
            (forge::OpenBudget::AsAllowed, None),
            (forge::OpenBudget::Amount(6_005), None),
            (forge::OpenBudget::Amount(9_000), None),
            (forge::OpenBudget::Amount(6_004), say("60.05", "60.04")),
            (forge::OpenBudget::Amount(5_999), say("60.05", "59.99")),
            (forge::OpenBudget::Amount(0), say("60.05", "0")),
        ] {
            assert_eq!(short_budget(call(1, budget), &goals), expected, "{budget:?}");
        }
        let whole = [goal("shape", 2_000, Some(4)), goal("reads", 2_000, Some(7)), goal("pages", 2_000, Some(9))];
        assert_eq!(short_budget(call(1, forge::OpenBudget::Amount(5_999)), &whole), say("60", "59.99"));
        assert_eq!(short_budget(call(1, forge::OpenBudget::Amount(0)), &[]), None, "no goals need nothing");
    }
}
