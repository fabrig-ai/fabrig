use super::{shaped_document, stage_root};
use crate::config::{ConfigurationRefusal, from_value, profile_from_value};
use skein_tls_kit::pki::ROOT;
use smith_agent_profile::profile::{Check, Layer, LimitName, Refusal, Value};

#[cfg(unix)]
#[test]
fn rg_finding_skips_relative_directories_and_a_directory_named_rg() {
    use crate::config::native::{FileFacts, find_rg_with};
    use std::{os::unix::ffi::OsStrExt, path::PathBuf};

    let mut checked = Vec::new();
    let path = std::env::join_paths(["relative", "/fixture/directory"]).expect("PATH");
    let found = find_rg_with(Some(path.as_bytes()), |candidate| {
        checked.push(candidate.to_path_buf());
        Some(FileFacts { is_file: candidate == std::path::Path::new("relative/rg"), mode: 0o700 })
    });
    assert_eq!(found, None, "neither relative entries nor directories are programs");
    assert_eq!(checked, [PathBuf::from("/fixture/directory/rg")], "only the absolute entry is checked");
}

#[cfg(unix)]
#[test]
fn rg_finding_takes_the_first_executable_file_on_path() {
    use crate::config::native::{FileFacts, find_rg_with};
    use std::{os::unix::ffi::OsStrExt, path::PathBuf};

    let path =
        std::env::join_paths(["rel", "/fixture/missing", "/fixture/A", "/fixture/B", "/fixture/C"]).expect("PATH");
    let mut checked = Vec::new();
    let found = find_rg_with(Some(path.as_bytes()), |candidate| {
        checked.push(candidate.to_path_buf());
        match candidate.to_str().expect("fixture path") {
            "/fixture/missing/rg" => None,
            "/fixture/A/rg" => Some(FileFacts { is_file: true, mode: 0o600 }),
            "rel/rg" | "/fixture/B/rg" | "/fixture/C/rg" => Some(FileFacts { is_file: true, mode: 0o700 }),
            other => panic!("unexpected candidate {other}"),
        }
    });
    assert_eq!(found, Some("/fixture/B/rg".into()), "first executable file");
    assert_eq!(
        checked,
        ["/fixture/missing/rg", "/fixture/A/rg", "/fixture/B/rg"].map(PathBuf::from),
        "only absolute candidates through the first executable are inspected"
    );
}

#[cfg(unix)]
#[test]
fn rg_finding_has_no_result_for_empty_or_absent_path() {
    assert_eq!(crate::config::find_rg(Some(b"")), None, "empty PATH");
    assert_eq!(crate::config::find_rg(None), None, "absent PATH");
}

#[cfg(unix)]
const SYSTEM_RG: &str = "/usr/bin/rg";

#[cfg(unix)]
const PATHS_WITHOUT_RG: [Option<&[u8]>; 3] = [None, Some(b""), Some(b"/opt/x:/usr/local/bin")];

#[cfg(unix)]
fn find_agent_rg_with_facts(
    path: Option<&[u8]>,
    mut facts: impl FnMut(&std::path::Path) -> Option<crate::config::native::FileFacts>,
) -> Option<std::path::PathBuf> {
    use crate::config::native::{find_agent_rg_with, find_rg_with};

    find_agent_rg_with(path, |path| find_rg_with(path, &mut facts))
}

#[cfg(unix)]
#[test]
fn agent_rg_prefers_the_first_absolute_path_match() {
    use crate::config::native::FileFacts;
    use std::path::PathBuf;

    let first = PathBuf::from("/opt/x/rg");
    let mut checked = Vec::new();
    let found = find_agent_rg_with_facts(Some(b"relative:/opt/x:/usr/local/bin"), |candidate| {
        checked.push(candidate.to_path_buf());
        Some(FileFacts { is_file: true, mode: 0o700 })
    });
    assert_eq!(found.as_ref(), Some(&first), "the first absolute PATH match wins");
    assert_eq!(checked, [first], "no relative, later or fallback candidate is consulted");
}

#[cfg(unix)]
#[test]
fn agent_rg_uses_executable_fallback_without_a_path_match() {
    use crate::config::native::FileFacts;
    use std::path::Path;

    for path in PATHS_WITHOUT_RG {
        let found = find_agent_rg_with_facts(path, |candidate| {
            (candidate == Path::new(SYSTEM_RG)).then_some(FileFacts { is_file: true, mode: 0o001 })
        });
        assert_eq!(found.as_deref(), Some(Path::new(SYSTEM_RG)), "regular executable fallback for {path:?}");
    }
}

