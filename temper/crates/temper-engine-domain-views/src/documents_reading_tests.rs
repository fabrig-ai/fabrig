//! A read of a work's documents is pinned to the commit its ref held, selects an older version only from that
//! commit's history, pages the history by fifty, and answers a missing commit from the kept documents alone.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
use super::*;
use skein_lib::{Env, Queue, Time, Wall};

const TASK: u64 = 52;
const REPOSITORY: Repository = Repository { forge: 1, repository: 1 };
const HEAD: Commit = [0x11; 32];
const OLDER: Commit = [0x22; 32];
const ROOT: Commit = [0x33; 32];
const BUDGET: u32 = 65_536;
const PAGE_AT: Wall = Wall::from_nanos(7);

fn reply() -> ReplyTo {
    ReplyTo::new(skein_lib::Token::new(1110))
}

type Kept<'a> = (Commit, &'a [(&'a [u8], &'a [u8])]);

fn forge_with(kept: Option<Kept<'_>>) -> forge::Domain {
    let env = Env { limits: temper_engine_step_kit::start::limits().forge, now: Time::ZERO, wall: PAGE_AT };
    let mut forges = temper_limits_fixtures::start_forge::configured_forges();
    forges[0].web = Some(b"https://docs.example/forge/".as_slice().into());
    let mut forge = forge::Domain::new(
        &env.limits,
        7,
        forge::Config { push: None, namespace: b"test".as_slice().into(), writers: Box::new([]) },
        &[],
        &forges,
        false,
    )
    .expect("forge fixture");
    forge.restore_begin(PAGE_AT);
    let mut home = temper_limits_fixtures::start_forge::repository();
    home.owner = b"org".as_slice().into();
    home.name = b"repo".as_slice().into();
    let mut records = vec![forge::Stored::Repository(home)];
    if let Some((commit, files)) = kept {
        records.push(forge::Stored::KeptDocuments(forge::KeptDocuments {
            work: TASK,
            repository: REPOSITORY,
            commit,
            state: forge::KeptState::Kept {
                files: files
                    .iter()
                    .map(|(name, bytes)| forge::DocumentFile { name: (*name).into(), bytes: (*bytes).into() })
                    .collect(),
                left: 0,
            },
        }));
    }
    let mut requests = Queue::uncapped();
    for record in records {
        forge::step(&mut forge, &env, forge::Event::Restore { record }, &mut requests);
    }
    forge
}

fn reading(query: DocumentsRead) -> Reading {
    Reading::start(reply(), TASK, REPOSITORY, HEAD, query).expect("a read that starts")
}

fn show_at(at: &[u8]) -> DocumentsRead {
    DocumentsRead::Show { at: Some(at.into()) }
}

fn commit(id: Commit, message: &str) -> CommitMessage {
    CommitMessage { id, time: 5, parents: Box::new([]), message: message.as_bytes().into() }
}

fn file(head: Commit, name: &str, bytes: &str) -> Answer {
    Answer::File { head, path: name.as_bytes().into(), bytes: bytes.as_bytes().into(), truncated: false }
}

fn directory(names: &[(&str, EntryKind)]) -> Answer {
    let entries = names.iter().map(|(name, kind)| Entry { name: name.as_bytes().into(), kind: *kind }).collect();
    Answer::Directory { head: HEAD, path: Box::default(), entries, truncated: false }
}

fn refusal(response: Option<Response>) -> String {
    let Some(Response::Show(Err(words))) = response else { panic!("a refused show: {response:?}") };
    String::from_utf8_lossy(&words).into_owned()
}

#[test]
fn a_show_reads_the_documents_files_by_name_at_the_commit_its_ref_held() {
    let forge = forge_with(None);
    let mut reading = reading(DocumentsRead::Show { at: None });
    assert_eq!(reading.next(BUDGET), Read::File { head: HEAD, path: Box::default(), max_bytes: BUDGET });
    // Only the markdown files of the directory are documents, and each is read by name, in name order.
    let listing = directory(&[
        ("z.md", EntryKind::File),
        ("a plan.md", EntryKind::File),
        ("notes.txt", EntryKind::File),
        ("nested.md", EntryKind::Directory),
    ]);
    assert!(matches!(reading.accept(&forge, listing), Ok(None)));
    for (name, text) in [("a plan.md", "save 51\n"), ("z.md", "second\n")] {
        assert_eq!(
            reading.next(BUDGET),
            Read::File { head: HEAD, path: name.as_bytes().into(), max_bytes: BUDGET.min(forge::GOAL_PLAN_FILE_BYTES) }
        );
        let answered = reading.accept(&forge, file(HEAD, name, text)).expect("a file the read asked for");
        if name == "z.md" {
            let Some(Response::Show(Ok(shown))) = answered else { panic!("the documents: {answered:?}") };
            assert_eq!((shown.commit, shown.kept), (HEAD, false));
            let names: Vec<_> = shown.files.iter().map(|file| file.name.as_ref()).collect();
            assert_eq!(names, [b"a plan.md".as_slice(), b"z.md"]);
            assert_eq!(shown.files[0].bytes.as_ref(), b"save 51\n");
            let link = String::from_utf8_lossy(&shown.files[0].link).into_owned();
            let hex = String::from_utf8_lossy(&forge::commit_text(&HEAD)).into_owned();
            assert_eq!(link, format!("https://docs.example/forge/org/repo/src/commit/{hex}/a%20plan.md"));
        } else {
            assert!(answered.is_none(), "{name}: more files to read");
        }
    }
}

