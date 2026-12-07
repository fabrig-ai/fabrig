//! The hosted Whiteboard's numbered forge lifecycle (temper/docs/design/playground.md, 9).
use super::{WITHIN, press};
use crate::{Native, facts, web::Page};
use skein_fake_machine::How;
use skein_shell::Host;
use skein_ui::Role;
use temper_playground::{programs::Process, stories::WHITEBOARD, story};

const REPOSITORY: &[u8] = b"playground/whiteboard";
const MAIN: &[u8] = b"main";
const HANDOVER: &str = "admin_token";

fn file_exists(page: &Page, forge: u16, name: &str) -> bool {
    let parameters = story::parameters(page.world());
    let mut disk = parameters.disk.borrow_mut();
    let data = disk.reopen_root(3);
    let path = format!("playground-{forge}/{name}");
    let file = disk.open(data, path.as_bytes(), How::ReadNoFollow).ok();
    if let Some(file) = file {
        disk.close(file);
    }
    disk.close(data);
    file.is_some()
}

fn groups(page: &Page) -> impl Iterator<Item = &dyn Host> {
    page.world().processes().iter().filter_map(|process| {
        if let Process::Other(Native::Forge(peer)) = process { Some(peer.as_ref()) } else { None }
    })
}

fn open_group(page: &mut Page) -> (u16, u32) {
    page.wait(&skein_fake_person::Find::exactly_named(Role::Dialog, b"This is the playground"), None, WITHIN)
        .expect("the numbered forge's adoption reaches the guide");
    let Process::Service(service) = &page.world().processes()[0] else { panic!("the service is first") };
    let row = service.service.engine_domain().expect("live engine").playground().expect("playground");
    (row.forge, row.project.expect("adopted project"))
}

fn assert_arrival_markup(page: &Page) {
    let html = page.html();
    for (element, class, label) in [
        ("div ", "temper-playground-head", ""),
        ("span ", "temper-playground-mark", ""),
        ("p ", "temper-playground-label", ""),
        ("ul ", "temper-playground-tours", "aria-label=\"Tours\""),
        ("button ", "temper-playground-card-pair", "aria-label=\"Start Pair on a change\""),
        ("button ", "temper-playground-card-milestone", "aria-label=\"Start Run a milestone\""),
        ("span ", "temper-playground-card-icon", ""),
        ("span ", "temper-playground-card-title", ""),
        ("span ", "temper-playground-card-length", ""),
        ("p ", "temper-playground-terminal", ""),
    ] {
        let class = format!("class=\"{class}\"");
        assert!(
            html.split('<').any(|tag| tag.starts_with(element) && tag.contains(&class) && tag.contains(label)),
            "missing {element} with {class} {label}",
        );
    }
    assert!(html.contains("run <code>temper</code>."));
}

#[test]
fn start_over_reaps_the_numbered_forge_and_serves_the_fresh_seed() {
    let mut page = Page::start(facts::whiteboard(), WHITEBOARD.name.as_bytes()).expect("hosted Whiteboard");
    let mut git = story::parameters(page.world()).forge;
    let seed = git.forge.borrow().domain.branch(REPOSITORY, MAIN).expect("main in the screenplay seed");
    assert_eq!(groups(&page).count(), 0, "no standing fake answers the first start");
    assert!(!file_exists(&page, 1, HANDOVER), "no prefilled handover");

    press(&mut page, Role::Button, "Try the playground");
    let (first, first_project) = open_group(&mut page);
    assert_arrival_markup(&page);
    assert!(file_exists(&page, first, HANDOVER), "the first start supplied its handover");
    let laid_main = git.forge.borrow().domain.branch(REPOSITORY, MAIN).expect("laid main");
    assert_ne!(laid_main, seed, "main opens on the laid history");
    let mutation =
        git.commit_tree(laid_main, None, [(b"old.txt".to_vec(), b"first group only".to_vec())].into(), b"old");
    assert!(git.forge.borrow().domain.object(mutation).is_some());

    press(&mut page, Role::Button, "Start over");
    page.until(page.now().saturating_add(WITHIN), |page| {
        let mut children = groups(page);
        let first = children.next().expect("first forge child");
        let second = children.next();
        if second.is_some() {
            assert_eq!(first.exit(), Some(skein_io::kernel::Exit::Code(0)), "first peer retired before the next start");
            assert!(first.is_empty(), "the retired peer holds no sockets or screenplay");
        }
        Ok(second.map(|_| ()))
    })
    .expect("the box starts a second child");
    assert!(!file_exists(&page, first, HANDOVER), "the old handover cannot start the second group");
    assert!(!file_exists(&page, first, "setup"), "the old numbered directory was removed");
    let (second, project) = open_group(&mut page);
    assert!(second > first, "the second start has its own forge number");
    assert_ne!(project, first_project, "the second laying has its own project");
    assert!(file_exists(&page, second, HANDOVER), "the second start supplied its handover");
    let fresh = git.forge.borrow();
    assert_eq!(fresh.domain.branch(REPOSITORY, MAIN), Some(laid_main), "fresh main has the laid landings");
    assert!(fresh.domain.object(mutation).is_none(), "the new fake does not inherit objects from the old fake");
    drop(fresh);

    // The Forgejo check and Git object must name the same laid cursor fix.
    page.until(page.now().saturating_add(WITHIN), |page| {
        let Process::Service(service) = &page.world().processes()[0] else { panic!("the service is first") };
        let engine = service.service.engine_domain().expect("same running service");
        let home = engine.project_home(project).expect("second project");
        let forge = engine.forge();
        let Some((head, branch)) = forge.changes().find_map(|(&task, row)| {
            (row.repository == home.provider && row.title.as_ref() == b"Fix cursor jitter at high zoom")
                .then(|| forge.change_ci(task).map(|ci| (ci.head, row.branch.as_ref())))
                .flatten()
        }) else {
            return Ok(None);
        };
        let git = git.forge.borrow();
        let tip = skein_fake_forge_domain::commit_count(&head).expect("fake commit id from Forgejo");
        assert_eq!(git.domain.branch(REPOSITORY, branch), Some(tip));
        assert!(git.domain.object(tip).is_some(), "the laid checking head is available to Git");
        Ok(Some(()))
    })
    .expect("HTTP and hosted Git agree on the fresh forge's laid cursor fix");
}
