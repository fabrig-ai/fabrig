use super::{LIMITS, tests};
use crate::{
    Enumeration, Failures, Format, ManyTests, Outcome, TestObservation, Unreadable, enumerate, failed, many_tests,
    report, selection,
};

#[test]
fn junit_enumeration_distinguishes_pass_failure_error_and_skip() {
    use TestObservation::{Failed, NotListed, Passed, Skipped};
    let file = br"<testsuite>
        <testcase classname='s' name='ok'/>
        <testcase classname='s' name='failed'><failure/></testcase>
        <testcase classname='s' name='error'><error/></testcase>
        <testcase classname='s' name='skipped'><skipped/></testcase>
        <testcase classname='s' name='failed'/>
    </testsuite>";
    let wanted = [b"s.ok".as_slice(), b"s.failed", b"s.error", b"s.skipped", b"s.absent"].map(Box::from);
    assert_eq!(
        enumerate(Format::Junit, file, false, Box::new(wanted.clone())),
        Some(Enumeration { tests: Box::new([Passed, Failed, Failed, Skipped, NotListed]), complete: true }),
    );
    assert_eq!(enumerate(Format::Lines, b"s.failed\n", false, Box::new(wanted.clone())), None);
    assert_eq!(
        enumerate(Format::Junit, b"<testsuite/>", false, Box::new(wanted)),
        Some(Enumeration { tests: Box::new([NotListed; 5]), complete: true }),
    );
}

#[test]
fn duplicate_cases_keep_the_highest_outcome_in_either_order() {
    use TestObservation::{Failed, Passed};
    let file = br"<testsuite>
        <testcase name='passed-first'/>
        <testcase name='passed-first'><skipped/></testcase>
        <testcase name='skipped-first'><skipped/></testcase>
        <testcase name='skipped-first'/>
        <testcase name='failed-first'><failure/></testcase>
        <testcase name='failed-first'/>
        <testcase name='failed-last'/>
        <testcase name='failed-last'><failure/></testcase>
    </testsuite>";
    let wanted = ["passed-first", "skipped-first", "failed-first", "failed-last"];
    assert_eq!(
        enumerate(Format::Junit, file, false, Box::new(wanted.map(|id| Box::from(id.as_bytes())))),
        Some(Enumeration { tests: Box::new([Passed, Passed, Failed, Failed]), complete: true }),
    );
}

#[test]
fn cut_junit_enumeration_keeps_only_whole_cases() {
    use TestObservation::{NotListed, Passed};
    let cut = br"<testsuite><testcase name='ok'/><testcase name='open'><failure/>";
    let wanted = ["ok", "open"];
    assert_eq!(
        enumerate(Format::Junit, cut, true, super::ids(&wanted)),
        Some(Enumeration { tests: Box::new([Passed, NotListed]), complete: false }),
    );
    assert_eq!(enumerate(Format::Junit, cut, false, super::ids(&wanted)), None);
}

fn names(ids: &[&str], more: u32, cut: bool) -> ManyTests {
    ManyTests { tests: super::ids(ids), more, cut }
}

#[test]
fn many_lines_keep_the_lowest_unique_ids_and_count_displaced_listings() {
    let limits = crate::Limits { failing_tests: 2, test_id_bytes: 16 };
    assert_eq!(many_tests(Format::Lines, b"c\na\nc\nb\nd", &limits, false), Some(names(&["a", "b"], 3, false)));
    assert_eq!(
        many_tests(Format::Lines, b"b\nb\nc\na\na\nb\nc\nc\n", &limits, false),
        Some(names(&["a", "b"], 3, false))
    );
    assert_eq!(
        many_tests(Format::Lines, b"e\nc\nb\na\nd\na\n", &LIMITS, false),
        Some(names(&["a", "b", "c", "d"], 1, false))
    );
}

#[test]
fn many_lines_count_each_oversized_id_without_keeping_it() {
    assert_eq!(
        many_tests(Format::Lines, b"z\n12345678901234567\na\n12345678901234567\n", &LIMITS, false),
        Some(names(&["a", "z"], 2, false)),
    );
}

