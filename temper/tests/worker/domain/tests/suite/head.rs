use temper_worker_domain_world::whole::head::{self, Delivery};

#[test]
fn head_jobs_project_the_root_entry_and_deliver_only_at_the_expected_tip() {
    for case in [
        Delivery::First,
        Delivery::FirstUnchanged,
        Delivery::Later,
        Delivery::Directory,
        Delivery::File,
        Delivery::AlreadyPrepared,
        Delivery::MovedBeforePrepare,
        Delivery::MovedBeforePush,
        Delivery::RefusedByForge,
    ] {
        head::delivery(case).unwrap_or_else(|error| panic!("{case:?}: {error}"));
    }
}

#[test]
fn head_jobs_refuse_malformed_requests_before_checkout() {
    let id = "abc0123400".repeat(4);
    let valid = format!(r#"{{"version":1,"goal":7,"source":"{id}","base":"{id}"}}"#);
    for request in [
        valid.replace("\"version\":1", "\"version\":2"),
        valid.replace("\"goal\":7", "\"goal\":\"7\""),
        valid.replace("\"goal\":7", "\"goal\":1.5"),
        valid.replace("\"goal\":7", "\"goal\":18446744073709551616"),
        valid.replace(&id, &id.to_uppercase()),
        valid.replace(&id, &id[..39]),
        valid.replace(&id, &"g".repeat(40)),
        valid.replace("\"goal\":7,", ""),
        valid.replace("\"goal\":7,", "\"goal\":7,\"goal\":7,"),
        valid.replace("\"goal\":7,", "\"goal\":7,\"another\":0,"),
    ] {
        head::invalid(&request).unwrap_or_else(|error| panic!("{request}: {error}"));
    }
}

#[test]
fn head_jobs_name_the_invalid_workspace_condition() {
    head::invalid_items().expect("worker answer and operator evidence name the condition");
}

#[test]
fn a_head_request_accepts_64_digit_object_names() {
    head::accepts_sha256().expect("valid SHA-256 syntax");
}
