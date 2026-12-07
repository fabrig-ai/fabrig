use super::*;
use skein_forge::api::{Answer, Read};

const FORGEJO: &str = ".forgejo/workflows";
const GITHUB: &str = ".github/workflows";
const GATE: &[u8] = b"format = 1\n\n# Gate\n\n[[gates]]\nname = 'gate'\nworkflow = 'gate.yml'\nblocking = true\n";
const TIER: &str = "[[tiers]]\nname = 'nightly'\nworkflow = 'nightly.yml'\nartifact = 'tests'\nformat = 'lines'\n";

fn list_at(path: &str) -> Read {
    Read::File { head: HEAD, path: path.as_bytes().into(), max_bytes: FILE_BYTES }
}

fn branch(name: &str) -> Read {
    Read::Branch { branch: name.as_bytes().into() }
}

fn faults(reading: &Reading) -> Vec<String> {
    reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(reading)).faults.iter().map(shown).collect()
}

#[test]
fn workflows_use_the_forges_directory_and_require_regular_files() {
    for (workflows, forgejo, github, directories, missing_at) in [
        (Workflows::Forgejo, Some(Some(EntryKind::File)), None, &[FORGEJO][..], None),
        (Workflows::Forgejo, Some(None), Some(EntryKind::File), &[FORGEJO][..], Some(FORGEJO)),
        (Workflows::Forgejo, Some(Some(EntryKind::Link)), None, &[FORGEJO][..], Some(FORGEJO)),
        (Workflows::Forgejo, Some(Some(EntryKind::Directory)), None, &[FORGEJO][..], Some(FORGEJO)),
        (Workflows::Forgejo, None, Some(EntryKind::File), &[FORGEJO, GITHUB][..], None),
        (Workflows::Forgejo, None, None, &[FORGEJO, GITHUB][..], Some(GITHUB)),
        (Workflows::GitHub, Some(Some(EntryKind::File)), None, &[GITHUB][..], Some(GITHUB)),
        (Workflows::GitHub, None, Some(EntryKind::File), &[GITHUB][..], None),
    ] {
        let mut tree = tree(&[At::File(CI, GATE)]);
        if let Some(entry) = forgejo {
            tree.dir(FORGEJO);
            if let Some(kind) = entry {
                tree.entry(".forgejo/workflows/gate.yml", kind);
            }
        }
        if let Some(kind) = github {
            tree.entry(".github/workflows/gate.yml", kind);
        }
        let (reading, reads) = tree.read_with_workflows(FILE_BYTES, workflows);
        let expected: Vec<_> = [ROOT, CI].into_iter().chain(directories.iter().copied()).map(list_at).collect();
        assert_eq!(reads, expected);
        if let Some(dir) = missing_at {
            assert_eq!(
                faults(&reading),
                [format!("{CI}:5: `workflow` names `gate.yml`, and {dir}/gate.yml is missing")]
            );
        } else {
            assert_eq!(faults(&reading), Vec::<String>::new());
        }
    }
}

#[test]
fn each_distinct_named_tier_branch_is_read_once_after_workflows() {
    let source = format!(
        "{}{TIER}branch = 'release'\n\n{TIER}branch = 'release'\n\n{TIER}branch = 'goal'\n\n{TIER}\n{TIER}branch = 'support'\n",
        "\n".repeat(19),
    );
    let mut tree = tree(&[At::File(CI, source.as_bytes())]);
    tree.entry(".forgejo/workflows/nightly.yml", EntryKind::File);
    tree.add_branch("support");
    let expected = [list_at(ROOT), list_at(CI), list_at(FORGEJO), branch("release"), branch("support")];
    let (reading, reads) = tree.read_with_workflows(FILE_BYTES, Workflows::Forgejo);
    assert_eq!(reads, expected);
    assert_eq!(
        faults(&reading),
        [
            ".temper/ci.toml:20: `branch` names `release`, which this repository doesn't have",
            ".temper/ci.toml:27: `branch` names `release`, which this repository doesn't have",
        ],
    );
    tree.add_branch("release");
    let (reading, reads) = tree.read_with_workflows(FILE_BYTES, Workflows::Forgejo);
    assert_eq!(reads, expected);
    assert_eq!(faults(&reading), Vec::<String>::new());
}

#[test]
fn tier_workflow_faults_follow_file_order_and_precede_branch_faults() {
    let source = [TIER.as_bytes(), b"branch = 'release'\n", GATE.strip_prefix(b"format = 1\n").unwrap()].concat();
    let (reading, _) =
        tree(&[At::File(CI, &source), At::Listing(FORGEJO)]).read_with_workflows(FILE_BYTES, Workflows::Forgejo);
    assert_eq!(
        faults(&reading),
        [
            ".temper/ci.toml:1: `workflow` names `nightly.yml`, and .forgejo/workflows/nightly.yml is missing",
            ".temper/ci.toml:10: `workflow` names `gate.yml`, and .forgejo/workflows/gate.yml is missing",
            ".temper/ci.toml:1: `branch` names `release`, which this repository doesn't have",
        ],
    );
}

#[test]
fn failed_or_mismatched_ci_answers_leave_the_read_pending() {
    let source = format!("{TIER}branch = 'release'\n");
    let tree = tree(&[At::File(CI, source.as_bytes()), At::File(".github/workflows/nightly.yml", b"")]);
    let mut reading = Reading::new(HEAD, FILE_BYTES, Workflows::GitHub);
    for request in [list_at(ROOT), list_at(CI)] {
        assert_eq!(reading.next(), Some(request.clone()));
        reading.take(&tree.answer_for(&request)).expect("the file and its listing read");
    }
    for (request, wrong_answers) in [
        (
            list_at(GITHUB),
            [
                Ok(directory([0; 32], GITHUB, &[], false)),
                Ok(directory(HEAD, FORGEJO, &[], false)),
                Ok(file(HEAD, GITHUB, b"", false)),
                Err(Error::Forbidden),
            ],
        ),
        (
            branch("release"),
            [
                Ok(directory(HEAD, GITHUB, &[], false)),
                Ok(Answer::Done),
                Ok(Answer::Branches(Box::default())),
                Err(Error::Timeout),
            ],
        ),
    ] {
        assert_eq!(reading.next(), Some(request.clone()));
        for answer in wrong_answers {
            assert_eq!(reading.take(&answer), Err(Unread));
            assert_eq!(reading.next(), Some(request.clone()));
            assert_eq!(faults(&reading), Vec::<String>::new());
        }
        let answer =
            if let Read::Branch { .. } = request { Ok(Answer::Commit(HEAD)) } else { tree.answer_for(&request) };
        reading.take(&answer).expect("a matching answer completes the read");
    }
    assert!(reading.next().is_none());
    assert_eq!(faults(&reading), Vec::<String>::new());
}
