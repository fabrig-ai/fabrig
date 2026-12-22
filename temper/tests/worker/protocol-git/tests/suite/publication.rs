//! A kind 8 assignment through the worker and Git protocol boundaries.
use temper_protocol_worker_wire::v1::Record;
use temper_worker_domain_world::whole::write;

#[test]
fn publish_ways_joins_the_assignment_and_git_create_receipt() {
    use temper_protocol_worker_wire::{decode_publish_ways_result, v1};
    use temper_worker_domain::wire;
    use temper_worker_service::worker_settings::{job_kinds, publish_ways_bound, write_bound};
    use write::Publication::{
        AdmissionLost, AtProposal, Collision, Denied, Fresh, Identical, LostAfterCollision, LostAfterCreate, MovedBase,
        Refused, WrongAnswer,
    };
    let publish = publish_ways_bound();
    assert_eq!(publish.kind.0, 8);
    assert_eq!(
        jig_domain_fleet::job_short(&[write_bound()], publish).expect("older worker").why,
        jig_domain_fleet::JobShort::Kind
    );
    let declared: Vec<_> = job_kinds().iter().map(|kind| kind.bound).collect();
    assert_eq!(jig_domain_fleet::job_short(&declared, publish), None);
    for case in [
        Fresh,
        Identical,
        MovedBase,
        AtProposal,
        Collision,
        LostAfterCollision,
        LostAfterCreate,
        Denied,
        WrongAnswer,
        AdmissionLost,
        Refused,
    ] {
        let receipt = write::publication(341, case, through_worker_wire, |op, done| create_transcript(op, done, case))
            .unwrap_or_else(|error| panic!("{case:?}: {error}"));
        if let Some(receipt) = receipt {
            let bytes = temper_worker_service::worker_route::publication(receipt);
            let decoded = decode_publish_ways_result(&bytes).expect("versioned receipt").outcome;
            assert_eq!(
                decoded,
                match receipt {
                    wire::Publication::Pushed { commit } => v1::Publication::Pushed(v1::Commit { commit }),
                    wire::Publication::Exists => v1::Publication::Exists,
                }
            );
        }
    }
}

fn through_worker_wire(event: temper_worker_domain::Event) -> temper_worker_domain::Event {
    use temper_protocol_worker_wire::{self as wire, v1};
    use temper_worker_domain::{
        Event,
        wire::{Access, Start},
    };
    let Event::AssignJob { mut job, items: Ok(items), spec: Ok(spec) } = event else { panic!("publish assignment") };
    let [item] = items.repositories.as_ref() else { panic!("one repository") };
    let address = item.address.as_resolved().expect("resolved publishing checkout address");
    let (Start::Commit { commit }, Access::CreateOnly { branch }) = (&item.start, &item.access) else {
        panic!("pinned base and one absent destination")
    };
    let limits = &v1::CEILINGS;
    let mut repositories = skein_lib::List::with_capacity(1);
    repositories
        .push(v1::Repository {
            tag: item.tag,
            name: item.name.clone(),
            remote: address.remote.clone(),
            git: address.git.clone(),
            start: v1::Start::Commit(v1::Commit { commit: *commit }),
            access: v1::Access::CreateOnly(v1::Branch { branch: branch.clone() }),
            identity: item.identity,
            account: item.account,
            save: item.save.clone(),
            admit: item.admit,
            copy: item.copy,
        })
        .expect("one repository");
    let part = jig_protocol_worker_wire::Part {
        token: job.workspace.as_ref().expect("workspace token").items,
        bytes: v1::Items {
            confined: false,
            files: None,
            repositories,
            rerun: None,
            hook_timeout_max_seconds: items.hook_timeout_max_seconds,
            documents: None,
            read_goals: false,
            read_offer_wake: false,
            offer_answers: false,
            check_offer_way: false,
        }
        .encode(limits)
        .expect("encode publishing items"),
    };
    let request = spec.write.expect("write request");
    let mut files = skein_lib::List::with_capacity(64);
    for file in request.files {
        files.push(v1::WriteFile { path: file.path, text: file.text }).expect("bounded file batch");
    }
    job.spec = v1::JobSpec {
        command: Box::new([]),
        request: wire::encode_write_request(&v1::WriteRequest { message: request.message, files }),
        refusal: false,
        result: 512,
        outdated: false,
    }
    .encode(limits)
    .expect("encode publish spec");
    Event::AssignJob {
        items: temper_worker_service::worker_route::job_items(&job, &[part], limits),
        spec: temper_worker_service::worker_route::job_spec(job.kind, &job.spec, limits),
        job,
    }
}

fn create_transcript(
    op: temper_worker_domain::checkout::git::Op,
    done: temper_worker_domain::checkout::git::Done,
    case: write::Publication,
) -> temper_worker_domain::checkout::git::Done {
    use temper_worker_domain::checkout::git::{self, Done, Fault};
    use temper_worker_protocol_git::invocation::{self, Command};
    use temper_worker_protocol_git_world::{
        io::Invocation,
        referee::{Expected, Verdict},
        world::{self, Scenario, Stop},
    };
    let git::Op::Create { remote, branch, commit, .. } = &op else { panic!("the worker must send Create") };
    let command = Command::Create { remote: remote.clone(), branch: branch.clone(), commit: *commit };
    let argv = invocation::arguments_for(&op, &command);
    let head = invocation::hex(*commit);
    let refname = [b"refs/heads/", branch.as_ref()].concat();
    let lease = [b"--force-with-lease=", refname.as_slice(), b":"].concat();
    let refspec = [head.as_ref(), b":", refname.as_slice()].concat();
    assert_eq!(
        argv[argv.len() - 6..].iter().map(AsRef::as_ref).collect::<Vec<_>>(),
        [b"push".as_slice(), b"--porcelain", lease.as_slice(), b"--", remote.as_ref(), refspec.as_slice(),]
    );
    let (flag, summary, exit): (&[u8], &[u8], u8) = match &done {
        Done::Succeeded => (b"*".as_slice(), b"[new branch]".as_slice(), 0),
        Done::Exists if case == write::Publication::AtProposal => (b"=", b"[up to date]", 0),
        Done::Exists => (b"!", b"[rejected] (stale info)", 1),
        Done::Failed { fault: Fault::Refused } => (b"!", b"[remote rejected] (hook declined)", 1),
        Done::Failed { fault: Fault::Broken } => (b"", b"", 128),
        other => panic!("no transcript fixture for {other:?}"),
    };
    let stdout =
        if flag.is_empty() { Vec::new() } else { [flag, b"\t", refspec.as_slice(), b"\t", summary, b"\n"].concat() };
    let expected = match done {
        Done::Failed { fault } => Expected::fault(fault),
        done => Expected::done(done),
    };
    let scenario = Scenario {
        op,
        script: temper_worker_protocol_git_world::io::Script {
            invocations: [Invocation::scripted(b"push", exit, &stdout, b"")].into(),
            ..Default::default()
        },
        stop: Stop::None,
        expected,
        identity: true,
        files: std::collections::BTreeMap::new(),
    };
    let mut outcome = world::run(&scenario, 341);
    assert_eq!(outcome.spawns, 1, "one Create, with no checking or retrying");
    assert_eq!(outcome.verdict, Verdict::Passed);
    outcome.terminals.pop().expect("create terminal").1
}