#[cfg(unix)]
#[test]
fn agent_rg_requires_a_regular_executable_fallback() {
    use crate::config::native::FileFacts;
    use std::path::Path;

    let cases = [None, Some((false, 0o755)), Some((true, 0o644))];
    for path in PATHS_WITHOUT_RG {
        for fallback in cases {
            let found = find_agent_rg_with_facts(path, |candidate| {
                fallback
                    .filter(|_| candidate == Path::new(SYSTEM_RG))
                    .map(|(is_file, mode)| FileFacts { is_file, mode })
            });
            assert_eq!(found, None, "ineligible fallback {fallback:?} for {path:?}");
        }
    }
}

#[cfg(unix)]
fn resolve_with_rg(lookup: impl FnOnce(Option<&[u8]>) -> Option<std::path::PathBuf>) -> crate::config::Configuration {
    let mut document = shaped_document();
    document["environment"] = serde_json::json!([{"name":"PATH", "value":"/fixture/bin"}]);
    crate::config::decode(&serde_json::to_vec(&document).expect("configuration JSON"))
        .expect("decode without filesystem effects")
        .resolve_with(|address| Ok(address.parse().expect("fixture endpoint address")), None, lookup)
        .expect("configuration resolution")
}

#[cfg(unix)]
#[test]
fn resolution_keeps_the_path_the_agent_lookup_found() {
    use crate::config::native::FileFacts;
    use std::path::Path;

    for path in [Path::new("/fixture/bin/rg"), Path::new(SYSTEM_RG)] {
        let configuration = resolve_with_rg(|candidate| {
            find_agent_rg_with_facts(candidate, |file| {
                (file == path).then_some(FileFacts { is_file: true, mode: 0o700 })
            })
        });
        assert_eq!(configuration.service.rg.as_deref(), Some(path.as_os_str().as_encoded_bytes()));
    }
}

#[cfg(unix)]
#[test]
fn resolution_keeps_no_rg_when_neither_lookup_finds_it() {
    let configuration = resolve_with_rg(|candidate| find_agent_rg_with_facts(candidate, |_| None));
    assert_eq!(configuration.service.rg, None);
}

#[cfg(unix)]
#[test]
fn reading_bytes_keeps_file_content_and_absent_file_refusal() {
    let scratch = skein_scratch::Scratch::new("smith-config-bytes");
    let path = scratch.path().join("agent.json");
    let bytes = b"unparsed configuration\0\xff";
    std::fs::write(&path, bytes).expect("configuration fixture");
    assert_eq!(crate::config::read_bytes(&path).expect("file bytes").as_ref(), bytes);
    let absent = scratch.path().join("absent.json");
    let refusal = format!("configuration metadata: {}: file absent", absent.display());
    assert_eq!(crate::config::read_bytes(&absent).expect_err("absent file"), refusal);
    assert_eq!(crate::config::read_decoded(&absent).err().as_deref(), Some(refusal.as_str()));
}

#[test]
fn generated_values_build_the_native_agent_without_a_file() {
    let configuration = from_value(shaped_document()).expect("native configuration");
    assert_eq!(configuration.profile.declared.tool_payload, 256);
    assert_eq!(configuration.declarations.endpoints[0].limits.window, 65_536);
}

#[test]
fn a_native_value_keeps_both_sides_of_a_profile_refusal() {
    let mut document = shaped_document();
    document["profile"]["declared"]["read_window"] = serde_json::json!(257);
    let refusal = from_value(document).err().expect("read exceeds payload");
    match refusal {
        ConfigurationRefusal::Profile(Refusal::Broken { check, left, right }) => {
            assert_eq!(check, Check::ReadInPayload);
            assert_eq!(left.name, LimitName::deployment(Layer::Declared, "read_window"));
            assert_eq!(left.value, Value::Bytes(257));
            assert_eq!(right.name, LimitName::deployment(Layer::Declared, "tool_payload"));
            assert_eq!(right.value, Value::Bytes(256));
        }
        other @ (ConfigurationRefusal::Input(_) | ConfigurationRefusal::Profile(_)) => {
            panic!("expected typed relationship, got {other:?}");
        }
    }
}

#[test]
fn a_native_value_keeps_a_missing_list_as_a_typed_field() {
    let mut document = shaped_document();
    document["endpoints"] = serde_json::json!([]);
    let refusal = from_value(document).err().expect("missing endpoints");
    assert!(
        matches!(refusal, ConfigurationRefusal::Profile(Refusal::Field { limit })
        if limit == LimitName::deployment(Layer::Declared, "endpoints")),
        "typed missing field"
    );
}

