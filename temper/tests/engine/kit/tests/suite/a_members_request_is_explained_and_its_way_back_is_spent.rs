//! An organization member who can't install the App sends GitHub's request instead: the browser is told so, the
//! link's way back is spent with it, and a later real installation through the same link only closes the tab.
use temper_engine_kit::{Browser, deploy};

#[test]
fn a_members_request_is_explained_and_its_way_back_is_spent() {
    let mut d = deploy();
    let account = d.github_account("acme");
    let app = d.github_app(account, "acme-app");
    let kit = d.github_repository("acme", "kit");
    let forge = d.paste_app(app);
    let state = d.install_link(forge, Some("/welcome?at=forge&forge=1"));
    assert_eq!(d.visit_setup(forge, None, &state), Browser::Request);
    assert_eq!(d.visit_setup(forge, None, &state), Browser::Ended(None), "the request spent the link");
    let installation = d.install(app, account, &[kit]);
    assert_eq!(d.visit_setup(forge, Some(installation), &state), Browser::Connected, "no way back is left to go to");
    assert!(d.forge(forge).installations.iter().all(|(_, shown)| !shown.stray), "the installation is accepted");
}
