//! Builder shapes whose environment the component augments or withholds.
use super::{
    Command, Contents, Examples, Format, Op, Project, RealHead, Roots, Side, TreeMerge, Trees, check_one, git,
    invocation,
};
use skein_io::kernel::Spawn;
use std::collections::BTreeMap;
use temper_worker_protocol_git_world::{
    fixtures,
    io::{Invocation, Node, Script, is_command},
    referee::{Expected, Verdict},
    world::{Scenario, Stop, World},
};

pub(super) fn check_worker_environments(examples: &Examples) {
    let mut world = World::new(fixtures::SEED, BTreeMap::new());
    world.below.environments = Some(Vec::new());
    queries(&mut world, examples);
    supplied_trees(&mut world, examples);
    contents(&mut world, examples);
    private_index(&mut world, examples);
    world.shutdown();
}

fn queries(world: &mut World, examples: &Examples) {
    let scenario = fixtures::fetch();
    let Op::Fetch { at, into, remote, .. } = &scenario.op else { panic!("fetch fixture") };
    check_script(
        world,
        &scenario,
        &[
            Command::Fetch {
                remote: remote.clone(),
                source: invocation::Source::Default,
                into: *into,
                workspace: at.workspace,
            },
            Command::UpdateRef { into: *into, commit: fixtures::TWO },
        ],
    );
    for present in [false, true] {
        let scenario = fixtures::counts(present);
        let Op::Counts { at, remote, .. } = &scenario.op else { panic!("counts fixture") };
        let update = if present {
            let captured = Invocation::captured("counts-present");
            let target = format!("refs/temper/{}/counts", at.workspace.raw());
            let commit = temper_worker_protocol_git::output::fetched(&captured.stdout, target.as_bytes())
                .expect("counts commit");
            Command::UpdateCounts { commit }
        } else {
            Command::DeleteCounts
        };
        check_script(
            world,
            &scenario,
            &[Command::FetchCounts { remote: remote.clone(), workspace: at.workspace }, update],
        );
    }
    let op = Op::Tracked { at: examples.at.clone(), commit: examples.one };
    probe(
        world,
        op,
        [
            (Command::Tracked { commit: examples.one, staged: None }, b"file\0".to_vec()),
            (
                Command::Tracked { commit: examples.one, staged: Some(Box::new([b"file".as_slice().into()])) },
                Vec::new(),
            ),
        ],
        BTreeMap::new(),
    );
}

fn supplied_trees(world: &mut World, examples: &Examples) {
    use TreeMerge::{Checkout, Commit, Connected, Head, Import, Merge, Restore, Types};
    let (one, two) = (examples.one, examples.two);
    let trees = Trees { base: one, head: two, theirs: two };
    let real = RealHead { commit: one, format: Format::Sha1 };
    let op = Op::Merge { at: examples.at.clone(), theirs: two, trees: Some(trees), identity: 1, account: None };
    probe(
        world,
        op,
        [
            (Command::TreeMerge(Head), line(one)),
            (Command::TreeMerge(Types { trees, real }), b"tree\ntree\ntree\n".to_vec()),
            (Command::TreeMerge(Import { trees, real }), Vec::new()),
            (Command::TreeMerge(Connected { trees, real }), Vec::new()),
            (Command::TreeMerge(Commit { tree: one, side: Side::Base, real }), line(one)),
            (Command::TreeMerge(Commit { tree: two, side: Side::Head { base: one }, real }), line(two)),
            (Command::TreeMerge(Commit { tree: two, side: Side::Theirs { base: one, head: two }, real }), line(two)),
            (Command::TreeMerge(Checkout { head: two, theirs: two, real }), Vec::new()),
            (Command::TreeMerge(Merge { theirs: two, real }), Vec::new()),
            (Command::TreeMerge(Restore { real, conflict: false }), Vec::new()),
        ],
        BTreeMap::new(),
    );
}