#[test]
fn many_junit_names_failed_and_errored_cases() {
    let limits = crate::Limits { failing_tests: 2, test_id_bytes: 16 };
    let file = br"<testsuite><testcase classname='s' name='z'><failure/></testcase><testcase classname='s' name='a'><error/></testcase><testcase classname='s' name='b'><failure/></testcase><testcase name='passes'/></testsuite>";
    assert_eq!(many_tests(Format::Junit, file, &limits, false), Some(names(&["s.a", "s.b"], 1, false)));
    let file = br"<testsuite><testcase name='12345678901234567'><error/></testcase><testcase name='a'><failure/></testcase></testsuite>";
    assert_eq!(many_tests(Format::Junit, file, &limits, false), Some(names(&["a"], 1, false)));
}

#[test]
fn a_bounded_or_unreadable_uncut_report_keeps_no_many_names() {
    for (format, file) in [
        (Format::Lines, b"a\nb\nc\nd\na".as_slice()),
        (Format::Lines, b"\r\n"),
        (Format::Junit, b"<testsuite><testcase name='a'><failure/></testcase></testsuite>"),
        (Format::Junit, b"<testsuite><testcase name='12345678901234567'><failure/></testcase><testcase"),
        (Format::Junit, b"not xml"),
    ] {
        assert_eq!(many_tests(format, file, &LIMITS, false), None, "{file:?}");
    }
}

#[test]
fn cut_lines_drop_the_partial_last_id_and_keep_complete_crlf_lines() {
    assert_eq!(many_tests(Format::Lines, b"b\r\n\r\na\nc", &LIMITS, true), Some(names(&["a", "b"], 0, true)));
    assert_eq!(many_tests(Format::Lines, b"partial", &LIMITS, true), Some(names(&[], 0, true)));
    assert_eq!(many_tests(Format::Lines, b"", &LIMITS, true), Some(names(&[], 0, true)));
}

#[test]
fn cut_junit_keeps_only_closed_cases_or_empty_names_when_unreadable() {
    let prefix = "<testsuite><testcase classname='s' name='a'><failure/></testcase>";
    for end in [
        "<testcase name='b'><error/>",
        "<testcase name='b",
        "<!-- unfinished",
        "<![CDATA[unfinished",
        "<?unfinished",
        "text",
    ] {
        let mut file = skein_lib::Writer::new(prefix.len() + end.len());
        file.put(prefix.as_bytes()).unwrap();
        file.put(end.as_bytes()).unwrap();
        let file = file.finish();
        assert_eq!(many_tests(Format::Junit, &file, &LIMITS, true), Some(names(&["s.a"], 0, true)), "{file:?}");
    }
    for end in ["<broken <tag", "<testcase name=nope>", "</wrong>"] {
        let mut file = skein_lib::Writer::new(prefix.len() + end.len());
        file.put(prefix.as_bytes()).unwrap();
        file.put(end.as_bytes()).unwrap();
        assert_eq!(many_tests(Format::Junit, &file.finish(), &LIMITS, true), Some(names(&[], 0, true)));
    }
    for file in [
        b"<testsuite><testcase name='a'><failure/>".as_slice(),
        b"not xml",
        b"<testsuite><testcase name='a'><failure/></testsuite>",
        b"",
    ] {
        assert_eq!(many_tests(Format::Junit, file, &LIMITS, true), Some(names(&[], 0, true)), "{file:?}");
    }
}

