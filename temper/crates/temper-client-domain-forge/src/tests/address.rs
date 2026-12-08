use crate::address::{
    Address, ChatsFilter, Filter, GoalsFilter, Kind, ModelWay, Place, ProjectPage, Step, TasksView, WaitsFilter,
    WayKind, parse, parse_handed_preview, print as encode, print_dashboard, print_handed_preview, project_named,
    tasks_kind_cmp,
};
use jig_domain_contract::summary::Phase;

fn me() -> jig_client::contract::Me {
    use jig_client::contract::{DocumentText, Text};
    use skein_lib::List;
    let limits = crate::tests::fixtures::limits().client;
    let link = jig_client_protocol_link::Limits::new(limits.domain, limits.exchanges).unwrap();
    let mut me = jig_client_protocol_link::translate::documents::frame(
        jig_client_test_records::frame_two_projects_record(),
        &link,
    )
    .unwrap();
    let template = me.projects.get(0).unwrap().clone();
    me.projects = List::with_capacity(3);
    for (number, name) in [(2, b"Fabrig".as_slice()), (3, b"shop"), (7, b"tally")] {
        let mut row = template.clone();
        row.project = number;
        row.name = DocumentText::complete(Text::new(name.into(), 32).unwrap());
        me.projects.push(row).unwrap();
    }
    me
}

fn print(address: &Address) -> Box<[u8]> {
    encode(address, Some(&me())).expect("fixture has the project's name")
}

fn named(path: &[u8]) -> Address {
    let Place::Named { name, page } = parse(path) else { panic!("expected a named path: {path:?}") };
    page.at(project_named(&me(), &name).expect("fixture lists this name")).expect("page fits the project")
}

#[test]
fn the_preview_address_names_two_canonical_numbers_outside_navigation() {
    let rows: &[((u64, u64), &[u8])] = &[
        ((7, 9), b"/chats/7/files/9/preview"),
        ((0, 0), b"/chats/0/files/0/preview"),
        ((u64::MAX, u64::MAX), b"/chats/18446744073709551615/files/18446744073709551615/preview"),
    ];
    for &((task, number), path) in rows {
        let printed = print_handed_preview(task, number);
        assert_eq!(&*printed, path);
        assert_eq!(parse_handed_preview(&printed), Some((task, number)));
        assert_eq!(parse(&printed), Place::Missing);
        for suffix in [b"/".as_slice(), b"?name=whatever/else", b"/?task=12&file=3"] {
            let visit = skein_lib::bytes::concat(&[&printed, suffix]);
            assert_eq!(parse_handed_preview(&visit), Some((task, number)), "{visit:?}");
        }
    }
    for path in [
        b"/chats//files/9/preview".as_slice(),
        b"/chats/7/files//preview",
        b"/chats/7/files/9/",
        b"/chats/7/files/9/preview//",
        b"/chats/7/files/9/preview/more",
        b"/chats/7/files/9//preview",
        b"/chats/07/files/9/preview",
        b"/chats/7/files/09/preview",
        b"/chats/18446744073709551616/files/9/preview",
        b"/chats/7/files/18446744073709551616/preview",
        b"/chats/7/files/111111111111111111111/preview",
        b"/chats/+7/files/9/preview",
        b"/chats/7/files/%39/preview",
        b"/chats/\xff/files/9/preview",
        b"/Chats/7/files/9/preview",
        b"chats/7/files/9/preview",
    ] {
        assert_eq!(parse_handed_preview(path), None, "{path:?}");
    }
}

#[test]
fn each_project_page_round_trips_at_its_name() {
    use jig_client::contract::WaitKind;
    let project = 2;
    let pages: &[(Address, &[u8])] = &[
        (Address::Home { project }, b"/Fabrig"),
        (Address::Tasks { project, task: None, view: TasksView::all(), raw: false }, b"/Fabrig/tasks"),
        (Address::Tasks { project, task: Some(12), view: TasksView::all(), raw: true }, b"/Fabrig/tasks/12?raw"),
        (Address::Goals { project, filter: GoalsFilter::Live }, b"/Fabrig/goals?state=live"),
        (
            Address::Waits { project, filter: WaitsFilter { kind: Some(WaitKind::Turn), ..WaitsFilter::ALL } },
            b"/Fabrig/waits?kind=turn",
        ),
        (Address::Team { project, role: Some(52) }, b"/Fabrig/team?role=52"),
        (Address::Talk { project, task: 71 }, b"/Fabrig/talk/71"),
        (Address::WorkOverview { project }, b"/Fabrig/work"),
        (Address::Changes { project }, b"/Fabrig/changes"),
        (Address::Settings { project }, b"/Fabrig/settings"),
        (Address::Repositories { project }, b"/Fabrig/settings/repositories"),
        (Address::Models { project }, b"/Fabrig/settings/models"),
        (Address::Builders { project }, b"/Fabrig/settings/builders"),
        (Address::Role { project, charter: 4 }, b"/Fabrig/settings/roles/4"),
        (Address::Rule { project, kind: 2, number: 1 }, b"/Fabrig/settings/rules/2/1"),
        (Address::Ask { project }, b"/Fabrig/ask"),
        (Address::Tell { project }, b"/Fabrig/tell"),
        (Address::Adopt { project }, b"/Fabrig/adopt"),
    ];
    let me = me();
    for (address, path) in pages {
        let Place::Named { name, page } = parse(path) else { panic!("expected a named path: {path:?}") };
        assert_eq!(&*name, b"Fabrig");
        assert_eq!(page.at(project).as_ref(), Some(address));
        assert_eq!(encode(address, Some(&me)).as_deref(), Some(*path));
    }
    assert_eq!(project_named(&me, b"FABRIG"), Some(project));
}

#[test]
fn a_name_must_be_whole_and_listed_to_print_a_project_path() {
    let mut me = me();
    assert_eq!(encode(&Address::Home { project: 19 }, Some(&me)), None);
    assert_eq!(print_dashboard(19, Some(&me)), None);
    assert_eq!(encode(&Address::Home { project: 2 }, None), None);
    assert_eq!(print_dashboard(2, None), None);
    me.projects.get_mut(0).unwrap().name.cut = true;
    assert_eq!(encode(&Address::Home { project: 2 }, Some(&me)), None);
    assert_eq!(print_dashboard(2, Some(&me)), None);
    assert_eq!(project_named(&me, b"fabrig"), None);
}