#[test]
fn an_answer_from_another_commit_or_cut_short_is_refused_not_shown() {
    let forge = forge_with(None);
    let mut other = reading(DocumentsRead::Show { at: None });
    let from_elsewhere =
        Answer::Directory { head: OLDER, path: Box::default(), entries: Box::new([]), truncated: false };
    assert_eq!(other.accept(&forge, from_elsewhere).unwrap_err(), Error::InvalidAnswer);
    let mut cut = reading(DocumentsRead::Show { at: None });
    let truncated = Answer::Directory { head: HEAD, path: Box::default(), entries: Box::new([]), truncated: true };
    assert!(matches!(cut.accept(&forge, truncated).unwrap_err(), Error::TooLarge(_)));
    let mut listed = reading(DocumentsRead::Show { at: None });
    assert!(matches!(listed.accept(&forge, directory(&[("a.md", EntryKind::File)])), Ok(None)));
    let wrong_file = file(OLDER, "a.md", "x");
    assert_eq!(listed.accept(&forge, wrong_file).unwrap_err(), Error::InvalidAnswer);
}

#[test]
fn an_older_version_is_chosen_from_the_pinned_history_by_its_text_or_one_unique_prefix() {
    let forge = forge_with(None);
    let older = String::from_utf8(forge::commit_text(&OLDER).to_vec()).unwrap();
    let history = |ids: &[Commit]| Answer::Commits {
        commits: ids.iter().map(|id| commit(*id, "Write the plan")).collect(),
        more: false,
    };
    for selector in [older.as_str(), &older[..12]] {
        let mut reading = reading(show_at(selector.as_bytes()));
        assert_eq!(reading.next(BUDGET), Read::History { head: HEAD, page: 1 }, "{selector}");
        assert!(matches!(reading.accept(&forge, history(&[HEAD, OLDER, ROOT])), Ok(None)), "{selector}");
        assert_eq!(reading.next(BUDGET), Read::File { head: OLDER, path: Box::default(), max_bytes: BUDGET });
    }
    // The documents' own head needs no history.
    let head = String::from_utf8(forge::commit_text(&HEAD).to_vec()).unwrap().to_uppercase();
    assert_eq!(
        reading(show_at(head.as_bytes())).next(BUDGET),
        Read::File { head: HEAD, path: Box::default(), max_bytes: BUDGET }
    );
    // A commit that is no version, a prefix of two, and a selector of no commit's shape are all no version.
    let unknown = b"a1a1a1a1a1a1";
    let mut none = reading(show_at(unknown));
    assert!(matches!(none.accept(&forge, history(&[HEAD, OLDER, ROOT])), Ok(Some(_))));
    let twins = [[0x44; 32], {
        let mut other = [0x44; 32];
        other[31] = 0x45;
        other
    }];
    let prefix = String::from_utf8(forge::commit_text(&twins[0])[..12].to_vec()).unwrap();
    let mut ambiguous = reading(show_at(prefix.as_bytes()));
    let answered = ambiguous.accept(&forge, history(&[HEAD, twins[0], twins[1]]));
    assert_eq!(refusal(answered.expect("an answer")), format!("{prefix} is no version of task {TASK}'s documents"));
    for selector in [b"a1a1a1".as_slice(), b"not a commit text at all"] {
        let started = Reading::start(reply(), TASK, REPOSITORY, HEAD, show_at(selector));
        let Err((_, Response::Show(Err(words)))) = started else { panic!("a selector of no commit's shape") };
        assert_eq!(
            String::from_utf8_lossy(&words),
            format!("{} is no version of task {TASK}'s documents", String::from_utf8_lossy(selector))
        );
    }
    let mut unpinned = reading(show_at(&older.as_bytes()[..12]));
    assert_eq!(
        unpinned.accept(&forge, history(&[OLDER, ROOT])).unwrap_err(),
        Error::InvalidAnswer,
        "page 1 starts at the head"
    );
}

