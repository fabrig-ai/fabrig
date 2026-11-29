//! Fixtures for workspace feature settings and dependency requests.

use serde_json::Value;

use fabrig_boundary::features::{CONTEXTS, Features, asked, findings, metadata, occurrences, settings_findings};

#[test]
fn settings_require_both_values_in_their_own_tables() {
    let unstable = ".cargo/config.toml: missing [unstable] feature-unification = true";
    let resolver = ".cargo/config.toml: missing [resolver] feature-unification = \"workspace\"";
    for (text, expected) in [
        (
            "# workspace unification\n\n [unstable] # nightly\n feature-unification = true # enabled\n[resolver]\nfeature-unification = \"workspace\"\n",
            vec![],
        ),
        ("[unstable]\n[resolver]\nfeature-unification = \"workspace\"\n", vec![unstable]),
        ("[unstable]\nfeature-unification = true\n[resolver]\nfeature-unification = \"selected\"\n", vec![resolver]),
        ("[other]\nfeature-unification = true\n[resolver]\nfeature-unification = \"workspace\"\n", vec![unstable]),
        ("[unstable]\nfeature-unification = true\n[other]\nfeature-unification = \"workspace\"\n", vec![resolver]),
        ("[unstable]\n# feature-unification = true\n[resolver]\nfeature-unification = \"workspace\"\n", vec![unstable]),
        ("[unstable]\nfeature-unification = true\n[resolver]\n# feature-unification = \"workspace\"\n", vec![resolver]),
    ] {
        assert_eq!(settings_findings(text), expected, "{text}");
    }
}

fn serde_table() -> Value {
    serde_json::json!({
        "alloc": ["serde_core/alloc"], "default": ["std"], "derive": ["serde_derive"],
        "rc": ["serde_core/rc"], "serde_derive": ["dep:serde_derive"], "std": ["serde_core/std"],
        "unstable": ["serde_core/unstable"]
    })
}

fn sample(name: &str, rename: Option<&str>, defaults: bool, features: &[&str], table: &Value) -> Value {
    serde_json::json!({
        "workspace_members": ["member"],
        "packages": [
            {"id": "member", "name": "consumer", "version": "0.0.0", "features": {}, "dependencies": [
                {"name": name, "rename": rename, "features": features, "uses_default_features": defaults,
                 "kind": null, "target": "cfg(unix)"}
            ]},
            {"id": "external", "name": name, "version": "1.0.229", "features": table}
        ],
        "resolve": {"nodes": [
            {"id": "member", "deps": [{"name": rename.unwrap_or(name).replace('-', "_"), "pkg": "external",
                "dep_kinds": [{"kind": null, "target": "cfg(unix)"}]}]},
            {"id": "external", "deps": []}
        ]}
    })
}

fn sample_findings(context: &str, sample: &Value, tree: &str) -> Vec<String> {
    let metadata = metadata(&sample.to_string()).expect("sample metadata");
    let occurrences = occurrences(tree, &metadata).expect("sample tree");
    findings(context, &metadata, &occurrences)
}

#[test]
fn serde_request_closes_defaults_and_derive_but_not_alloc() {
    let sample = sample("serde", None, true, &["derive"], &serde_table());
    let metadata = metadata(&sample.to_string()).expect("serde metadata");
    let request = &metadata.entries.first().expect("serde entry").request;
    assert_eq!(
        asked(request, &metadata.packages["external"].features),
        Features::from_iter(["default", "std", "derive", "serde_derive"].map(str::to_owned))
    );
    assert_eq!(
        sample_findings(CONTEXTS[0], &sample, "serde v1.0.229|alloc,default,derive,serde_derive,std"),
        ["x86_64-unknown-linux-gnu: entry serde: serde v1.0.229 does not ask for alloc"]
    );
}

#[test]
fn no_defaults_and_dependency_feature_syntax_close_only_local_features() {
    let table = serde_json::json!({"default": ["std"], "std": [], "start": ["dep:hidden", "weak?/remote", "strong/remote", "absent/remote"], "strong": ["start"], "weak": [], "hidden": []});
    let sample = sample("syntax", None, false, &["start"], &table);
    let metadata = metadata(&sample.to_string()).expect("syntax metadata");
    assert_eq!(
        asked(&metadata.entries[0].request, &metadata.packages["external"].features),
        Features::from_iter(["start", "strong"].map(str::to_owned))
    );
}

#[test]
fn every_occurrence_counts_including_hosts_and_extra_requests_are_free() {
    let mut sample = sample("serde", None, true, &["derive"], &serde_table());
    let tree = "consumer v0.0.0 (/workspace/consumer)|\nserde v1.0.229|default,derive,serde_derive,std\nserde v1.0.229|alloc,default,derive,serde_derive,std\nserde v1.0.229|alloc,default,derive,serde_derive,std (*)\n";
    assert_eq!(
        sample_findings(CONTEXTS[0], &sample, tree),
        ["x86_64-unknown-linux-gnu: entry serde: serde v1.0.229 does not ask for alloc"]
    );
    sample["packages"][0]["dependencies"][0]["features"] = serde_json::json!(["derive", "alloc", "rc"]);
    assert_eq!(sample_findings(CONTEXTS[0], &sample, tree), Vec::<String>::new());
}

