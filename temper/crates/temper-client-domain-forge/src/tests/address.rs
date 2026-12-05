use crate::address::{
    Address, ChatsFilter, Filter, GoalsFilter, Kind, ModelWay, Place, Step, TasksOrder, TasksView, WayKind, WorkFilter,
    parse, print, tasks_kind_cmp,
};
use jig_domain_contract::summary::Phase;

#[test]
fn each_page_round_trips_through_its_path() {
    let pages: [(Address, &[u8]); 41] = [
        (Address::Work { project: 3, filter: WorkFilter::All }, b"/projects/3/work"),
        (Address::Members, b"/deployment/members"),
        (Address::Remembered, b"/remembered"),
        (Address::Limits, b"/deployment/limits"),
        (Address::Inbox { filter: Filter::ALL }, b"/needs"),
        (Address::Chats { filter: ChatsFilter::All }, b"/chats"),
        (Address::Chat { task: 7 }, b"/chats/7"),
        (Address::Task { task: 7 }, b"/tasks/7"),
        (Address::Team { project: 7, role: None }, b"/projects/7/team"),
        (Address::Team { project: 7, role: Some(52) }, b"/projects/7/team?role=52"),
        (Address::Team { project: 7, role: Some(u64::MAX) }, b"/projects/7/team?role=18446744073709551615"),
        (Address::Team { project: 0, role: None }, b"/projects/0/team"),
        (Address::Team { project: 3, role: None }, b"/projects/3/team"),
        (Address::Team { project: u32::MAX, role: None }, b"/projects/4294967295/team"),
        (Address::Changes { project: 0 }, b"/projects/0/changes"),
        (Address::Changes { project: 3 }, b"/projects/3/changes"),
        (Address::Changes { project: u32::MAX }, b"/projects/4294967295/changes"),
        (Address::Home { project: 0 }, b"/projects/0"),
        (Address::AllHome, b"/home"),
        (Address::Home { project: u32::MAX }, b"/projects/4294967295"),
        (Address::Settings { project: 0 }, b"/projects/0/settings"),
        (Address::Settings { project: u32::MAX }, b"/projects/4294967295/settings"),
        (Address::Home { project: 3 }, b"/projects/3"),
        (Address::Goals { project: 0, filter: GoalsFilter::All }, b"/projects/0/goals"),
        (Address::Goals { project: u32::MAX, filter: GoalsFilter::All }, b"/projects/4294967295/goals"),
        (Address::Goals { project: 3, filter: GoalsFilter::All }, b"/projects/3/goals"),
        (Address::Settings { project: 3 }, b"/projects/3/settings"),
        (Address::Models { project: 0 }, b"/projects/0/settings/models"),
        (Address::Models { project: 3 }, b"/projects/3/settings/models"),
        (Address::Models { project: u32::MAX }, b"/projects/4294967295/settings/models"),
        (Address::Builders { project: 0 }, b"/projects/0/settings/builders"),
        (Address::Builders { project: 3 }, b"/projects/3/settings/builders"),
        (Address::Builders { project: u32::MAX }, b"/projects/4294967295/settings/builders"),
        (Address::Role { project: 3, charter: 4 }, b"/projects/3/settings/roles/4"),
        (Address::Rule { project: 3, kind: 2, number: 1 }, b"/projects/3/settings/rules/2/1"),
        (Address::Rule { project: 0, kind: 1, number: 7 }, b"/projects/0/settings/rules/1/7"),
        (Address::Repositories { project: 3 }, b"/projects/3/settings/repositories"),
        (Address::Adopt { project: 3 }, b"/projects/3/adopt"),
        (Address::Ask { project: 0 }, b"/projects/0/ask"),
        (Address::Ask { project: u32::MAX }, b"/projects/4294967295/ask"),
        (Address::Ask { project: 3 }, b"/projects/3/ask"),
    ];
    for (address, path) in pages {
        assert_eq!(&*print(&address), path, "{address:?}");
        assert_eq!(parse(path), Place::Address(address), "{path:?}");
    }
}

#[test]
fn each_inbox_filter_round_trips_through_its_query() {
    let filters: [(Filter, &[u8]); 9] = [
        (Filter { project: Some(3), ..Filter::ALL }, b"/needs?project=3"),
        (Filter { kind: Some(Kind::Proposal), ..Filter::ALL }, b"/needs?kind=proposal"),
        (Filter { kind: Some(Kind::Question), ..Filter::ALL }, b"/needs?kind=question"),
        (Filter { kind: Some(Kind::Held), ..Filter::ALL }, b"/needs?kind=held"),
        (Filter { kind: Some(Kind::PersonTask), ..Filter::ALL }, b"/needs?kind=person-task"),
        (Filter { goal: Some(9), ..Filter::ALL }, b"/needs?goal=9"),
        (
            Filter { project: Some(3), kind: Some(Kind::PersonTask), goal: Some(9) },
            b"/needs?project=3&kind=person-task&goal=9",
        ),
        (Filter { project: Some(u32::MAX), ..Filter::ALL }, b"/needs?project=4294967295"),
        (Filter { goal: Some(u64::MAX), ..Filter::ALL }, b"/needs?goal=18446744073709551615"),
    ];
    for (filter, path) in filters {
        let address = Address::Inbox { filter };
        assert_eq!(&*print(&address), path, "{filter:?}");
        assert_eq!(parse(path), Place::Address(address), "{path:?}");
    }
}

