//! A person who closed the install tab asks again: the new link is fresh, and the setup URL it comes back to accepts
//! the installation and returns the browser to where it was.
use temper_engine_kit::{Browser, deploy};

#[test]
fn installing_again_after_an_abandoned_tab_offers_a_fresh_state_and_the_setup_url_goes_back() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let forge = d.paste_app(app);
    let back = "/welcome?at=forge&forge=1";
    let abandoned = d.install_link(forge, Some(back));
    let retry = d.install_link(forge, Some(back));
    assert_ne!(abandoned, retry, "installing again gives a fresh link");
    let installation = d.install(app, account, &[kit]);
    let landing = d.visit_setup(forge, Some(installation), &retry);
    assert_eq!(landing, Browser::Location { status: 303, to: back.as_bytes().into() });
    let view = d.forge(forge);
    assert!(view.installations.iter().all(|(_, shown)| !shown.stray), "the installation is accepted");
}
