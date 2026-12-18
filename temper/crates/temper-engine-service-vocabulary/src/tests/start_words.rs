//! The start's settings lines in words (protocol/service-process.md, 1.2).

#[test]
fn kept_and_unnamed_settings_warn_in_words_and_none_warns_of_nothing() {
    use crate::start_words::settings_warning;
    use jig_domain_core::settings::Setting;
    use skein_lib::bytes::concat;
    let all = [Setting::Charter(18), Setting::Charter(19), Setting::Template(9), Setting::Template(16)];
    let list: &[u8] = b"charter 18, charter 19, template 9, template 16";
    let kept: &[u8] =
        b"settings kept at stock numbers as a deployment's own (the stock's 1 to 32, a deployment's own 33 to 64): ";
    let way_out: &[u8] =
        b"; a release whose stock brings one of these numbers refuses its start until each moves to 33 to 64";
    let unnamed: &[u8] = b"settings offered without a name now reserved by the stock: ";
    assert_eq!(settings_warning(&[], &[]).as_ref(), b"");
    assert_eq!(settings_warning(&all, &[]).as_ref(), concat(&[kept, list, way_out]).as_ref());
    assert_eq!(settings_warning(&[], &all).as_ref(), concat(&[unnamed, list]).as_ref());
    assert_eq!(settings_warning(&all, &all).as_ref(), concat(&[kept, list, way_out, b"; ", unnamed, list]).as_ref());
    assert_eq!(
        settings_warning(&[Setting::Policy(2), Setting::Model(5)], &[]).as_ref(),
        concat(&[kept, b"policy 2, model 5", way_out]).as_ref()
    );
}

const BROUGHT_GAIN: &str =
    "brought charter 17, job 5 and job 6 to the deployment's rules, policy 1, 3 projects' policies and 12 live tasks";
const BROUGHT_LEFT: &str = "could not bring: the deployment's rules lack job 7 at authority.executors, role 3 of project 4's policy lacks job 7 at authority.executors, task 26449 lacks job 5 and job 6 at tasks.executor_kinds, policy 2 lacks job 7 failing its check; once the bound is raised, a restart brings them to projects' policies and live tasks, and the deployment's own rules and policies take them by a change of settings";

#[test]
fn start_reports_only_the_gained_holders_and_each_list_left_lacking() {
    use crate::start_words::settings_brought;
    use jig_domain_authority::Executor;
    use jig_domain_core::settings::{Brought, Lacking, Left, LeftBy, Setting};

    let mut brought = Brought::default();
    assert_eq!(settings_brought(&brought), None);
    brought.executors = Box::new([Executor::Charter(17), Executor::Job(5), Executor::Job(6)]);
    brought.gained = Box::new([
        Setting::Rules,
        Setting::Policy(1),
        Setting::ProjectPolicy { project: 1 },
        Setting::ProjectPolicy { project: 2 },
        Setting::ProjectPolicy { project: 4 },
    ]);
    brought.tasks = 12;
    assert_eq!(settings_brought(&brought).as_deref(), Some(BROUGHT_GAIN.as_bytes()));
    brought.left = Box::new([
        Left { list: Lacking::Ceiling(Setting::Rules), executors: Box::new([Executor::Job(7)]), why: LeftBy::Bound },
        Left {
            list: Lacking::Role { setting: Setting::ProjectPolicy { project: 4 }, role: 3 },
            executors: Box::new([Executor::Job(7)]),
            why: LeftBy::Bound,
        },
        Left {
            list: Lacking::Task(26449),
            executors: Box::new([Executor::Job(5), Executor::Job(6)]),
            why: LeftBy::Bound,
        },
        Left {
            list: Lacking::Ceiling(Setting::Policy(2)),
            executors: Box::new([Executor::Job(7)]),
            why: LeftBy::Check,
        },
    ]);
    let expected = skein_lib::bytes::concat(&[BROUGHT_GAIN.as_bytes(), b"; ", BROUGHT_LEFT.as_bytes()]);
    assert_eq!(settings_brought(&brought), Some(expected));
    let only_left = Brought { left: brought.left, ..Brought::default() };
    assert_eq!(settings_brought(&only_left).as_deref(), Some(BROUGHT_LEFT.as_bytes()));
    let only_gained = Brought { executors: Box::new([Executor::Role(2)]), tasks: 1, ..Brought::default() };
    assert_eq!(settings_brought(&only_gained).as_deref(), Some(b"brought role 2 to 1 live task".as_slice()));
}

#[test]
fn a_long_start_report_cuts_whole_lists_and_keeps_the_way_out() {
    use crate::start_words::{BROUGHT_BYTES, settings_brought};
    use jig_domain_authority::Executor;
    use jig_domain_core::settings::{Brought, Lacking, Left, LeftBy, Setting};

    use skein_lib::{Decimal, List, usize_of};
    use temper_engine_domain_forge::routing::append;

    const FIRST: u32 = 1000;
    const LISTS: u32 = 24;
    // Eleven clauses and the tail occupy 1006 bytes; twelve would occupy 1080.
    const SHOWN: u32 = 11;
    let mut left = List::with_capacity(LISTS);
    let mut expected = List::with_capacity(BROUGHT_BYTES);
    append(&mut expected, b"could not bring: ");
    for at in 0..LISTS {
        let project = FIRST.saturating_add(at);
        left.push(Left {
            list: Lacking::Ceiling(Setting::ProjectPolicy { project }),
            executors: Box::new([Executor::Procedure(6), Executor::Job(7)]),
            why: LeftBy::Bound,
        })
        .expect("one list per project");
        if at < SHOWN {
            if at != 0 {
                append(&mut expected, b", ");
            }
            append(&mut expected, b"project ");
            append(&mut expected, Decimal::of(u64::from(project)).as_bytes());
            append(&mut expected, b"'s policy lacks procedure 6 and job 7 at authority.executors");
        }
    }
    append(&mut expected, b" and 13 more; ");
    append(&mut expected, BROUGHT_LEFT.split_once("; ").unwrap().1.as_bytes());
    let brought = Brought { left: left.into_boxed(), ..Brought::default() };
    let line = settings_brought(&brought).expect("lists were left");
    assert_eq!(line.as_ref(), expected.as_slice());
    assert!(line.len() <= usize_of(BROUGHT_BYTES));
}