#[test]
fn the_inbox_prints_its_set_fields_in_one_order() {
    let filters: [(Filter, &[u8]); 2] = [
        (Filter::ALL, b"/needs"),
        (Filter { project: Some(3), goal: Some(9), ..Filter::ALL }, b"/needs?project=3&goal=9"),
    ];
    for (filter, path) in filters {
        assert_eq!(&*print(&Address::Inbox { filter }), path, "{filter:?}");
    }
}

#[test]
fn another_pages_query_is_dropped() {
    for path in [b"/home".as_slice(), b"/home?x=1"] {
        assert_eq!(parse(path), Place::Address(Address::AllHome));
        assert_eq!(print(&Address::AllHome).as_ref(), b"/home");
    }
    assert_eq!(parse(b"/chats/7?x=1"), Place::Address(Address::Chat { task: 7 }));
    assert_eq!(parse(b"/projects/3/ask?x=1"), Place::Address(Address::Ask { project: 3 }));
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
        (b"/projects/3/team/", Place::Address(Address::Team { project: 3, role: None })),
        (b"/projects/3/ask/", Place::Address(Address::Ask { project: 3 })),
        (b"/projects/3/ask//", Place::Missing),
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
        b"/robots.txt",
        b"chats",
        b"/chats/x",
        b"/chats/newer",
        b"/projects/3/team/1",
        b"/tasks",
        b"/projects/01",
        b"/projects/1/other",
        b"/projects/99999999999",
        b"/projects/4294967296",
        b"/projects/4294967296/settings",
        b"/projects/01/settings",
        b"/projects/01/goals",
        b"/projects/4294967296/goals",
        b"/projects/x/goals",
        b"/projects/3/goals/extra",
        b"/projects/99999999999/settings",
        b"/projects/4294967296/ask",
        b"/projects/01/ask",
        b"/projects/x/ask",
        b"/projects//ask",
        b"/projects/-1/ask",
        b"/projects/+1/ask",
        b"/projects/3/ask/extra",
        b"/projects/3/settings/configure",
        b"/projects/3/settings/roles/0",
        b"/projects/3/settings/roles/04",
        b"/projects/3/settings/roles/4294967296",
        b"/projects/3/settings/roles/4/extra",
        b"/projects/3/settings/rules/3/1",
        b"/projects/3/settings/rules/0/1",
        b"/projects/3/settings/rules/2/0",
        b"/projects/3/settings/rules/2/01",
        b"/projects/3/settings/rules/2",
        b"/projects/3/settings/rules/2/1/extra",
        b"/projects/1/board",
        b"/projects/3/adopt/x",
        b"//",
        b"/chats/%37",
        b"/nowhere",
        b"/home/1",
        b"/chats/abc",
        b"/chats/-1",
        b"/chats/99999999999999999999999999",
        b"/chats/1/extra",
        b"/chats/%zz",
        b"/chats//1",
        b"/tasks/x",
        b"/projects/x/adopt",
        b"/projects//adopt",
        b"/CHATS",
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
    let paths: [&[u8]; 6] =
        [b"/projects/03/team", b"/chats/07", b"/chats/+7", b"/chats/-7", b"/chats/7a", b"/chats/123456789012345678901"];
    for path in paths {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}

#[test]
fn each_number_spans_its_types_range() {
    let task = Place::Address(Address::Chat { task: u64::MAX });
    let project = Place::Address(Address::Adopt { project: u32::MAX });
    assert_eq!(parse(b"/chats/18446744073709551615"), task);
    assert_eq!(parse(b"/projects/4294967295/adopt"), project);
    assert_eq!(&*print(&Address::Chat { task: u64::MAX }), b"/chats/18446744073709551615");
    assert_eq!(&*print(&Address::Adopt { project: u32::MAX }), b"/projects/4294967295/adopt");
    assert_eq!(parse(b"/chats/18446744073709551616"), Place::Missing);
    assert_eq!(parse(b"/projects/4294967296/adopt"), Place::Missing);
    for (path, address) in [
        (b"/chats/0".as_slice(), Address::Chat { task: 0 }),
        (b"/chats/999", Address::Chat { task: 999 }),
        (b"/chats/4294967295", Address::Chat { task: 4_294_967_295 }),
        (b"/chats/4294967296", Address::Chat { task: 4_294_967_296 }),
        (b"/tasks/1", Address::Task { task: 1 }),
        (b"/projects/1/adopt", Address::Adopt { project: 1 }),
        (b"/projects/65536/adopt", Address::Adopt { project: 65_536 }),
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
    assert_eq!(parse(b"/publicx"), Place::Missing);
    assert_eq!(parse(b"/publicx/projects/0123456789abcdef"), Place::Missing);
    assert_eq!(parse(b"/chats/7"), Place::Address(Address::Chat { task: 7 }));
    assert_eq!(parse(b"/needs"), Place::Address(Address::Inbox { filter: Filter::ALL }));
}

#[test]
fn a_neighbour_of_repositories_is_missing() {
    assert_eq!(parse(b"/projects/3/settings/other"), Place::Missing);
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
        (GoalsFilter::All, b"/projects/3/goals".as_slice()),
        (GoalsFilter::Needs, b"/projects/3/goals?state=needs"),
        (GoalsFilter::Live, b"/projects/3/goals?state=live"),
        (GoalsFilter::Ended, b"/projects/3/goals?state=ended"),
    ] {
        let address = Address::Goals { project: 3, filter };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(parse(path), Place::Address(address));
    }
}

#[test]
fn goals_drops_unread_state_and_prints_the_canonical_address() {
    for (path, canonical) in [
        (b"/projects/3/goals?state=nope".as_slice(), b"/projects/3/goals".as_slice()),
        (b"/projects/3/goals?state=closed", b"/projects/3/goals"),
        (b"/projects/3/goals?state=Live", b"/projects/3/goals"),
        (b"/projects/3/goals?state=live=ended", b"/projects/3/goals"),
        (b"/projects/3/goals?state&unknown=value", b"/projects/3/goals"),
        (b"/projects/3/goals?state=nope&state=needs&state=ended", b"/projects/3/goals?state=needs"),
        (b"/projects/3/goals/?unknown=x&state=live", b"/projects/3/goals?state=live"),
    ] {
        let Place::Address(address) = parse(path) else { panic!("goals address") };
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
        (b"/terminals", Place::Missing),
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
fn work_ignores_queries() {
    let address = Address::Work { project: 3, filter: WorkFilter::All };
    for path in [
        b"/projects/3/work?show=drafts".as_slice(),
        b"/projects/3/work?show=other",
        b"/projects/3/work?x=1",
        b"/projects/3/work/?show=drafts",
        b"/projects/3/work?show=other&x=1&show=drafts",
    ] {
        assert_eq!(parse(path), Place::Address(address.clone()), "{path:?}");
    }
    assert_eq!(print(&address).as_ref(), b"/projects/3/work");
}

#[test]
fn tell_address_round_trips() {
    let address = Address::Tell { project: 3 };
    assert_eq!(parse(b"/projects/3/tell"), Place::Address(address.clone()));
    assert_eq!(print(&address).as_ref(), b"/projects/3/tell");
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
        (WaitsFilter::ALL, b"/projects/3/waits".as_slice()),
        (WaitsFilter { kind: Some(WaitKind::SignOff), ..WaitsFilter::ALL }, b"/projects/3/waits?kind=sign-off"),
        (WaitsFilter { mine: true, ..WaitsFilter::ALL }, b"/projects/3/waits?mine=1"),
        (WaitsFilter { due: Some(3600), ..WaitsFilter::ALL }, b"/projects/3/waits?due=3600"),
        (
            WaitsFilter { kind: Some(WaitKind::SignOff), mine: true, due: Some(3600) },
            b"/projects/3/waits?kind=sign-off&mine=1&due=3600",
        ),
        (WaitsFilter { due: Some(1), ..WaitsFilter::ALL }, b"/projects/3/waits?due=1"),
        (WaitsFilter { due: Some(MAX_DUE_SECONDS), ..WaitsFilter::ALL }, b"/projects/3/waits?due=2592000"),
    ] {
        let address = Address::Waits { project: WAITS_PROJECT, filter };
        assert_eq!(print(&address).as_ref(), path);
        assert_eq!(parse(path), Place::Address(address));
    }
}

#[test]
fn waits_drops_bad_query_fields_without_dropping_valid_ones() {
    use crate::WaitsFilter;
    let expected = Address::Waits { project: WAITS_PROJECT, filter: WaitsFilter { mine: true, ..WaitsFilter::ALL } };
    for path in [
        b"/projects/3/waits?kind=other&mine=1".as_slice(),
        b"/projects/3/waits?due=0&mine=1",
        b"/projects/3/waits?due=2592001&mine=1",
    ] {
        assert_eq!(parse(path), Place::Address(expected.clone()), "{path:?}");
    }
}

#[test]
fn tasks_address_alias_takes_the_first_valid_task_and_the_path_wins() {
    for (input, task, canonical) in [
        (b"/projects/2/tasks".as_slice(), None, b"/projects/2/tasks".as_slice()),
        (b"/projects/2/tasks?task=19", Some(19), b"/projects/2/tasks/19"),
        (b"/projects/2/tasks?task=019&task=18446744073709551616", None, b"/projects/2/tasks"),
        (b"/projects/2/tasks?task=no&other=1&task=19&task=20", Some(19), b"/projects/2/tasks/19"),
        (b"/projects/2/tasks/19?task=20", Some(19), b"/projects/2/tasks/19"),
        (b"/projects/2/tasks/18446744073709551615/", Some(u64::MAX), b"/projects/2/tasks/18446744073709551615"),
    ] {
        let address = Address::Tasks { project: 2, task, view: TasksView::all(), raw: false };
        assert_eq!(parse(input), Place::Address(address.clone()));
        assert_eq!(print(&address).as_ref(), canonical);
        assert_eq!(parse(canonical), Place::Address(address));
    }
    for path in [
        b"/projects/2/tasks/019?task=19".as_slice(),
        b"/projects/2/tasks/18446744073709551616",
        b"/projects/2/tasks/19/20",
        b"/projects/4294967296/tasks/19",
    ] {
        assert_eq!(parse(path), Place::Missing, "{path:?}");
    }
}

#[test]
fn tasks_addresses_keep_only_bare_raw_on_a_detail() {
    for (input, canonical, raw) in [
        (b"/projects/7/tasks/19?kind=job&raw".as_slice(), b"/projects/7/tasks/19?kind=job&raw".as_slice(), true),
        (
            b"/projects/7/tasks/19?raw&order=kind&state=waiting&kind=job&raw",
            b"/projects/7/tasks/19?kind=job&state=waiting&order=kind&raw",
            true,
        ),
        (b"/projects/7/tasks?task=19&raw", b"/projects/7/tasks/19?raw", true),
        (b"/projects/7/tasks/19?raw=1&raw=&%72aw", b"/projects/7/tasks/19", false),
        (b"/projects/7/tasks?raw&task=019", b"/projects/7/tasks", false),
    ] {
        let Place::Address(address @ Address::Tasks { raw: mode, .. }) = parse(input) else {
            panic!("a Tasks address: {input:?}");
        };
        assert_eq!(mode, raw, "{input:?}");
        assert_eq!(print(&address).as_ref(), canonical);
        assert_eq!(parse(canonical), Place::Address(address));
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
        b"/projects/2/tasks/41?kind=job&order=recent&state=running&kind=review%2fqa%20%26%2b%3d%25&state=stuck&kind=z";
    let canonical =
        b"/projects/2/tasks/41?kind=review%2Fqa%20%26%2B%3D%25&kind=z&kind=job&state=stuck&state=running&order=recent";
    let view = TasksView {
        kinds: Box::new([b"review/qa &+=%".as_slice().into(), b"z".as_slice().into(), b"job".as_slice().into()]),
        states: Box::new([Phase::Stuck, Phase::Running]),
        order: TasksOrder::Recent,
    };
    assert!(tasks_kind_cmp(b"review/qa &+=%", b"z").is_lt());
    assert!(tasks_kind_cmp(b"z", b"job").is_lt());
    let address = Address::Tasks { project: 2, task: Some(41), view, raw: false };
    assert_eq!(parse(input), Place::Address(address.clone()));
    assert_eq!(print(&address).as_ref(), canonical);
    assert_eq!(parse(canonical), Place::Address(address));
}

#[test]
fn tasks_view_drops_unreadable_fields_and_takes_each_pick_once() {
    let view = TasksView {
        kinds: Box::new([b"alpha".as_slice().into()]),
        states: Box::new([Phase::Waiting]),
        order: TasksOrder::Kind,
    };
    let address = Address::Tasks { project: 2, task: None, view, raw: false };
    assert_eq!(
        parse(b"/projects/2/tasks?kind=&kind=%&kind=%2&kind=%XZ&unknown=1&state=waiting&kind=alpha&order=no&state=live&kind=%61lpha&state=waiting&order=kind&order=recent"),
        Place::Address(address.clone())
    );
    assert_eq!(print(&address).as_ref(), b"/projects/2/tasks?kind=alpha&state=waiting&order=kind");
    assert_eq!(
        parse(b"/projects/2/tasks?kind=&kind=%&state=live&order=state&extra=1"),
        Place::Address(Address::Tasks { project: 2, task: None, view: TasksView::all(), raw: false })
    );
}
