//! The Waits page keeps the host refusal and wait details but hides spend when budgets are off.
use super::pages::{browser_page_view, page_view};
use jig_client::contract as c;
use skein_lib::{List, bytes::find};
use temper_client_domain::{Address, WaitsFilter};
use temper_client_view_kit as f;

fn row(task: u64, title: &[u8], refusal: c::TaskWaitRefused) -> c::WaitRow {
    let mut chip = f::task::document().chip;
    chip.task = task;
    chip.title = f::goal::text(title);
    c::WaitRow {
        chip,
        wait: c::Wait {
            task,
            kind: c::WaitKind::Host,
            object: c::WaitObject::Run(c::TaskRunWait::Refused(refusal)),
            since: f::NOW,
            bound: c::waits::Bound::None(c::Unbounded::NoDeadline),
            hears: None,
            deferral: None,
        },
    }
}

#[test]
fn run_wait_rows_keep_the_wait_but_not_its_spend_cause_with_budgets_off() {
    let mut page = f::ReadPage::new(Address::Waits { project: f::PROJECT, filter: WaitsFilter::ALL });
    let mut read = None;
    for (token, what) in &page.reads {
        if let c::Read::Waits { .. } = what {
            read = Some(*token);
        }
    }
    let figures = c::Figures { required: 1000, offered: 800 };
    let rows = List::from_boxed(Box::new([
        row(
            11,
            b"First run",
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Spend),
                figures: Some(figures),
            },
        ),
        row(
            12,
            b"Second run",
            c::TaskWaitRefused::Hello {
                kind: c::HostKind::Worker,
                at: f::NOW,
                why: c::HelloRefusal::Agent { why: c::AgentShortfall::Spend },
                figures: None,
            },
        ),
        row(
            13,
            b"Third run",
            c::TaskWaitRefused::Bounds {
                kind: c::HostKind::Worker,
                why: Some(c::AgentShortfall::Turns { charter: 1 }),
                figures: Some(figures),
            },
        ),
    ]));
    page.answer(
        read.expect("live waits read"),
        c::ReadResult::Value(c::ReadValue::Waits(Box::new(c::WaitPage { now: f::NOW, rows, after: None }))),
    );
    for budgets in [c::Budgets::On, c::Budgets::Off] {
        f::set_budgets(&mut page.root, page.me.unwrap(), budgets);
        for view in [page_view(&page.root), browser_page_view(&page.root)] {
            let text = f::main_text(view.tree());
            let visible = budgets == c::Budgets::On;
            assert_eq!(
                find(&text, b"a run here may spend 1,000, and the largest worker takes 800.").is_some(),
                visible
            );
            assert_eq!(find(&text, b"Agent spend too small.").is_some(), visible);
            assert!(find(&text, b"a worker was refused").is_some() || find(&text, b"A worker was refused").is_some());
            assert!(find(&text, b"its charter asks 1,000 turns,").is_some());
            if !visible {
                assert!(find(&text, "First run · No worker can take this. · waiting ".as_bytes()).is_some());
            }
        }
    }
}