#[test]
fn profile_values_take_check_and_wrap_up_durations() {
    let profile = profile_from_value(serde_json::json!({
        "name":"standard", "policy":{"check_timeout":1234,"wrap_up":5678}
    }))
    .expect("profile values");
    assert_eq!(profile.policy.check_timeout.as_nanos(), 1_234_000_000);
    assert_eq!(profile.policy.wrap_up.as_nanos(), 5_678_000_000);
}

#[test]
fn trust_arrays_accept_der_and_pem_with_system_roots_disabled() {
    use skein_lib::{
        Writer,
        base64::{self, Alphabet},
    };
    let encoded = base64::encoded_len(Alphabet::Standard, u32::try_from(ROOT.len()).expect("root bytes"))
        .expect("encoded root length");
    let mut writer = Writer::new(usize::try_from(encoded).expect("encoded root fits"));
    base64::encode(Alphabet::Standard, ROOT, &mut writer).expect("root encoding");
    let pem = format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        String::from_utf8(writer.finish().into_vec()).expect("base64 text")
    );
    let scratch = skein_scratch::Scratch::new("smith-native-trust");
    let path = scratch.path().join("roots.pem");
    std::fs::write(&path, pem).expect("PEM fixture");
    let mut document = shaped_document();
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust"] = serde_json::json!({"system":false,
        "der":[stage_root(&scratch)],
        "pem":[path]});
    let built = from_value(document);
    assert!(built.is_ok(), "mixed explicit trust roots accepted");
}

#[test]
fn trust_arrays_with_system_off_and_no_roots_are_refused() {
    let mut document = shaped_document();
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust"] = serde_json::json!({"system":false,"der":[],"pem":[]});
    let refusal = from_value(document).err().expect("no trusted roots").detail();
    assert_eq!(refusal, "TLS trust : Roots");
}

#[test]
fn trust_arrays_keep_one_combined_certificate_bound() {
    let scratch = skein_scratch::Scratch::new("smith-combined-trust");
    let path = scratch.path().join("roots.pem");
    std::fs::write(&path, b"-----BEGIN CERTIFICATE-----\nAA==\n-----END CERTIFICATE-----\n".repeat(256))
        .expect("bounded PEM fixture");
    let mut document = shaped_document();
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust"] = serde_json::json!({"system":false,
        "der":[stage_root(&scratch)],
        "pem":[path,path]});
    let built = from_value(document);
    assert_eq!(built.err().expect("combined root bound").detail(), "trust roots exceed their combined bound");
}

#[test]
fn decoding_keeps_unresolved_names_and_unread_trust_sources() {
    let scratch = skein_scratch::Scratch::new("smith-decode");
    let mut document = shaped_document();
    document["endpoints"][0]["address"] = serde_json::json!("unresolved.invalid:443");
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust_der"] = serde_json::json!(scratch.path().join("absent.der"));
    let bytes = serde_json::to_vec(&document).expect("configuration JSON");
    super::decode(&bytes).expect("decode neither resolves the name nor opens the absent trust source");
}

#[cfg(unix)]
#[test]
fn resolving_takes_supplied_roots_and_refusals() {
    use skein_shell::{Roots, RootsRefusal, Trust, Unread};
    use std::path::Path;

    let path = Path::new("absent-fixture-root.der");
    let mut document = shaped_document();
    let endpoint = document.pointer_mut("/endpoints/0").expect("fixture endpoint");
    endpoint["transport"] = serde_json::json!("tls");
    endpoint["server_name"] = serde_json::json!("example.test");
    endpoint["trust_der"] = serde_json::json!(path);
    let bytes = serde_json::to_vec(&document).expect("configuration JSON");
    let mut errors = Vec::new();
    let decode = || super::decode(&bytes).expect("pure decode");
    let check_source = |source: &Trust| {
        assert!(matches!(source, Trust::Der(at) if at == path), "named DER source: {source:?}");
    };
    decode()
        .resolve_with_roots(&mut errors, |source, _bounds| {
            check_source(source);
            Ok(Roots { certificates: Box::new([Box::from(ROOT)]), path: path.into(), other_blocks: 0, malformed: 0 })
        })
        .expect("supplied DER resolves without its file");
    let refusal = decode()
        .resolve_with_roots(&mut errors, |source, _bounds| {
            check_source(source);
            Err(RootsRefusal::Unread { path: path.into(), why: Unread::Absent })
        })
        .err()
        .expect("supplied refusal refuses resolve");
    assert_eq!(refusal.detail(), "trust certificate absent-fixture-root.der: Absent", "native read's refusal words");
    assert!(errors.is_empty(), "neither the valid root nor the read refusal writes to the operator: {errors:?}");
}