fn contents(world: &mut World, examples: &Examples) {
    let (one, two) = (examples.one, examples.two);
    let roots = Roots::Merge(Box::new([two, one]));
    let missing = [b"?", invocation::hex(two).as_ref(), b"\n"].concat();
    probe(
        world,
        Op::Contents { at: examples.at.clone(), theirs: two, identity: 1, account: None },
        [
            (Command::Contents(Contents::Bases { theirs: two }), line(one)),
            (Command::Contents(Contents::Missing { roots: roots.clone(), previous: None }), missing.clone()),
            (Command::Contents(Contents::Fetch { roots, input: line(two).into(), again: None }), Vec::new()),
        ],
        BTreeMap::new(),
    );

    let op = Op::ProjectHead {
        at: examples.at.clone(),
        base: one,
        tip: one,
        source: two,
        title: b"Project".as_slice().into(),
        identity: 1,
        account: None,
    };
    let tree = one;
    probe(
        world,
        op,
        [
            (Command::Project(Project::Base { commit: one }), Vec::new()),
            (Command::Project(Project::Source { commit: two, goal: Box::new([]) }), Vec::new()),
            (Command::Project(Project::Make { entries: Box::new([]) }), line(tree)),
            (Command::Project(Project::Tip { commit: one, tree }), line(two)),
            (Command::CommitTree { tree, parent: one, merging: Some(two) }, line(two)),
            (Command::Contents(Contents::Missing { roots: Roots::Projected(two), previous: None }), missing),
            (
                Command::Contents(Contents::Fetch {
                    roots: Roots::Projected(two),
                    input: line(two).into(),
                    again: None,
                }),
                Vec::new(),
            ),
        ],
        BTreeMap::new(),
    );
}

fn private_index(world: &mut World, examples: &Examples) {
    // Five unmerged paths exceed this world's four-path page, so checking a
    // second page uses the worker's private index rather than the run's index.
    const INDEX: &[u8] = b"file0\0file1\0file2\0file3\0file4\0";
    const FIRST_PAGE: &[u8] = b"file0\0file1\0file2\0file3\0";
    let files = BTreeMap::from([
        (invocation::git_dir(&examples.at).into_vec(), Node::Directory),
        ([&*invocation::git_dir(&examples.at), b"/index"].concat(), Node::File(INDEX.into())),
        (invocation::place(&examples.at).into_vec(), Node::Directory),
    ]);
    let op = examples.commit(Some(examples.two), false);
    probe(
        world,
        op,
        [
            (Command::Unmerged, INDEX.to_vec()),
            (Command::UpdateIndex { paths: FIRST_PAGE.into() }, Vec::new()),
            (Command::Unmerged, Vec::new()),
        ],
        files,
    );
}

fn line(commit: git::Commit) -> Vec<u8> {
    [invocation::hex(commit).as_ref(), b"\n"].concat()
}

// Cancel at the final spawn: the test observes its admission, not the
// operation's outcome from these scripted replies.
fn probe<const N: usize>(world: &mut World, op: Op, steps: [(Command, Vec<u8>); N], files: BTreeMap<Vec<u8>, Node>) {
    let (commands, stdout): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
    let script = Script {
        invocations: commands
            .iter()
            .zip(stdout)
            .map(|(command, stdout)| {
                let args = invocation::arguments_for(&op, command);
                let subcommand = args
                    .iter()
                    .skip(2 * invocation::SETTINGS.len())
                    .find(|word| is_command(word))
                    .expect("command word");
                Invocation::scripted(subcommand, 0, &stdout, b"")
            })
            .collect(),
        read_stdin_to_end: true,
        ..Script::default()
    };
    let scenario = Scenario {
        op,
        script,
        stop: Stop::Cancel(u32::try_from(N).expect("short script")),
        expected: Expected::fault(git::Fault::Cancelled),
        identity: true,
        files,
    };
    check_script(world, &scenario, &commands);
}

fn check_script(world: &mut World, scenario: &Scenario, commands: &[Command]) {
    let outcome = world.run(scenario).expect("builder script settles");
    assert_eq!(outcome.verdict, Verdict::Passed);
    assert_eq!(world.below.arguments.len(), commands.len());
    let env = world.below.environments.as_mut().expect("recording environments");
    for ((command, argv), env) in commands.iter().zip(&world.below.arguments).zip(env.drain(..)) {
        let args = invocation::arguments_for(&scenario.op, command);
        assert_eq!(&*args, argv, "builder arguments for {command:?}");
        let settings = fixtures::settings();
        let spawn = Spawn {
            reach: None,
            program: settings.git.expect("fixture program"),
            args,
            env,
            root: settings.root,
            dir: Box::new([]),
            pipes: Box::new([]),
        };
        check_one(&scenario.op, command, &spawn);
    }
}