#[test]
fn a_versions_page_is_fifty_rows_of_the_pinned_history_and_a_later_page_skips_whole_forge_pages() {
    let forge = forge_with(None);
    let ids = |from: u8, count: u8| -> Vec<Commit> { (from..from + count).map(|number| [number; 32]).collect() };
    let page = |ids: Vec<Commit>, more| Answer::Commits {
        commits: ids
            .into_iter()
            .enumerate()
            .map(|(index, id)| {
                commit(if index == 0 && id == [1; 32] { HEAD } else { id }, "save\r\n\nThe body is not a subject.")
            })
            .collect(),
        more,
    };
    let mut first = reading(DocumentsRead::Versions { page: 1 });
    assert_eq!(first.next(BUDGET), Read::History { head: HEAD, page: 1 });
    let Ok(Some(Response::Versions(Ok(shown)))) = first.accept(&forge, page(ids(1, 50), true)) else {
        panic!("a full first page")
    };
    assert_eq!((shown.commits.len(), shown.more), (50, true));
    assert_eq!(shown.commits[0].commit, HEAD);
    assert_eq!(shown.commits[0].subject.as_ref(), b"save", "the subject is the message's first line");
    let mut second = reading(DocumentsRead::Versions { page: 2 });
    assert!(
        matches!(second.accept(&forge, page(ids(1, 50), true)), Ok(None)),
        "page 2 begins at the forge's second page"
    );
    assert_eq!(second.next(BUDGET), Read::History { head: HEAD, page: 2 });
    let Ok(Some(Response::Versions(Ok(shown)))) = second.accept(&forge, page(ids(51, 3), false)) else {
        panic!("the last page")
    };
    assert_eq!((shown.commits.len(), shown.more), (3, false));
    let Err((_, Response::Versions(Err(words)))) =
        Reading::start(reply(), TASK, REPOSITORY, HEAD, DocumentsRead::Versions { page: 0 })
    else {
        panic!("page 0 is refused")
    };
    assert_eq!(words.as_ref(), b"page starts at 1");
}

#[test]
fn a_commit_the_forge_lost_is_answered_from_the_kept_documents_only_when_they_are_that_commit() {
    let kept: &[(&[u8], &[u8])] = &[(b"a plan.md", b"retained\n")];
    let forge = forge_with(Some((HEAD, kept)));
    let Response::Show(Ok(shown)) = reading(DocumentsRead::Show { at: None }).failed(&forge, Error::Missing) else {
        panic!("the kept documents")
    };
    assert_eq!((shown.commit, shown.kept), (HEAD, true));
    assert_eq!(shown.files[0].bytes.as_ref(), b"retained\n");
    let missing = forge::forge_error_words(Error::Missing);
    // A history read, another commit's kept documents, and another refusal are shown as the forge said them.
    let Response::Versions(Err(words)) = reading(DocumentsRead::Versions { page: 1 }).failed(&forge, Error::Missing)
    else {
        panic!("a refused history")
    };
    assert_eq!(words, missing);
    let other = forge_with(Some((OLDER, kept)));
    let Response::Show(Err(words)) = reading(DocumentsRead::Show { at: None }).failed(&other, Error::Missing) else {
        panic!("a refused show")
    };
    assert_eq!(words, missing);
    let Response::Show(Err(words)) = reading(DocumentsRead::Show { at: None }).failed(&forge, Error::Forbidden) else {
        panic!("a refused show")
    };
    assert_eq!(words, forge::forge_error_words(Error::Forbidden));
}

#[test]
fn a_task_with_no_documents_has_words_for_each_read_and_a_task_the_reader_cannot_see_has_no_project() {
    for query in [DocumentsRead::Show { at: None }, DocumentsRead::Versions { page: 1 }] {
        let (Response::Show(Err(words)) | Response::Versions(Err(words))) = no_documents(TASK, &query) else {
            panic!("a refusal")
        };
        assert_eq!(String::from_utf8_lossy(&words), format!("task {TASK} has no documents"));
    }
    // A task the reader's read did not show is in no project for them, whatever scope they ask in.
    for why in [Why::Unknown, Why::Busy, Why::Gone] {
        for scope in [ApplicationScope::Deployment, ApplicationScope::Project(1), ApplicationScope::Own] {
            assert_eq!(scoped_project(&TaskAnswer::None(why), scope), Err(why));
        }
    }
}
