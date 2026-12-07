//! The host tools' kept contract (protocol/wires.md, 6).

use std::fs;

use smith_domain_run::HostEffect;

use crate::{
    calls::{Offer, SPECS, Spec},
    wire::{self, render},
};

fn check_current(rendered: &[u8], kept: &[u8]) -> Result<(), &'static str> {
    if rendered == kept {
        Ok(())
    } else {
        Err("the host tools' layout moved: move `wire::VERSION` to N+1 and write its text with `SKEIN_CODEGEN_WRITE=1`")
    }
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "temper's round: reads SKEIN_CODEGEN_WRITE to write the host tools' contract"
)]
fn host_tools_contract_is_current() {
    let rendered = render(&SPECS);
    let path = skein_scratch::paths::package().join("contract").join(format!("host-tools-v{}.txt", wire::VERSION));
    if std::env::var_os("SKEIN_CODEGEN_WRITE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::create_dir_all(path.parent().expect("contract directory")).expect("create contract directory");
        fs::write(&path, &rendered).expect("write current host-tool contract");
    }
    let kept = fs::read(&path).unwrap_or_default();
    if let Err(why) = check_current(&rendered, &kept) {
        panic!("{why}");
    }
    assert_eq!(wire::FAMILY, "temper-host-tools");
    assert_eq!(wire::VERSION, 31);
    assert_eq!(wire::layout(), skein_lib::sha256::digest(&kept));
}

#[test]
fn v29_changes_only_the_five_waits_declarations() {
    let mut changed = skein_lib::List::with_capacity(5);
    let old = wire::TEXTS[27];
    let new = wire::TEXTS[28];
    assert_eq!(old.lines().count(), new.lines().count());
    for (before, after) in old.lines().zip(new.lines()) {
        if before != after {
            let (before, _) = before.split_once(r#"","effect"#).unwrap();
            let (after, _) = after.split_once(r#"","effect"#).unwrap();
            assert_eq!(before, after);
            changed.push(after.strip_prefix(r#"{"name":""#).unwrap()).expect("only five changes");
        }
    }
    assert_eq!(changed.as_slice(), ["amend", "delegate", "finding", "message", "start"]);
}

#[test]
fn start_version_only_adds_start_to_its_predecessor() {
    assert_eq!(wire::START_VERSION, 22);
    let mut previous = skein_lib::Writer::new(wire::TEXTS[20].len());
    let mut added = 0_u32;
    for line in wire::TEXTS[21].as_bytes().split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(br#"{"name":"start","#) {
            added += 1;
        } else {
            previous.put(line).expect("v21 and v22 only differ in start");
        }
    }
    assert_eq!(added, 1);
    assert_eq!(previous.finish().as_ref(), wire::TEXTS[20].as_bytes());
}

#[test]
fn schema_changes_require_a_version_but_descriptions_do_not() {
    let kept = render(&SPECS);
    let mut specs = SPECS;
    specs.first_mut().expect("a declaration").description = b"A different description.";
    assert_eq!(check_current(&render(&specs), &kept), Ok(()));
    specs.first_mut().expect("a declaration").schema = br#"{"type":"object","properties":{"new":{"type":"boolean"}}}"#;
    assert_eq!(
        check_current(&render(&specs), &kept),
        Err(
            "the host tools' layout moved: move `wire::VERSION` to N+1 and write its text with `SKEIN_CODEGEN_WRITE=1`"
        )
    );
}

#[test]
fn contract_lines_sort_names_keep_ties_and_escape_schema_bytes() {
    let specs = [
        Spec {
            name: b"z",
            description: b"not in the contract",
            schema: b"{}",
            effect: HostEffect::Read,
            whole: None,
            offer: Offer::Every,
        },
        Spec {
            name: b"a",
            description: b"",
            schema: b"{\n\"x\":\"\\\"\t\r\x01\"}",
            effect: HostEffect::Write,
            whole: None,
            offer: Offer::Every,
        },
        Spec {
            name: b"a",
            description: b"",
            schema: b"{}",
            effect: HostEffect::Read,
            whole: None,
            offer: Offer::Every,
        },
        Spec {
            name: b"a",
            description: b"duplicate offering",
            schema: b"{}",
            effect: HostEffect::Read,
            whole: None,
            offer: Offer::Every,
        },
    ];
    let expected = concat!(
        "{\"name\":\"a\",\"effect\":\"write\",\"input\":\"{\\n\\\"x\\\":\\\"\\\\\\\"\\t\\r\\u0001\\\"}\"}\n",
        "{\"name\":\"a\",\"effect\":\"read\",\"input\":\"{}\"}\n",
        "{\"name\":\"a\",\"effect\":\"read\",\"input\":\"{}\"}\n",
        "{\"name\":\"z\",\"effect\":\"read\",\"input\":\"{}\"}\n",
    );
    assert_eq!(render(&specs).as_ref(), expected.as_bytes());
}