#[cfg(unix)]
#[test]
fn endpoints_naming_the_same_trust_read_its_roots_once() {
    use skein_shell::{Roots, Trust};
    use std::path::Path;

    let mut document = shaped_document();
    let first = document["endpoints"][0].clone();
    let endpoints = [(0, "one.der"), (1, "one.der"), (2, "two.der")].map(|(number, root)| {
        let mut endpoint = first.clone();
        endpoint["name"] = format!("tls-{number}").into();
        endpoint["number"] = number.into();
        endpoint["transport"] = "tls".into();
        endpoint["server_name"] = "example.test".into();
        endpoint["trust_der"] = root.into();
        endpoint
    });
    document["endpoints"] = endpoints.to_vec().into();
    let mut read = Vec::new();
    super::decode(&serde_json::to_vec(&document).expect("configuration JSON"))
        .expect("pure decode")
        .resolve_with_roots(&mut Vec::new(), |source, _bounds| {
            read.push(format!("{source:?}"));
            Ok(Roots {
                certificates: Box::new([Box::from(ROOT)]),
                path: Path::new("one.der").into(),
                other_blocks: 0,
                malformed: 0,
            })
        })
        .expect("three endpoints resolve");
    let named = ["one.der", "two.der"].map(|root| format!("{:?}", Trust::Der(root.into())));
    assert_eq!(read, named, "one read for each trust named");
}

#[test]
fn resolving_says_nothing_of_well_formed_roots() {
    let scratch = skein_scratch::Scratch::new("smith-well-formed-trust");
    let mut document = shaped_document();
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust_der"] = serde_json::json!(stage_root(&scratch));
    let decoded = super::decode(&serde_json::to_vec(&document).expect("configuration JSON")).expect("pure decode");
    let mut errors = Vec::new();
    decoded.resolve(&mut errors).expect("native configuration");
    assert!(errors.is_empty(), "well-formed roots produce no diagnostic: {errors:?}");
}

fn resolve_with_pem(pem: &[u8]) -> Vec<u8> {
    let scratch = skein_scratch::Scratch::new("smith-report-trust");
    let path = scratch.path().join("roots.pem");
    std::fs::write(&path, pem).expect("PEM fixture");
    let mut document = shaped_document();
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust"] = serde_json::json!({"system":false,
        "der":[stage_root(&scratch)],
        "pem":[path]});
    let decoded = super::decode(&serde_json::to_vec(&document).expect("configuration JSON")).expect("pure decode");
    let mut errors = Vec::new();
    decoded.resolve(&mut errors).expect("native configuration");
    errors
}

#[test]
fn resolving_says_nothing_of_skipped_roots_and_other_blocks() {
    let errors = resolve_with_pem(
        b"-----BEGIN CERTIFICATE-----\nAA==\n-----END CERTIFICATE-----\n-----BEGIN X509 CRL-----\nignored\n-----END X509 CRL-----\n",
    );
    assert!(errors.is_empty(), "skipped roots and other blocks produce no diagnostic: {errors:?}");
}

#[test]
fn a_malformed_block_is_reported_once_to_the_supplied_writer() {
    let errors = resolve_with_pem(b"-----BEGIN CERTIFICATE-----\n!\n-----END CERTIFICATE-----\n");
    assert_eq!(errors, b"smith: trust roots: 1 taken, 0 skipped, 1 malformed blocks, 0 other blocks\n");
}

#[test]
fn decoding_rejects_an_invalid_later_endpoint_before_loading_trust() {
    let scratch = skein_scratch::Scratch::new("smith-decode-refusal");
    let mut document = shaped_document();
    let mut invalid = document["endpoints"][0].clone();
    invalid["name"] = serde_json::json!("invalid");
    invalid["number"] = serde_json::json!(1);
    invalid["headers"] = serde_json::json!([{ "name": "session-id", "value": "override" }]);
    document["endpoints"].as_array_mut().expect("endpoints").push(invalid);
    document["endpoints"][0]["transport"] = serde_json::json!("tls");
    document["endpoints"][0]["server_name"] = serde_json::json!("example.test");
    document["endpoints"][0]["trust_der"] = serde_json::json!(scratch.path().join("absent.der"));
    let refusal = super::decode(&serde_json::to_vec(&document).expect("configuration JSON")).err();
    assert_eq!(refusal.as_deref(), Some("invalid endpoint HTTP header"));
}