#[test]
fn members_must_ask_the_same_features_and_defaults() {
    let mut sample = sample("serde", None, true, &["derive"], &serde_table());
    let mut other = sample["packages"][0].clone();
    other["id"] = serde_json::json!("other");
    other["name"] = serde_json::json!("other-consumer");
    sample["packages"].as_array_mut().expect("packages").push(other);
    sample["workspace_members"].as_array_mut().expect("members").push(serde_json::json!("other"));
    let mut node = sample["resolve"]["nodes"][0].clone();
    node["id"] = serde_json::json!("other");
    sample["resolve"]["nodes"].as_array_mut().expect("nodes").push(node);
    for (features, defaults) in [(serde_json::json!(["derive", "alloc"]), true), (serde_json::json!(["derive"]), false)]
    {
        sample["packages"][2]["dependencies"][0]["features"] = features;
        sample["packages"][2]["dependencies"][0]["uses_default_features"] = serde_json::json!(defaults);
        assert_eq!(
            sample_findings(CONTEXTS[0], &sample, "serde v1.0.229|derive,serde_derive"),
            [
                "x86_64-unknown-linux-gnu: entry serde: consumer and other-consumer ask differently (features or defaults)"
            ]
        );
    }
}

#[test]
fn platform_entries_use_resolved_names_not_condition_text() {
    let native = sample("rustls", Some("rustls-std"), false, &["std"], &serde_json::json!({"std": []}));
    assert_eq!(
        sample_findings(CONTEXTS[2], &native, "rustls v1.0.229|std"),
        ["wasm32-unknown-unknown: consumer names entry rustls-std outside its platforms"]
    );
    let wasm = sample("rustls", None, false, &[], &serde_json::json!({}));
    for context in [CONTEXTS[0], CONTEXTS[1]] {
        assert_eq!(sample_findings(context, &native, "rustls v1.0.229|std"), Vec::<String>::new());
        assert_eq!(
            sample_findings(context, &wasm, "rustls v1.0.229|"),
            [format!("{context}: consumer names entry rustls outside its platforms")]
        );
    }
    assert_eq!(sample_findings(CONTEXTS[2], &wasm, "rustls v1.0.229|"), Vec::<String>::new());
}

#[test]
fn inactive_records_and_workspace_edges_carry_no_entry() {
    let mut sample = sample("serde", None, true, &["derive"], &serde_table());
    let mut inactive = sample["packages"][0]["dependencies"][0].clone();
    inactive["target"] = serde_json::json!("cfg(windows)");
    inactive["features"] = serde_json::json!(["alloc"]);
    sample["packages"][0]["dependencies"].as_array_mut().expect("records").push(inactive);
    sample["resolve"]["nodes"][0]["deps"]
        .as_array_mut()
        .expect("deps")
        .push(serde_json::json!({"name": "consumer", "pkg": "member", "dep_kinds": [{"kind": "dev", "target": null}]}));
    assert_eq!(
        sample_findings(CONTEXTS[0], &sample, "serde v1.0.229|default,derive,serde_derive,std"),
        Vec::<String>::new()
    );
    sample["resolve"]["nodes"][0]["deps"] = serde_json::json!([]);
    assert_eq!(sample_findings(CONTEXTS[0], &sample, "serde v1.0.229|alloc"), Vec::<String>::new());
}

#[test]
fn unreadable_sources_fail_instead_of_skipping_packages_or_lines() {
    assert!(metadata("{broken").err().expect("bad JSON").contains("metadata:"));
    let sample = sample("serde", None, true, &["derive"], &serde_table());
    let parsed = metadata(&sample.to_string()).expect("sample metadata");
    for tree in [
        "",
        "not a tree line",
        "serde v1.0.229|std\nnot a tree line",
        "serde v1.0.229|std garbage",
        "serde v1.0.229 (/unfinished|std",
    ] {
        assert!(occurrences(tree, &parsed).err().expect("bad tree").contains("tree:"));
    }
    assert!(occurrences("absent v1.0.229|", &parsed).err().expect("absent package").contains("absent"));
    let mut missing = sample.clone();
    missing["packages"].as_array_mut().expect("packages").pop();
    assert!(metadata(&missing.to_string()).err().expect("missing package").contains("external"));
    let mut missing = sample;
    missing["packages"][0]["dependencies"] = serde_json::json!([]);
    assert!(metadata(&missing.to_string()).err().expect("missing dependency record").contains("no dependency record"));
}