#[test]
fn fixed_pages_still_print_without_any_project_names() {
    let pages: &[(Address, &[u8])] = &[
        (Address::Members, b"/deployment/members"),
        (Address::Remembered, b"/remembered"),
        (Address::Limits, b"/deployment/limits"),
        (Address::Inbox { filter: Filter::ALL }, b"/needs"),
        (Address::Inbox { filter: Filter { project: Some(2), ..Filter::ALL } }, b"/needs?project=2"),
        (Address::Chats { filter: ChatsFilter::All }, b"/chats"),
        (Address::Chat { task: 7 }, b"/chats/7"),
        (Address::Task { task: 9 }, b"/tasks/9"),
        (Address::AllHome, b"/home"),
    ];
    for (address, path) in pages {
        assert_eq!(encode(address, None).as_deref(), Some(*path));
        assert_eq!(parse(path), Place::Address(address.clone()));
    }
}

#[test]
fn each_inbox_filter_round_trips_through_its_query() {
    let filters: [(Filter, &[u8]); 9] = [
        (Filter { project: Some(3), ..Filter::ALL }, b"/shop/needs"),
        (Filter { kind: Some(Kind::Proposal), ..Filter::ALL }, b"/needs?kind=proposal"),
        (Filter { kind: Some(Kind::Question), ..Filter::ALL }, b"/needs?kind=question"),
        (Filter { kind: Some(Kind::Held), ..Filter::ALL }, b"/needs?kind=held"),
        (Filter { kind: Some(Kind::PersonTask), ..Filter::ALL }, b"/needs?kind=person-task"),
        (Filter { goal: Some(9), ..Filter::ALL }, b"/needs?goal=9"),
        (
            Filter { project: Some(3), kind: Some(Kind::PersonTask), goal: Some(9) },
            b"/shop/needs?kind=person-task&goal=9",
        ),
        (Filter { project: Some(u32::MAX), ..Filter::ALL }, b"/needs?project=4294967295"),
        (Filter { goal: Some(u64::MAX), ..Filter::ALL }, b"/needs?goal=18446744073709551615"),
    ];
    for (filter, path) in filters {
        let address = Address::Inbox { filter };
        assert_eq!(&*print(&address), path, "{filter:?}");
        if path.starts_with(b"/shop/") {
            assert_eq!(named(path), address, "{path:?}");
        } else {
            assert_eq!(parse(path), Place::Address(address), "{path:?}");
        }
    }
}

#[test]
fn the_inbox_prints_its_set_fields_in_one_order() {
    let filters: [(Filter, &[u8]); 2] =
        [(Filter::ALL, b"/needs"), (Filter { project: Some(3), goal: Some(9), ..Filter::ALL }, b"/shop/needs?goal=9")];
    for (filter, path) in filters {
        assert_eq!(&*print(&Address::Inbox { filter }), path, "{filter:?}");
    }
}

#[test]
fn a_named_inbox_takes_its_project_only_from_the_path() {
    let filter = Filter { project: Some(3), kind: Some(Kind::Question), goal: Some(9) };
    for path in [
        b"/SHOP/needs/?goal=9&project=3&kind=question".as_slice(),
        b"/shop/needs?kind=reply&goal=09&project=7&kind=question&goal=9&kind=held&goal=10",
    ] {
        let address = named(path);
        assert_eq!(address, Address::Inbox { filter });
        assert_eq!(address.project(), None, "Needs you still uses its numeric list filter for reads");
        assert_eq!(&*print(&address), b"/shop/needs?kind=question&goal=9");
    }
}

#[test]
fn another_pages_query_is_dropped() {
    for path in [b"/home".as_slice(), b"/home?x=1"] {
        assert_eq!(parse(path), Place::Address(Address::AllHome));
        assert_eq!(print(&Address::AllHome).as_ref(), b"/home");
    }
    assert_eq!(parse(b"/chats/7?x=1"), Place::Address(Address::Chat { task: 7 }));
    assert_eq!(named(b"/shop/ask?x=1"), Address::Ask { project: 3 });
}

#[test]
fn a_field_it_cannot_read_is_dropped() {
    let project = Filter { project: Some(3), ..Filter::ALL };
    let fields: &[(&[u8], Filter)] = &[
        (b"/needs?secret=s", Filter::ALL),
        (b"/needs?kind=reply&project=3", project),
        (b"/needs?kind=Question", Filter::ALL),
        (b"/needs?project=07", Filter::ALL),
        (b"/needs?project=4294967296", Filter::ALL),
        (b"/needs?goal=", Filter::ALL),
        (b"/needs?kind", Filter::ALL),
        (b"/needs?=3", Filter::ALL),
        (b"/needs?", Filter::ALL),
        (b"/needs?&&", Filter::ALL),
        (b"/needs?project=3&project=4", project),
        (b"/needs?project=x&project=4", Filter { project: Some(4), ..Filter::ALL }),
        (b"/needs?goal=9&project=3", Filter { goal: Some(9), ..project }),
        (b"/needs?goal=18446744073709551616", Filter::ALL),
        (b"/needs?kind=question=held", Filter::ALL),
        (b"/needs?kind=held&kind=question", Filter { kind: Some(Kind::Held), ..Filter::ALL }),
        (b"/needs?goal=x&goal=9&goal=10", Filter { goal: Some(9), ..Filter::ALL }),
        (b"/needs?kind=reply&kind=question", Filter { kind: Some(Kind::Question), ..Filter::ALL }),
    ];
    for &(path, filter) in fields {
        assert_eq!(parse(path), Place::Address(Address::Inbox { filter }), "{path:?}");
    }
}

