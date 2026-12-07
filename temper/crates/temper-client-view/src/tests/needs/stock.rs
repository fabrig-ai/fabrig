//! The stock notice from the approvals watch (temper/docs/design/client/pages/needs-you.md, 1).
use super::{Address, Filter, NeedKey, Role, Wall, f, has, look, main, need_address, press, styled, went};
use f::needs::{STOCK_LINE, STOCK_SHORT, approval_needs, approval_row, stock_need};
use jig_client::{Family, Up, contract as c};
use skein_lib::List;
use temper_client_domain::{self as d, address::Kind, pages::Act};
use temper_client_protocol_wire::{self as wire, v1 as w};

fn page(address: Address) -> f::ReadPage {
    let mut page = f::ReadPage::new(address);
    let mut me = page.root.pages().me(page.root.client()).unwrap().clone();
    me.projects.get_mut(0).unwrap().name = f::roots::fixture_me(b"acme").projects.get(0).unwrap().name.clone();
    page.up(Up::Watched { watch: page.me.unwrap(), event: c::WatchEvent::Delivered(c::Delivery::Me(Box::new(me))) });
    page.refresh_inbox();
    let queries: Vec<_> = page
        .reads
        .iter()
        .filter_map(|(read, what)| if let c::Read::Inbox { .. } = what { Some(*read) } else { None })
        .collect();
    for read in queries {
        page.answer(
            read,
            c::ReadResult::Value(c::ReadValue::Inbox(Box::new(c::InboxPage {
                rows: List::with_capacity(0),
                selection: None,
                before: None,
                after: None,
                cut: false,
            }))),
        );
    }
    page
}

fn deliver(page: &mut f::ReadPage, stock: List<w::StockNeed>, role_files: List<w::RoleFileNeed>) {
    let watch = page.approvals.unwrap();
    let document =
        w::Approvals { rows: List::with_capacity(0), more: 0, follows: List::with_capacity(0), stock, role_files };
    page.up(Up::FamilyDelivered {
        watch,
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: wire::approvals(&document) },
        digest: [0; 32],
    });
}

fn deliver_stock(page: &mut f::ReadPage) {
    deliver(page, List::from_boxed(Box::new([stock_need(f::PROJECT, f::NOW)])), List::with_capacity(0));
}

#[test]
fn a_stock_need_names_the_fault_and_only_opens_settings() {
    let mut page = page(Address::Inbox { filter: Filter::ALL });
    deliver_stock(&mut page);
    let mut list = f::browser_page_view(&page.root);
    let short = f::find(list.tree(), Role::Link, STOCK_SHORT).expect("stock row");
    let detail = need_address(Filter::ALL, NeedKey::Stock(f::PROJECT));
    assert_eq!(
        crate::act(&mut list, short, skein_ui::Act::Press),
        Some(d::Action::Pages(Act::Go { address: detail.clone() }))
    );
    went(&mut page.root, detail);

    let mut view = f::browser_page_view(&page.root);
    assert_eq!(styled(&view, look::NEED_KIND).name.as_deref(), Some(b"the stock".as_slice()));
    assert_eq!(styled(&view, look::NEED_FROM).name.as_deref(), Some("acme · the stock · under 1 min".as_bytes()));
    assert!(f::find(view.tree(), Role::Heading { level: 1 }, STOCK_SHORT).is_some());
    assert_eq!(styled(&view, look::ASK_CONTEXT).name.as_deref(), Some(STOCK_LINE));
    assert!(!has(&view, b"Overdue"));
    assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
    let body = styled(&view, look::NEED_BODY);
    let acts = super::super::inbox::subtree(
        view.tree(),
        view.tree().nodes().iter().position(|node| node.id == body.id).unwrap(),
    );
    assert_eq!(acts.iter().filter(|node| node.binding.is_some()).count(), 1);
    assert_eq!(styled(&view, look::RECOMMENDED).name.as_deref(), Some(b"Open".as_slice()));
    assert_eq!(
        press(&mut view, b"Open"),
        d::Action::Pages(Act::Go { address: Address::Settings { project: f::PROJECT } })
    );
}

