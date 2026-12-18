//! A person's frame carries the deployment's configured providers: what each offers to connect and how long its
//! key may be. A port of the client world's `me_carries_the_configured_provider_offer`; how the pages draw the
//! offer is `temper-client-view`'s.
use temper_engine_kit::{Provider, deploy};

#[test]
fn a_person_is_offered_the_providers_the_deployment_configures() {
    let mut d = deploy();
    let pat = d.sign_in_person("pat");
    let scripted =
        Provider { number: 1, name: "Scripted".into(), sign_in: true, key: true, programs: Vec::new(), key_bytes: 256 };
    assert_eq!(d.providers_of(pat), [scripted]);
}