#[test]
fn one_trailing_slash_is_ignored() {
    for (path, expected) in [
        (&b"/chats/7/"[..], Place::Address(Address::Chat { task: 7 })),
        (b"/home/", Place::Address(Address::AllHome)),
        (b"/chats/", Place::Address(Address::Chats { filter: ChatsFilter::All })),
        (b"/chats/7//", Place::Missing),
        (b"/shop/team/", Place::Named { name: b"shop".as_slice().into(), page: ProjectPage::Team { role: None } }),
        (b"/shop/ask/", Place::Named { name: b"shop".as_slice().into(), page: ProjectPage::Ask }),
        (b"/shop/ask//", Place::Missing),
    ] {
        assert_eq!(parse(path), expected, "{path:?}");
    }
}

#[test]
fn a_path_that_is_no_page_is_missing() {
    let paths: &[&[u8]] = &[
        b"/jig/v1/sign-in/link",
        b"/bundle/x",
        b"/test/panic",
        b"chats",
        b"/chats/x",
        b"/chats/newer",
        b"/shop/team/1",
        b"/tasks",
        b"/projects/2",
        b"/projects/2/work",
        b"/-x",
        b"/a%20b",
        b"/12",
        b"/abcdefghijklmnopqrstuvwxyz1234567",
        b"/fabrig/nowhere",
        b"/shop/goals/extra",
        b"/shop//ask",
        b"/shop/ask/extra",
        b"/shop/settings/configure",
        b"/shop/settings/roles/0",
        b"/shop/settings/roles/04",
        b"/shop/settings/roles/4294967296",
        b"/shop/settings/roles/4/extra",
        b"/shop/settings/rules/3/1",
        b"/shop/settings/rules/0/1",
        b"/shop/settings/rules/2/0",
        b"/shop/settings/rules/2/01",
        b"/shop/settings/rules/2",
        b"/shop/settings/rules/2/1/extra",
        b"/shop/board",
        b"/shop/adopt/x",
        b"//",
        b"/chats/%37",
        b"/home/1",
        b"/chats/abc",
        b"/chats/-1",
        b"/chats/99999999999999999999999999",
        b"/chats/1/extra",
        b"/chats/%zz",
        b"/chats//1",
        b"/tasks/x",
        b"/test/other",
        b"/test/panic/",
        b"/test/Panic",
    ];
    for path in paths {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}

#[test]
fn a_number_not_in_canonical_decimal_is_missing() {
    let paths: [&[u8]; 6] = [
        b"/shop/settings/roles/03",
        b"/chats/07",
        b"/chats/+7",
        b"/chats/-7",
        b"/chats/7a",
        b"/chats/123456789012345678901",
    ];
    for path in paths {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}

#[test]
fn each_number_spans_its_types_range() {
    let task = Place::Address(Address::Chat { task: u64::MAX });
    assert_eq!(parse(b"/chats/18446744073709551615"), task);
    assert_eq!(&*print(&Address::Chat { task: u64::MAX }), b"/chats/18446744073709551615");
    assert_eq!(parse(b"/chats/18446744073709551616"), Place::Missing);
    for (path, address) in [
        (b"/chats/0".as_slice(), Address::Chat { task: 0 }),
        (b"/chats/999", Address::Chat { task: 999 }),
        (b"/chats/4294967295", Address::Chat { task: 4_294_967_295 }),
        (b"/chats/4294967296", Address::Chat { task: 4_294_967_296 }),
        (b"/tasks/1", Address::Task { task: 1 }),
    ] {
        assert_eq!(parse(path), Place::Address(address), "{path:?}");
    }
}

#[test]
fn the_welcome_prints_and_parses_each_step() {
    for (step, path) in [
        (Step::Welcome, b"/welcome".as_slice()),
        (Step::WelcomeAsked, b"/welcome?at=welcome"),
        (Step::Forge { forge: None }, b"/welcome?at=forge"),
        (Step::Model { way: None }, b"/welcome?at=model"),
        (Step::Ready, b"/welcome?at=ready"),
    ] {
        let address = Address::Welcome { step };
        assert_eq!(&*print(&address), path);
        assert_eq!(parse(path), Place::Address(address));
    }
}
#[test]
fn a_welcome_query_it_cannot_read_opens_its_first_step() {
    for path in [b"/welcome?at=done".as_slice(), b"/welcome?x=1", b"/welcome?at=", b"/welcome?at=Forge"] {
        assert_eq!(parse(path), Place::Address(Address::Welcome { step: Step::Welcome }));
    }
    assert_eq!(
        parse(b"/welcome?x=1&at=model&at=forge"),
        Place::Address(Address::Welcome { step: Step::Model { way: None } })
    );
    // A first that doesn't read is dropped, and the next that reads is the step (client/web/addresses.md, 1).
    assert_eq!(
        parse(b"/welcome?at=done&at=forge"),
        Place::Address(Address::Welcome { step: Step::Forge { forge: None } })
    );
}

#[test]
fn all_model_way_addresses_print_and_read_including_the_welcome() {
    for (kind, path, welcome) in [
        (
            WayKind::SignIn,
            b"/accounts/connect?provider=17&way=sign-in".as_slice(),
            b"/welcome?at=model&provider=17&way=sign-in".as_slice(),
        ),
        (WayKind::Program, b"/accounts/connect?provider=17&way=program", b"/welcome?at=model&provider=17&way=program"),
        (WayKind::Key, b"/accounts/connect?provider=17&way=key", b"/welcome?at=model&provider=17&way=key"),
    ] {
        let way = Some(ModelWay { source: None, provider: 17, kind });
        for (address, expected) in
            [(Address::ConnectModel { way }, path), (Address::Welcome { step: Step::Model { way } }, welcome)]
        {
            assert_eq!(print(&address).as_ref(), expected);
            assert_eq!(parse(expected), Place::Address(address));
        }
    }
    assert_eq!(print(&Address::ConnectModel { way: None }).as_ref(), b"/accounts/connect");
}
#[test]
fn incomplete_or_unreadable_way_fields_are_dropped() {
    for path in [
        b"/accounts/connect?provider=17".as_slice(),
        b"/accounts/connect?way=key",
        b"/accounts/connect?provider=017&way=key",
        b"/accounts/connect?provider=4294967296&way=key",
        b"/accounts/connect?provider=17&way=unknown",
        b"/accounts/connect?other=17&way=key",
    ] {
        assert_eq!(parse(path), Place::Address(Address::ConnectModel { way: None }));
    }
    assert_eq!(
        parse(b"/welcome?at=model&provider=no&way=key"),
        Place::Address(Address::Welcome { step: Step::Model { way: None } })
    );
}

#[test]
fn connect_forge_prints_and_parses_its_choice() {
    use crate::address::Choice;
    for (forge, path) in [
        (None, b"/forges/connect".as_slice()),
        (Some(Choice::Forge(3)), b"/forges/connect?forge=3"),
        (Some(Choice::Forge(u16::MAX)), b"/forges/connect?forge=65535"),
        (Some(Choice::Elsewhere), b"/forges/connect?forge=elsewhere"),
    ] {
        let address = Address::ConnectForge { forge };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(parse(path), Place::Address(address));
    }
    assert_eq!(print(&Address::Forges).as_ref(), b"/forges");
    assert_eq!(parse(b"/forges"), Place::Address(Address::Forges));
}
#[test]
fn a_forge_choice_it_cannot_read_opens_choose() {
    for path in [
        b"/forges/connect?forge=unknown".as_slice(),
        b"/forges/connect?forge=65536",
        b"/forges/connect?forge=03",
        b"/forges/connect?forge=-1",
        b"/forges/connect?x=1",
    ] {
        assert_eq!(parse(path), Place::Address(Address::ConnectForge { forge: None }));
    }
    assert_eq!(
        parse(b"/forges/connect?forge=3&forge=4&x=1"),
        Place::Address(Address::ConnectForge { forge: Some(crate::address::Choice::Forge(3)) })
    );
    assert_eq!(
        parse(b"/forges/connect?forge=&forge=3"),
        Place::Address(Address::ConnectForge { forge: Some(crate::address::Choice::Forge(3)) })
    );
    assert_eq!(parse(b"/forges/3/github/setup"), Place::Missing);
}
#[test]
fn the_welcomes_forge_step_carries_its_choice() {
    for (forge, path) in [
        (Some(crate::address::Choice::Forge(3)), b"/welcome?at=forge&forge=3".as_slice()),
        (Some(crate::address::Choice::Elsewhere), b"/welcome?at=forge&forge=elsewhere"),
        (None, b"/welcome?at=forge"),
    ] {
        let address = Address::Welcome { step: Step::Forge { forge } };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(parse(path), Place::Address(address));
    }
    assert_eq!(
        parse(b"/welcome?forge=3&at=model"),
        Place::Address(Address::Welcome { step: Step::Model { way: None } })
    );
}

#[test]
fn a_return_source_is_printed_and_read_only_on_a_sign_in_way() {
    for base in [b"/accounts/connect?".as_slice(), b"/welcome?at=model&".as_slice()] {
        for (query, canonical) in [
            ("provider=1&way=sign-in&source=7", "provider=1&way=sign-in&source=7"),
            ("source=7&provider=1&way=sign-in", "provider=1&way=sign-in&source=7"),
            ("provider=1&way=sign-in&source=4294967295", "provider=1&way=sign-in&source=4294967295"),
            ("provider=1&way=sign-in&source=4294967296", "provider=1&way=sign-in"),
            ("provider=1&way=sign-in&source=07", "provider=1&way=sign-in"),
            ("provider=1&way=sign-in&source=bad", "provider=1&way=sign-in"),
            ("provider=1&way=key&source=7", "provider=1&way=key"),
            ("provider=1&way=program&source=7", "provider=1&way=program"),
        ] {
            let mut input = skein_lib::Writer::new(base.len().checked_add(query.len()).expect("query fits"));
            input.put(base).expect("base fits");
            input.put(query.as_bytes()).expect("query fits");
            let input = input.finish();
            let Place::Address(address) = parse(&input) else { panic!("known path") };
            assert_eq!(print(&address).strip_prefix(base).expect("same path"), canonical.as_bytes(), "{query}");
        }
    }
}

#[test]
fn chats_filters_and_new_chat_round_trip() {
    use crate::address::ChatsFilter as Chats;
    let cases: &[(Address, &[u8])] = &[
        (Address::Chats { filter: Chats::All }, b"/chats"),
        (Address::Chats { filter: Chats::Live }, b"/chats?state=live"),
        (Address::Chats { filter: Chats::Closed }, b"/chats?state=closed"),
        (Address::NewChat, b"/chats/new"),
    ];
    for (address, path) in cases {
        assert_eq!(print(address).as_ref(), *path);
        assert_eq!(parse(path), Place::Address(address.clone()));
    }
}

#[test]
fn a_tasks_state_query_reads_as_the_plain_address() {
    let address = Address::Task { task: 9 };
    for path in [
        b"/tasks/9?state=live".as_slice(),
        b"/tasks/9?state=closed&state=live&x=1",
        b"/tasks/9?state=nope",
        b"/tasks/9?state=closed",
    ] {
        assert_eq!(parse(path), Place::Address(address.clone()), "{path:?}");
    }
    assert_eq!(print(&address).as_ref(), b"/tasks/9");
}

#[test]
fn work_is_a_fixed_decimal_address_without_me() {
    for (path, task, canonical) in [
        (b"/work/9".as_slice(), 9, b"/work/9".as_slice()),
        (b"/work/9?raw&task=19", 9, b"/work/9"),
        (b"/work/9/", 9, b"/work/9"),
        (b"/work/0", 0, b"/work/0"),
        (b"/work/18446744073709551615/?state=live", u64::MAX, b"/work/18446744073709551615"),
    ] {
        let address = Address::Work { task };
        assert_eq!(parse(path), Place::Address(address.clone()), "{path:?}");
        assert_eq!(address.project(), None);
        assert_eq!(encode(&address, None).as_deref(), Some(canonical));
    }
}

#[test]
fn malformed_work_addresses_are_missing_not_project_pages() {
    for path in [
        b"/work".as_slice(),
        b"/work/",
        b"/work/tasks",
        b"/Work/tasks",
        b"/Work/9",
        b"/work/09",
        b"/work/+9",
        b"/work/-9",
        b"/work/%39",
        b"/work/18446744073709551616",
        b"/work/9/10",
        b"/work//9",
        b"/work/9//",
    ] {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
    assert_eq!(parse(b"/workbench"), Place::Named { name: b"workbench".as_slice().into(), page: ProjectPage::Home });
}

#[test]
fn chats_drop_each_unreadable_field_independently() {
    for (path, canonical) in [
        (b"/chats?state=nope".as_slice(), b"/chats".as_slice()),
        (b"/chats?x=1&state=live", b"/chats?state=live"),
        (b"/chats?x=1&state=nope", b"/chats"),
        (b"/chats?at=nope&state=closed", b"/chats?state=closed"),
        (b"/chats?state=nope&state=live&state=closed&at=nope&x=1", b"/chats?state=live"),
        (b"/chats?state=Live&at=Start", b"/chats"),
        (b"/chats?state=live=closed&x=1=nope", b"/chats"),
        (b"/chats?state&at&unknown=live", b"/chats"),
    ] {
        assert_eq!(parse(path), parse(canonical), "{path:?}");
    }
}

#[test]
fn public_paths_print_and_parse_both_ways() {
    use crate::address::{Public, print_public};
    for (page, path) in [
        (Public::Projects, b"/public".as_slice()),
        (Public::Board { project: 1 }, b"/public/projects/0000000000000001"),
        (Public::Task { project: 1, task: 10 }, b"/public/projects/0000000000000001/tasks/000000000000000a"),
        (Public::Landings { project: 1 }, b"/public/projects/0000000000000001/landings"),
        (
            Public::Landing { project: 1, task: u64::MAX },
            b"/public/projects/0000000000000001/landings/ffffffffffffffff",
        ),
    ] {
        assert_eq!(print_public(&page).as_ref(), path);
        assert_eq!(parse(path), Place::Public(page));
    }
}
#[test]
fn a_malformed_public_path_reads_as_public() {
    use crate::address::Public;
    for path in [
        b"/public/projects/123".as_slice(),
        b"/public/projects/ABCDEF0123456789",
        b"/public/projects/123456789abcdef",
        b"/public/projects/0123456789abcdef0",
        b"/public/projects/0123456789abcdef/extra",
        b"/public/projects/0123456789abcdef/",
        b"/public/projects//0123456789abcdef",
        b"/public/projects/0123456789abcdef?x=1",
        b"/public/projects/%610123456789abcd",
        b"/public/",
        b"/public?x=1",
        b"/public/projects/0123456789abcdef/landings/",
        b"/public/projects/0123456789abcdef/tasks/0123456789abcdef/extra",
    ] {
        assert_eq!(parse(path), Place::Public(Public::Projects), "{path:?}");
    }
}
#[test]
fn other_paths_read_as_before() {
    assert_eq!(parse(b"/publicx"), Place::Named { name: b"publicx".as_slice().into(), page: ProjectPage::Home });
    assert_eq!(parse(b"/publicx/projects/0123456789abcdef"), Place::Missing);
    assert_eq!(parse(b"/chats/7"), Place::Address(Address::Chat { task: 7 }));
    assert_eq!(parse(b"/needs"), Place::Address(Address::Inbox { filter: Filter::ALL }));
}

#[test]
fn a_neighbour_of_repositories_is_missing() {
    assert_eq!(parse(b"/shop/settings/other"), Place::Missing);
}

#[test]
fn new_chat_has_its_own_canonical_address() {
    for (path, address, canonical) in [
        (b"/chats/new".as_slice(), Address::NewChat, b"/chats/new".as_slice()),
        (b"/chats/new?x=1", Address::NewChat, b"/chats/new"),
        (b"/chats?at=start", Address::Chats { filter: ChatsFilter::All }, b"/chats"),
        (b"/chats?state=live&at=start", Address::Chats { filter: ChatsFilter::Live }, b"/chats?state=live"),
        (b"/chats/7", Address::Chat { task: 7 }, b"/chats/7"),
    ] {
        assert_eq!(parse(path), Place::Address(address.clone()), "{path:?}");
        assert_eq!(print(&address).as_ref(), canonical);
        assert_eq!(parse(canonical), Place::Address(address));
    }
    assert_eq!(parse(b"/chats/newer"), Place::Missing);
}

#[test]
fn goals_filter_is_its_query() {
    for (filter, path) in [
        (GoalsFilter::All, b"/shop/goals".as_slice()),
        (GoalsFilter::Needs, b"/shop/goals?state=needs"),
        (GoalsFilter::Live, b"/shop/goals?state=live"),
        (GoalsFilter::Ended, b"/shop/goals?state=ended"),
    ] {
        let address = Address::Goals { project: 3, filter };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(named(path), address);
    }
}

#[test]
fn goals_drops_unread_state_and_prints_the_canonical_address() {
    for (path, canonical) in [
        (b"/shop/goals?state=nope".as_slice(), b"/shop/goals".as_slice()),
        (b"/shop/goals?state=closed", b"/shop/goals"),
        (b"/shop/goals?state=Live", b"/shop/goals"),
        (b"/shop/goals?state=live=ended", b"/shop/goals"),
        (b"/shop/goals?state&unknown=value", b"/shop/goals"),
        (b"/shop/goals?state=nope&state=needs&state=ended", b"/shop/goals?state=needs"),
        (b"/shop/goals/?unknown=x&state=live", b"/shop/goals?state=live"),
    ] {
        let address = named(path);
        assert_eq!(print(&address).as_ref(), canonical, "{path:?}");
    }
}

#[test]
fn new_chat_drops_queries() {
    for path in [
        b"/chats/new".as_slice(),
        b"/chats/new?draft=1",
        b"/chats/new?x=1&draft=1&y=2",
        b"/chats/new?other=1",
        b"/chats/new?draft=0",
    ] {
        let Place::Address(address) = parse(path) else { panic!("NewChat address") };
        assert_eq!(address, Address::NewChat);
        assert_eq!(print(&address).as_ref(), b"/chats/new");
    }
}

#[test]
fn the_old_drafts_filter_canonicalizes_to_all() {
    let Place::Address(address) = parse(b"/chats?state=drafts") else { panic!("chats address") };
    assert_eq!(address, Address::Chats { filter: ChatsFilter::All });
    assert_eq!(print(&address).as_ref(), b"/chats");
}

#[test]
fn the_approval_page_reads_its_code_and_prints_it_shown() {
    let code = jig_client::ApprovalCode::parse(b"WDJBMJHT").unwrap();
    for (path, expected) in [
        (b"/terminal".as_slice(), Place::Approve { code: None }),
        (b"/terminal/", Place::Approve { code: None }),
        (b"/terminal?code=WDJB-MJHT", Place::Approve { code: Some(code) }),
        (b"/terminal?code=wdjbmjht", Place::Approve { code: Some(code) }),
        (b"/terminal?code=WDJB%20MJHT", Place::Approve { code: None }),
        (b"/terminal?code=wdjb mjht", Place::Approve { code: Some(code) }),
        (b"/terminal?code=AEIO", Place::Approve { code: None }),
        (b"/terminal?code=", Place::Approve { code: None }),
        (b"/terminal?x=1&code=WDJB-MJHT", Place::Approve { code: Some(code) }),
        (b"/terminal?code=AEIO&code=WDJB-MJHT", Place::Approve { code: Some(code) }),
        (b"/terminal?code=WDJB-MJHT&code=BCDF-GHJK", Place::Approve { code: Some(code) }),
        (b"/terminal?code=BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB", Place::Approve { code: None }),
        (b"/terminal/x", Place::Missing),
        (b"/terminals", Place::Named { name: b"terminals".as_slice().into(), page: ProjectPage::Home }),
    ] {
        assert_eq!(parse(path), expected, "{path:?}");
    }
    for (code, expected) in [(Some(code), b"/terminal?code=WDJB-MJHT".as_slice()), (None, b"/terminal")] {
        let path = crate::address::print_approve(code);
        assert_eq!(path.as_ref(), expected);
        assert_eq!(parse(&path), Place::Approve { code });
    }
}

#[test]
fn dashboard_hints_name_home_but_work_is_its_own_page() {
    let project = 2;
    let href = print_dashboard(project, Some(&me())).expect("listed project");
    assert_eq!(&*href, b"/Fabrig?view=dashboard");
    for path in [&*href, b"/Fabrig/?x=1&view=dashboard&state=live"] {
        assert_eq!(parse(path), Place::Named { name: b"Fabrig".as_slice().into(), page: ProjectPage::Dashboard });
        let address = named(path);
        assert_eq!(address, Address::Home { project });
        assert_eq!(print(&address).as_ref(), b"/Fabrig");
    }
    for path in [
        b"/Fabrig/work".as_slice(),
        b"/Fabrig/work?show=drafts",
        b"/Fabrig/work?show=other",
        b"/Fabrig/work?x=1",
        b"/Fabrig/work/?show=drafts",
        b"/Fabrig/work?show=other&x=1&show=drafts",
        b"/Fabrig/work?view=dashboard",
    ] {
        assert_eq!(parse(path), Place::Named { name: b"Fabrig".as_slice().into(), page: ProjectPage::Work });
        let address = named(path);
        assert_eq!(address, Address::WorkOverview { project });
        assert_eq!(print(&address).as_ref(), b"/Fabrig/work");
    }
    for path in [b"/Fabrig".as_slice(), b"/Fabrig?view=other", b"/Fabrig?review=dashboard", b"/Fabrig?view=dashboarded"]
    {
        assert_eq!(parse(path), Place::Named { name: b"Fabrig".as_slice().into(), page: ProjectPage::Home });
    }
    assert_eq!(named(b"/Fabrig/goals?view=dashboard"), Address::Goals { project, filter: GoalsFilter::All });
}

#[test]
fn tell_address_round_trips() {
    let address = Address::Tell { project: 3 };
    assert_eq!(named(b"/shop/tell"), address);
    assert_eq!(print(&address).as_ref(), b"/shop/tell");
}

#[test]
fn the_root_waits_for_home_unless_its_query_sets_an_inbox_field() {
    for path in [b"/".as_slice(), b"/?x=1", b"/?kind=reply"] {
        assert_eq!(parse(path), Place::Root, "{path:?}");
    }
    let inbox = Address::Inbox { filter: Filter { kind: Some(Kind::Question), goal: Some(9), ..Filter::ALL } };
    assert_eq!(parse(b"/?kind=question&goal=9"), Place::Address(inbox.clone()));
    assert_eq!(print(&inbox).as_ref(), b"/needs?kind=question&goal=9");
    for path in [b"/needs".as_slice(), b"/needs/"] {
        assert_eq!(parse(path), Place::Address(Address::Inbox { filter: Filter::ALL }));
    }
}

const WAITS_PROJECT: u32 = 3;
const MAX_DUE_SECONDS: u32 = 2_592_000; // waits.md, 1: thirty days.

#[test]
fn waits_filters_round_trip_alone_and_together() {
    use crate::WaitsFilter;
    use jig_client::contract::WaitKind;
    for (filter, path) in [
        (WaitsFilter::ALL, b"/shop/waits".as_slice()),
        (WaitsFilter { kind: Some(WaitKind::SignOff), ..WaitsFilter::ALL }, b"/shop/waits?kind=sign-off"),
        (WaitsFilter { mine: true, ..WaitsFilter::ALL }, b"/shop/waits?mine=1"),
        (WaitsFilter { due: Some(3600), ..WaitsFilter::ALL }, b"/shop/waits?due=3600"),
        (
            WaitsFilter { kind: Some(WaitKind::SignOff), mine: true, due: Some(3600) },
            b"/shop/waits?kind=sign-off&mine=1&due=3600",
        ),
        (WaitsFilter { due: Some(1), ..WaitsFilter::ALL }, b"/shop/waits?due=1"),
        (WaitsFilter { due: Some(MAX_DUE_SECONDS), ..WaitsFilter::ALL }, b"/shop/waits?due=2592000"),
    ] {
        let address = Address::Waits { project: WAITS_PROJECT, filter };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(named(path), address);
    }
}

#[test]
fn waits_drops_bad_query_fields_without_dropping_valid_ones() {
    use crate::WaitsFilter;
    let expected = Address::Waits { project: WAITS_PROJECT, filter: WaitsFilter { mine: true, ..WaitsFilter::ALL } };
    for path in
        [b"/shop/waits?kind=other&mine=1".as_slice(), b"/shop/waits?due=0&mine=1", b"/shop/waits?due=2592001&mine=1"]
    {
        assert_eq!(named(path), expected, "{path:?}");
    }
}

#[test]
fn tasks_address_alias_takes_the_first_valid_task_and_the_path_wins() {
    for (input, task, canonical) in [
        (b"/Fabrig/tasks".as_slice(), None, b"/Fabrig/tasks".as_slice()),
        (b"/Fabrig/tasks?task=19", Some(19), b"/Fabrig/tasks/19"),
        (b"/Fabrig/tasks?task=019&task=18446744073709551616", None, b"/Fabrig/tasks"),
        (b"/Fabrig/tasks?task=no&other=1&task=19&task=20", Some(19), b"/Fabrig/tasks/19"),
        (b"/Fabrig/tasks/19?task=20", Some(19), b"/Fabrig/tasks/19"),
        (b"/Fabrig/tasks/18446744073709551615/", Some(u64::MAX), b"/Fabrig/tasks/18446744073709551615"),
    ] {
        let address = Address::Tasks { project: 2, task, view: TasksView::all(), raw: false };
        assert_eq!(named(input), address);
        assert_eq!(print(&address).as_ref(), canonical);
        assert_eq!(named(canonical), address);
    }
    for path in [b"/Fabrig/tasks/019?task=19".as_slice(), b"/Fabrig/tasks/18446744073709551616", b"/Fabrig/tasks/19/20"]
    {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}

#[test]
fn tasks_addresses_keep_only_bare_raw_on_a_detail() {
    for (input, canonical, raw) in [
        (b"/tally/tasks/19?kind=job&raw".as_slice(), b"/tally/tasks/19?kind=job&raw".as_slice(), true),
        (
            b"/tally/tasks/19?raw&order=kind&state=waiting&kind=job&raw",
            b"/tally/tasks/19?kind=job&state=waiting&raw",
            true,
        ),
        (b"/tally/tasks?task=19&order=recent&raw&state=waiting", b"/tally/tasks/19?state=waiting&raw", true),
        (b"/tally/tasks/19?raw=1&raw=&%72aw", b"/tally/tasks/19", false),
        (b"/tally/tasks?raw&task=019", b"/tally/tasks", false),
    ] {
        let address @ Address::Tasks { raw: mode, .. } = named(input) else {
            panic!("a Tasks address: {input:?}");
        };
        assert_eq!(mode, raw, "{input:?}");
        assert_eq!(print(&address).as_ref(), canonical);
        assert_eq!(named(canonical), address);
    }
}

#[test]
fn the_full_task_address_does_not_take_raw() {
    let address = Address::Task { task: 19 };
    assert_eq!(parse(b"/tasks/19?raw"), Place::Address(address.clone()));
    assert_eq!(print(&address).as_ref(), b"/tasks/19");
}

#[test]
fn tasks_view_round_trips_picks_in_kind_and_state_order() {
    let input =
        b"/Fabrig/tasks/41?kind=job&order=recent&state=running&kind=review%2fqa%20%26%2b%3d%25&state=stuck&kind=z";
    let canonical = b"/Fabrig/tasks/41?kind=review%2Fqa%20%26%2B%3D%25&kind=z&kind=job&state=stuck&state=running";
    let view = TasksView {
        kinds: Box::new([b"review/qa &+=%".as_slice().into(), b"z".as_slice().into(), b"job".as_slice().into()]),
        states: Box::new([Phase::Stuck, Phase::Running]),
    };
    assert!(tasks_kind_cmp(b"review/qa &+=%", b"z").is_lt());
    assert!(tasks_kind_cmp(b"z", b"job").is_lt());
    let address = Address::Tasks { project: 2, task: Some(41), view, raw: false };
    assert_eq!(named(input), address);
    assert_eq!(print(&address).as_ref(), canonical);
    assert_eq!(named(canonical), address);
}

#[test]
fn tasks_view_drops_unreadable_fields_and_takes_each_pick_once() {
    let view = TasksView { kinds: Box::new([b"alpha".as_slice().into()]), states: Box::new([Phase::Waiting]) };
    let address = Address::Tasks { project: 2, task: None, view, raw: false };
    assert_eq!(
        named(b"/Fabrig/tasks?kind=&kind=%&kind=%2&kind=%XZ&unknown=1&state=waiting&kind=alpha&order=no&state=live&kind=%61lpha&state=waiting&order=kind&order=recent"),
        address
    );
    assert_eq!(print(&address).as_ref(), b"/Fabrig/tasks?kind=alpha&state=waiting");
    assert_eq!(
        named(b"/Fabrig/tasks?kind=&kind=%&state=live&order=state&extra=1"),
        Address::Tasks { project: 2, task: None, view: TasksView::all(), raw: false }
    );
}

#[test]
fn saved_finding_links_return_to_their_needs_list() {
    let filter = Filter { project: Some(3), goal: Some(9), kind: None };
    for path in
        [b"/needs/finding/3/8?project=3&kind=finding&goal=9".as_slice(), b"/needs?project=3&kind=finding&goal=9"]
    {
        assert_eq!(parse(path), Place::Address(Address::Inbox { filter }));
    }
    assert_eq!(named(b"/shop/needs/finding/3/8?kind=finding&goal=9"), Address::Inbox { filter });
}

#[test]
fn needs_details_round_trip_with_their_list_filter() {
    use crate::address::{InboxDetail, NeedKey, TaskNeed};
    const FILTERED_QUESTION: &[u8] = b"/needs/42?project=3&kind=question&goal=9&at=question-8";
    const FILTERED_DECISION: &[u8] = b"/needs/decided/8?project=3&kind=question&goal=9";
    let all = Filter::ALL;
    let filtered = Filter { project: Some(3), kind: Some(Kind::Question), goal: Some(9) };
    let cases: &[(Filter, InboxDetail, &[u8])] = &[
        (all, InboxDetail::Need(NeedKey::Task { task: 42, at: None }), b"/needs/42"),
        (filtered, InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Question(8)) }), FILTERED_QUESTION),
        (
            all,
            InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Words(u64::MAX)) }),
            b"/needs/42?at=words-18446744073709551615",
        ),
        (
            all,
            InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Proposal(8)) }),
            b"/needs/42?at=proposal-8",
        ),
        (all, InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Held) }), b"/needs/42?at=held"),
        (
            all,
            InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::PersonTask) }),
            b"/needs/42?at=person-task",
        ),
        (all, InboxDetail::Need(NeedKey::Approval(42)), b"/needs/approval/42"),
        (all, InboxDetail::Need(NeedKey::Stock(3)), b"/needs/stock/3"),
        (all, InboxDetail::Need(NeedKey::PartyProposal { party: 42, number: 8 }), b"/needs/proposal/42/8"),
        (
            all,
            InboxDetail::Need(NeedKey::Follow { project: 3, follow: 8, after: [0xab; 32] }),
            b"/needs/follow/3/8/abababababababababababababababababababababababababababababababab",
        ),
        (all, InboxDetail::Decided { number: 8, project: Some(3) }, b"/needs/decided/8?in=3"),
        (all, InboxDetail::Decided { number: 8, project: None }, b"/needs/decided/8"),
        (filtered, InboxDetail::Decided { number: 8, project: None }, FILTERED_DECISION),
    ];
    for (filter, detail, path) in cases {
        let address = Address::InboxDetail { filter: *filter, detail: *detail };
        assert_eq!(&*encode(&address, None).unwrap(), *path);
        assert_eq!(parse(path), Place::Address(address));
    }

    for (read, printed) in [
        (
            b"/needs/42?at=question-8&goal=9&kind=unknown&project=03&kind=question&project=3&project=4".as_slice(),
            FILTERED_QUESTION,
        ),
        (b"/needs/decided/8?in=3&goal=9&project=3&kind=question", FILTERED_DECISION),
    ] {
        let Place::Address(address) = parse(read) else { panic!("expected a detail: {read:?}") };
        assert_eq!(&*encode(&address, None).unwrap(), printed);
    }
}

