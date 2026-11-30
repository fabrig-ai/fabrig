//! The head checkout and delivery against real Git in an owned Forgejo.
use super::{delivery_spec, view_fixture};
use skein_lib::Token;
use std::{fs, str};
use temper_worker_domain_checkout::{self as checkout, git};
use temper_worker_protocol_git::invocation;

#[test]
fn a_prepared_head_reaches_its_own_branch_with_the_base_entry_through_real_git() {
    let (_scratch, _forge, mut world, remote) = view_fixture("prepared-head");
    let address = str::from_utf8(&remote).expect("forgejo URL");
    world.run_git(".", &["clone", address, "seed"]);
    let seed = world.root.join("seed");
    world.run_git("seed", &["switch", "-c", "goal"]);
    fs::create_dir(seed.join(".goal")).expect("plan directory");
    fs::write(seed.join(".goal/a.md"), b"the goal's private plan\n").expect("plan");
    fs::create_dir(seed.join("src")).expect("source directory");
    fs::write(seed.join("src/x.rs"), b"fn x() {}\n").expect("source file");
    world.run_git("seed", &["add", "."]);
    world.run_git("seed", &["commit", "-m", "source"]);
    let source = id(&world.run_git("seed", &["rev-parse", "HEAD"]));
    world.run_git("seed", &["push", "origin", "goal", "goal:refs/heads/prepared"]);

    world.run_git("seed", &["switch", "main"]);
    fs::create_dir(seed.join(".goal")).expect("base directory");
    fs::write(seed.join(".goal/b.md"), b"the base's plan\n").expect("base plan");
    fs::write(seed.join("base-only"), b"not part of the projection\n").expect("base file");
    world.run_git("seed", &["add", "."]);
    world.run_git("seed", &["commit", "-m", "base"]);
    let base = id(&world.run_git("seed", &["rev-parse", "HEAD"]));
    world.run_git("seed", &["push", "origin", "main"]);

    let source_hex = invocation::hex(source);
    let short = str::from_utf8(&source_hex[..12]).expect("short source id");
    let title = format!("Prepare goal 7's landing at {short}");
    let mut spec = delivery_spec(
        &remote,
        b"prepared",
        checkout::Start::Head {
            branch: b"prepared".as_slice().into(),
            request: Box::new(checkout::HeadSpec { source, base, title: title.as_bytes().into() }),
        },
    );
    spec.repositories[0].expected = Some(source);
    let checkout::Request::Prepared { prepared: checkout::Prepared::Ready { workspace, .. }, .. } =
        world.finish(checkout::Event::Prepare { client: Token::new(1), spec })
    else {
        panic!("projected checkout")
    };
    let hold = world.hold.expect("held checkout");
    let checkout::Request::Pushed { outcome: checkout::Outcome::Pushed { landings, .. }, .. } =
        world.finish(checkout::Event::Push {
            way: None,
            hold,
            message: checkout::Message { title: b"job 5".as_slice().into(), body: Box::new([]) },
        })
    else {
        panic!("projected head delivered")
    };
    let [checkout::Landing::Landed { commit }] = landings.as_ref() else { panic!("landed: {landings:?}") };
    let head = invocation::hex(*commit);
    let head = str::from_utf8(&head).expect("head id");
    let directory = format!("workspaces/{}/specimen", workspace.raw());
    assert_eq!(
        world.worker(&directory, &["show", "-s", "--format=%P%n%s%n%an <%ae>%n%cn <%ce>", head]),
        format!(
            "{}\n{title}\nWriter <writer@example.invalid>\nWriter <writer@example.invalid>\n",
            str::from_utf8(&source_hex).expect("source id")
        )
    );
    let base_hex = invocation::hex(base);
    let base_hex = str::from_utf8(&base_hex).expect("base id");
    assert_eq!(
        world.worker(&directory, &["rev-parse", &format!("{head}:.goal")]),
        world.worker(&directory, &["rev-parse", &format!("{base_hex}:.goal")])
    );
    let source_hex = str::from_utf8(&source_hex).expect("source id");
    assert_eq!(
        world.worker(&directory, &["rev-parse", &format!("{head}:src/x.rs")]),
        world.worker(&directory, &["rev-parse", &format!("{source_hex}:src/x.rs")])
    );
    assert_eq!(world.worker(&directory, &["ls-tree", "--name-only", "-r", head]), ".goal/b.md\nREADME.md\nsrc/x.rs\n");
    let published = world.run_git("seed", &["ls-remote", "origin", "refs/heads/prepared", "refs/heads/goal"]);
    assert_eq!(published, format!("{source_hex}\trefs/heads/goal\n{head}\trefs/heads/prepared\n").into_bytes());
    world.release();
}

fn id(line: &[u8]) -> git::Commit {
    invocation::object(line.strip_suffix(b"\n").expect("complete git line")).expect("full commit id")
}