#[test]
fn stock_needs_share_the_approvals_order_and_project_filter() {
    use skein_lib::Duration;
    const GOAL: u64 = 20;
    let first = d::forge::approvals::Row {
        title: b"Earlier change".as_slice().into(),
        since: Wall::from_nanos(Duration::from_secs(1).as_nanos()),
        ..approval_row()
    };
    let last = d::forge::approvals::Row {
        task: first.task + 1,
        title: b"Later change".as_slice().into(),
        since: Wall::from_nanos(Duration::from_secs(3).as_nanos()),
        ..approval_row()
    };
    let stock = stock_need(f::PROJECT, Wall::from_nanos(Duration::from_secs(2).as_nanos()));
    let ordered: &[&[u8]] = &[b"Approve Earlier change on Forgejo", STOCK_SHORT, b"Approve Later change on Forgejo"];
    for (filter, expected) in [
        (Filter::ALL, ordered),
        (Filter { project: Some(f::PROJECT), ..Filter::ALL }, ordered),
        (Filter { project: Some(f::SECOND_PROJECT), ..Filter::ALL }, &[]),
        (Filter { kind: Some(Kind::Question), ..Filter::ALL }, &[]),
        (Filter { goal: Some(GOAL), ..Filter::ALL }, &[]),
    ] {
        let mut page = page(Address::Inbox { filter });
        approval_needs(&mut page.root, &[first.clone(), last.clone()], 0, &[], core::slice::from_ref(&stock));
        let view = f::browser_page_view(&page.root);
        let names: Vec<_> = main(&view)
            .iter()
            .filter(|node| node.styles.as_slice().contains(&look::NEED_ROW))
            .map(|node| node.name.as_deref().unwrap())
            .collect();
        assert_eq!(names, expected, "{filter:?}");
    }
}

#[test]
fn a_milestones_needs_do_not_include_the_project_stock() {
    const MILESTONE: u64 = 21;
    let mut page = page(Address::Inbox { filter: Filter { goal: Some(MILESTONE), ..Filter::ALL } });
    let mut task = f::task::document();
    task.chip.task = MILESTONE;
    task.chip.details.details.executor =
        c::Executor::Procedure { connector: jig_client::shapes::RECURRING, code: jig_client::shapes::GATHERING };
    let read = page.reads.iter().find(|(_, read)| *read == c::Read::Task { task: MILESTONE }).unwrap().0;
    page.answer(read, c::ReadResult::Value(c::ReadValue::Task(Box::new(task))));
    deliver_stock(&mut page);
    assert!(!has(&f::browser_page_view(&page.root), STOCK_SHORT));
}

#[test]
fn a_stock_need_goes_with_its_approvals_row() {
    let mut page = page(Address::Inbox { filter: Filter::ALL });
    deliver_stock(&mut page);
    deliver(&mut page, List::with_capacity(0), List::with_capacity(0));
    assert!(!has(&f::browser_page_view(&page.root), STOCK_SHORT));
}

#[test]
fn needs_you_names_each_kind_of_refused_role_act() {
    const PATH: &[u8] = b".temper/roles/triager.toml";
    const COMMIT: &[u8] = b"123456789abcde123456789abcde123456789abc";
    const WHY: &[u8] = b"not offered";
    const ONE_NOTICE: usize = 1; // Each test delivery names one refused role act.
    let mut page = page(Address::Inbox { filter: Filter::ALL });
    for (act, expected) in [
        (w::RoleFileAct::Start, b".temper/roles/triager.toml at 123456789abc: its role didn't start: not offered. temper tries again at the next period or landing".as_slice()),
        (w::RoleFileAct::Change, b".temper/roles/triager.toml at 123456789abc: its role didn't change: not offered. temper tries again at the next period or landing"),
        (w::RoleFileAct::End, b".temper/roles/triager.toml at 123456789abc: its role didn't end: not offered. temper tries again at the next period or landing"),
    ] {
        let notice = w::RoleFileNeed { project: f::PROJECT, path: PATH.into(), act, commit: COMMIT.into(), words: WHY.into(), since: f::NOW.as_nanos() };
        deliver(&mut page, List::with_capacity(0), List::from_boxed(Box::new([notice])));
        let view = f::browser_page_view(&page.root);
        assert_eq!(main(&view).iter().filter(|node| node.role == Role::Paragraph && node.name.as_deref() == Some(expected)).count(), ONE_NOTICE, "{expected:?}");
    }
}

#[test]
fn home_previews_the_stock_notice_without_task_controls() {
    let mut page = page(Address::AllHome);
    deliver_stock(&mut page);
    let mut view = f::browser_page_view(&page.root);
    assert_eq!(styled(&view, look::ASK_QUESTION).name.as_deref(), Some(STOCK_SHORT));
    assert_eq!(styled(&view, look::ASK_CONTEXT).name.as_deref(), Some(STOCK_LINE));
    assert!(f::find(view.tree(), Role::Button, b"Later").is_none());
    assert_eq!(
        press(&mut view, b"Open"),
        d::Action::Pages(Act::Go { address: Address::Settings { project: f::PROJECT } })
    );
}