#[test]
fn gate_selection_reads_only_failed_safe_bounded_unique_ids() {
    let cases: &[(Format, &[u8], Option<Failures>)] = &[
        (Format::Lines, b"b\na\nb\n", Some(tests(&["a", "b"]))),
        (Format::Lines, b"b\r\n\r\na\n\nb\na\r", Some(tests(&["a", "b"]))),
        (Format::Lines, b"a\tb", Some(Failures::Many)),
        (Format::Lines, b"a\x7fb", Some(Failures::Many)),
        (Format::Lines, b"a\x00b", Some(Failures::Many)),
        (Format::Lines, b"a\xffb", Some(Failures::Many)),
        (Format::Lines, b"1234567890123456", Some(tests(&["1234567890123456"]))),
        (Format::Lines, b"12345678901234567", Some(Failures::Many)),
        (Format::Lines, b"a\nb\nc\nd\na", Some(tests(&["a", "b", "c", "d"]))),
        (Format::Lines, b"a\nb\nc\nd\ne", Some(Failures::Many)),
        (Format::Lines, b"\n\r\n", None),
        (Format::Junit, b"not xml", None),
        (Format::Junit, br#"<testsuite><testcase name="a"><error/></testcase><testcase name="b"/></testsuite>"#, None),
        (Format::Junit, br#"<testsuite><testcase classname="s" name="b"><failure/></testcase><testcase name="error"><error/></testcase><testcase classname="s" name="a"><error/><failure/></testcase><testcase classname="s" name="b"><failure/></testcase></testsuite>"#, Some(tests(&["s.a", "s.b"]))),
        (Format::Junit, br#"<testsuite><testcase name="a&#9;b"><failure/></testcase></testsuite>"#, Some(Failures::Many)),
        (Format::Junit, b"<testsuite><testcase name='\xff'><failure/></testcase></testsuite>", Some(Failures::Many)),
        (Format::Junit, br#"<testsuite><testcase name="12345678901234567"><failure/></testcase></testsuite>"#, Some(Failures::Many)),
        (Format::Junit, br#"<testsuite><testcase name="a"><failure/></testcase><testcase name="b"><failure/></testcase><testcase name="c"><failure/></testcase><testcase name="d"><failure/></testcase><testcase name="e"><failure/></testcase></testsuite>"#, Some(Failures::Many)),
    ];
    for (format, file, expected) in cases {
        assert_eq!(selection(*format, file, &LIMITS), *expected, "{file:?}");
    }
}

#[test]
fn junit_names_failed_and_errored_cases_in_order() {
    let file = br#"<?xml version="1.0"?>
        <testsuites><testsuite name="nextest">
        <testcase classname="suite" name="passes"/>
        <testcase classname="suite" name="z"><failure message="a > b">bad</failure></testcase>
        <testcase classname="suite" name="a"><error/></testcase>
        <testcase classname="suite" name="skip"><skipped/></testcase>
        <testcase classname="suite" name="a"><failure/></testcase>
        </testsuite></testsuites>"#;
    assert_eq!(report(Format::Junit, file, &LIMITS), Ok(tests(&["suite.a", "suite.z"])));
}

#[test]
fn junit_decodes_named_and_numeric_entities_in_attributes() {
    let file = br#"<testsuite>
        <testcase classname="&lt;&gt;" name="&amp;&quot;&apos;&#65;&#x3B2;"><failure/></testcase>
        <testcase name="alone"><error/></testcase>
        <testcase classname="" name="empty"><failure/></testcase>
        </testsuite>"#;
    assert_eq!(report(Format::Junit, file, &LIMITS), Ok(tests(&["<>.&\"'Aβ", "alone", "empty"])));
}

#[test]
fn malformed_junit_is_unreadable_even_without_a_failure() {
    let malformed: &[&[u8]] = &[
        b"<testsuite><testcase/></testsuite>",
        b"<testsuite><testcase name='a'",
        b"<testsuite><testcase name='a'><failure/></testsuite>",
        b"<testcase name='a'><failure/></testcase>",
        b"<testsuiteish/>",
        b"<testsuite><!-- unterminated",
        b"<testsuite><testcase name='&unknown;'/></testsuite>",
        b"<testsuite><testcase name='&#xD800;'/></testsuite>",
        b"<testsuite><testcase name='&#0;'/></testsuite>",
        b"<testsuite><testcase name=a/></testsuite>",
        b"<testsuite><testcase classname='x'/></testsuite>",
    ];
    for file in malformed {
        assert_eq!(report(Format::Junit, file, &LIMITS), Err(Unreadable));
    }
}

#[test]
fn malformed_junit_nesting_cannot_name_blameable_tests() {
    let malformed: &[&[u8]] = &[
        b"<testsuite>",
        b"<testsuite><testcase name='a'><failure/></testcase>",
        b"<testsuites><testsuite></testsuites>",
        b"<testsuite><testcase name='a'><failure></testcase></failure></testsuite>",
        b"<testsuite/></testsuite>",
        b"<testsuite/><testsuite/>",
        b"<testsuite></testsuite extra='x'>",
        b"<testsuite></testsuite/>",
        b"<report><testsuite/></report>",
        b"garbage<testsuite/>",
        b"<testsuite/>garbage",
    ];
    for file in malformed {
        assert_eq!(report(Format::Junit, file, &LIMITS), Err(Unreadable));
    }
}

#[test]
fn comments_and_cdata_do_not_invent_failed_tests() {
    let file = br#"<testsuite>
        <!-- <testcase name="ghost"><failure/></testcase> -->
        <testcase name="passes"><![CDATA[<failure/>]]></testcase>
        </testsuite>"#;
    assert_eq!(report(Format::Junit, file, &LIMITS), Ok(tests(&[])));
}

#[test]
fn lines_drop_cr_and_blanks_sorting_unique_ids() {
    assert_eq!(report(Format::Lines, b"b\r\n\r\na\n\nb\na\r", &LIMITS), Ok(tests(&["a", "b"])));
}

#[test]
fn report_count_accepts_four_and_refuses_five_unique_ids() {
    let cases: &[(Format, &[u8], Failures)] = &[
        (Format::Lines, b"a\nb\nc\nd\na", tests(&["a", "b", "c", "d"])),
        (Format::Lines, b"a\nb\nc\nd\ne", Failures::Many),
        (Format::Junit, br#"<testsuite><testcase name="a"><failure/></testcase><testcase name="b"><failure/></testcase><testcase name="c"><failure/></testcase><testcase name="d"><failure/></testcase></testsuite>"#, tests(&["a", "b", "c", "d"])),
        (Format::Junit, br#"<testsuite><testcase name="a"><failure/></testcase><testcase name="b"><failure/></testcase><testcase name="c"><failure/></testcase><testcase name="d"><failure/></testcase><testcase name="e"><failure/></testcase></testsuite>"#, Failures::Many),
    ];
    for (format, file, expected) in cases {
        assert_eq!(report(*format, file, &LIMITS), Ok(expected.clone()));
    }
}

#[test]
#[expect(clippy::disallowed_macros, reason = "the test generates ordered distinct report ids")]
fn stock_report_names_sixty_four_tests_and_sixty_five_are_many() {
    let limits = crate::Limits { failing_tests: 64, test_id_bytes: 512 };
    let mut names = skein_lib::List::with_capacity(64);
    let mut file = skein_lib::Writer::new(256);
    for n in 0_u32..64 {
        let name = format!("t{n:02}");
        names.push(Box::from(name.as_bytes())).unwrap();
    }
    for name in names.iter().rev() {
        file.put(name).unwrap();
        file.put(b"\n").unwrap();
    }
    let file = file.finish();
    assert_eq!(report(Format::Lines, &file, &limits), Ok(Failures::Tests(names.into_boxed())));
    let mut larger = skein_lib::Writer::new(260);
    larger.put(&file).unwrap();
    larger.put(b"t64\n").unwrap();
    assert_eq!(report(Format::Lines, &larger.finish(), &limits), Ok(Failures::Many));
    assert_eq!(report(Format::Lines, &[b'x'; 512], &limits), Ok(tests(&[&"x".repeat(512)])));
    assert_eq!(report(Format::Lines, &[b'x'; 513], &limits), Ok(Failures::Many));
}

#[test]
fn report_id_accepts_sixteen_bytes_and_refuses_seventeen() {
    // LIMITS.test_id_bytes is 16, including classname and separator.
    const AT_BOUND: &str = "1234567890123456";
    let cases: &[(Format, &[u8], Failures)] = &[
        (Format::Lines, AT_BOUND.as_bytes(), tests(&[AT_BOUND])),
        (Format::Lines, b"12345678901234567", Failures::Many),
        (
            Format::Junit,
            br#"<testsuite><testcase classname="1234567" name="90123456"><error/></testcase></testsuite>"#,
            tests(&["1234567.90123456"]),
        ),
        (
            Format::Junit,
            br#"<testsuite><testcase classname="1234567" name="901234567"><error/></testcase></testsuite>"#,
            Failures::Many,
        ),
        (
            Format::Junit,
            br#"<testsuite><testcase name="123456789012345&#54;"><error/></testcase></testsuite>"#,
            tests(&[AT_BOUND]),
        ),
    ];
    for (format, file, expected) in cases {
        assert_eq!(report(*format, file, &LIMITS), Ok(expected.clone()));
    }
}

#[test]
fn malformed_junit_stays_unreadable_after_an_oversized_id() {
    let file = br#"<testsuite><testcase name="12345678901234567"><failure/></testcase><testcase"#;
    assert_eq!(report(Format::Junit, file, &LIMITS), Err(Unreadable));
}

#[test]
fn failed_run_without_named_tests_is_a_fault() {
    for report in [None, Some(Err(Unreadable)), Some(Ok(tests(&[])))] {
        assert_eq!(failed(report), Outcome::Fault);
    }
}

#[test]
fn failed_run_with_named_or_many_tests_is_red() {
    for failures in [tests(&["a"]), Failures::Many] {
        assert_eq!(failed(Some(Ok(failures.clone()))), Outcome::Failed(failures));
    }
}

#[test]
fn repair_keys_keep_the_case_name_separate_and_lines_verbatim() {
    use crate::{Limits, NamedFailures, NamedTest, named_report};
    let limits = Limits { failing_tests: 4, test_id_bytes: 256 };
    let file = br#"<testsuite name="skein-lib::suite"><testcase name="fuzzy::a with space" classname="skein-lib::suite"><failure/></testcase><testcase name="fuzzy::alone"><error/></testcase><testcase name="b" classname="skein-lib::suite"><failure/></testcase></testsuite>"#;
    assert_eq!(
        named_report(Format::Junit, file, &limits),
        Ok(NamedFailures::Tests(Box::new([
            NamedTest { key: b"test fuzzy::alone".as_slice().into(), name: b"fuzzy::alone".as_slice().into() },
            NamedTest { key: b"test skein-lib::suite b".as_slice().into(), name: b"b".as_slice().into() },
            NamedTest {
                key: b"test skein-lib::suite fuzzy::a with space".as_slice().into(),
                name: b"fuzzy::a with space".as_slice().into()
            },
        ])))
    );
    assert_eq!(
        named_report(Format::Lines, b"test binary\tfuzzy::line  \r\n", &limits),
        Ok(NamedFailures::Tests(Box::new([NamedTest {
            key: b"test binary\tfuzzy::line  ".as_slice().into(),
            name: b"fuzzy::line".as_slice().into()
        },])))
    );
}

#[test]
#[expect(clippy::disallowed_macros, reason = "read the generator's JUnit fixture and both of its inputs")]
fn results_command_output_enumerates_like_its_suite_inputs() {
    use TestObservation::{Failed, NotListed, Passed, Skipped};
    let wanted = ["one.p&<ass", "one.fail", "two.error", "two.skip", "two.absent"];
    for (file, outcomes) in [
        (include_bytes!("fixtures/results/one.xml").as_slice(), [Passed, Failed, NotListed, NotListed, NotListed]),
        (include_bytes!("fixtures/results/two.xml").as_slice(), [NotListed, NotListed, Failed, Skipped, NotListed]),
        (include_bytes!("fixtures/results/combined.xml").as_slice(), [Passed, Failed, Failed, Skipped, NotListed]),
    ] {
        assert_eq!(
            enumerate(Format::Junit, file, false, Box::new(wanted.map(|id| Box::from(id.as_bytes())))),
            Some(Enumeration { tests: Box::new(outcomes), complete: true }),
        );
    }
}