#[test]
fn named_need_keys_round_trip_with_filters_and_keep_legacy_identity() {
    use crate::address::{InboxDetail, NeedKey, TaskNeed};
    let filter = Filter { project: Some(3), kind: Some(Kind::Question), goal: Some(9) };
    let cases: &[(InboxDetail, &[u8], &[u8])] = &[
        (
            InboxDetail::Need(NeedKey::Task { task: 42, at: None }),
            b"/needs/42?project=3&kind=question&goal=9",
            b"/shop/needs/42?kind=question&goal=9",
        ),
        (
            InboxDetail::Need(NeedKey::Task { task: 42, at: Some(TaskNeed::Question(8)) }),
            b"/needs/42?project=3&kind=question&goal=9&at=question-8",
            b"/shop/needs/42?kind=question&goal=9&at=question-8",
        ),
        (
            InboxDetail::Need(NeedKey::Approval(42)),
            b"/needs/approval/42?project=3&kind=question&goal=9",
            b"/shop/needs/approval/42?kind=question&goal=9",
        ),
        (
            InboxDetail::Need(NeedKey::Stock(3)),
            b"/needs/stock/3?project=3&kind=question&goal=9",
            b"/shop/needs/stock/3?kind=question&goal=9",
        ),
        (
            InboxDetail::Need(NeedKey::PartyProposal { party: 42, number: 8 }),
            b"/needs/proposal/42/8?project=3&kind=question&goal=9",
            b"/shop/needs/proposal/42/8?kind=question&goal=9",
        ),
        (
            InboxDetail::Need(NeedKey::Follow { project: 3, follow: 8, after: [0xab; 32] }),
            b"/needs/follow/3/8/abababababababababababababababababababababababababababababababab?project=3&kind=question&goal=9",
            b"/shop/needs/follow/3/8/abababababababababababababababababababababababababababababababab?kind=question&goal=9",
        ),
        (
            InboxDetail::Decided { project: None, number: 8 },
            b"/needs/decided/8?project=3&kind=question&goal=9",
            b"/shop/needs/decided/8?kind=question&goal=9",
        ),
    ];
    for &(detail, legacy, path) in cases {
        let address = Address::InboxDetail { filter, detail };
        assert_eq!(parse(legacy), Place::Address(address.clone()));
        assert_eq!(named(path), address);
        assert_eq!(&*print(&address), path);
    }
}

#[test]
fn a_named_decision_checks_in_against_its_resolved_project() {
    let matching = b"/shop/needs/decided/8?project=7&in=3";
    let address = named(matching);
    assert_eq!(address, named(b"/shop/needs/decided/8"));
    assert_eq!(&*print(&address), b"/shop/needs/decided/8");
    let conflicting = b"/shop/needs/decided/8?project=7&in=7";
    let Place::Named { name, page } = parse(conflicting) else { panic!("the name must resolve first") };
    assert_eq!(page.at(project_named(&me(), &name).unwrap()), None);
    assert_eq!(parse(b"/shop/needs/decided/8?in=03"), Place::Missing);
}

#[test]
fn malformed_need_keys_are_not_bare_tasks_or_other_places() {
    let cases: &[&[u8]] = &[
        b"/needs/042",
        b"/needs/42?at",
        b"/needs/42?at=unknown",
        b"/needs/42?at=question-08",
        b"/needs/42?at=words-18446744073709551616",
        b"/needs/approval/42/8",
        b"/needs/finding/4294967296/8",
        b"/needs/proposal//8",
        b"/needs/follow/3/8/abc",
        b"/needs/decided/8?in=03",
        b"/needs/decided/8?project=3&in=7",
        b"/needs/decided/8?project=3&in=03",
        b"/needs/follow/3/8/ABababababababababababababababababababababababababababababababab",
    ];
    for path in cases {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}
