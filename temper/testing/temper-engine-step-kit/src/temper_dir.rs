//! Restored forge trees for ways and settings readout tests
//! (temper/docs/design/domain/forge/temper-dir-stock.md, 8).
use skein_lib::{Env, List, Queue};
use temper_engine_domain_forge as forge;

/// The commit of the restored project method.
pub const METHOD_COMMIT: skein_forge::api::Commit = [0xab; 32];

/// An owned repository for a project settings or ways read.
#[must_use]
pub fn repository(project: u32, home: bool, number: u32, name: &[u8]) -> forge::Repository {
    let mut repository = super::project_charters::owned_repository(1);
    repository.project = project;
    repository.home = home;
    repository.provider.repository = number;
    repository.name = name.into();
    repository.prefix = Box::new([]);
    repository.landing = b"trunk".as_slice().into();
    repository.settings.default_branch = repository.landing.clone();
    repository.settings.squash = false;
    repository.workflows = [b"checks.yml".as_slice(), b"ci.yml", b"fuzzy.yml"].map(Box::from).into();
    repository.checks = Box::new([3]);
    repository
}

/// The four repositories have a taken file, a newly saved file, a file not
/// taken at this start, and a taken file followed by a refusal, respectively.
pub fn file_rows_fixture(
    domain: &mut forge::Domain,
    forge_env: &Env<forge::Limits>,
    project: u32,
) -> [forge::RepositoryRevision; 4] {
    let mut out = Queue::uncapped();
    domain.restore_begin(forge_env.wall);
    let rows = [(1, b"taken".as_slice()), (2, b"waiting"), (3, b"absent"), (4, b"refused")].map(|(number, name)| {
        let repo = repository(project, false, number, name);
        let key = repo.provider;
        forge::step(domain, forge_env, forge::Event::Restore { record: forge::Stored::Repository(repo) }, &mut out);
        forge::RepositoryRevision {
            repository: key,
            project,
            number: u64::from(number),
            commit: Some([u8::try_from(number).expect("fixture repository number fits a byte"); 32]),
            files: Box::new([forge::DotTemperFile {
                path: b".temper/ci.toml".as_slice().into(),
                bytes: if number == 3 { b"format = 2\n" } else { b"format = 1\n" }.as_slice().into(),
            }]),
            observed: u64::from(number),
            refused: None,
        }
    });
    let keep = |forge: &mut forge::Domain, row: &forge::RepositoryRevision, out: &mut Queue<forge::Request>| {
        forge::step(
            forge,
            forge_env,
            forge::Event::Restore { record: forge::Stored::RepositoryRevision(row.clone()) },
            out,
        );
    };
    let [taken, waiting, not_taken, mut refused] = rows;
    for row in [&taken, &not_taken, &refused] {
        keep(domain, row, &mut out);
    }
    forge::step(
        domain,
        forge_env,
        forge::Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic },
        &mut out,
    );
    // Seed the last-saved rows without running the forge's reader in this route test.
    keep(domain, &waiting, &mut out);
    refused.refused =
        Some(forge::DotTemperRefusal { commit: Some([5; 32]), observed: 5, words: b"bad ci file".as_slice().into() });
    keep(domain, &refused, &mut out);
    [taken, waiting, not_taken, refused]
}

/// Restore the home, with a retained project revision if it has method files.
pub fn restore_home(
    domain: &mut forge::Domain,
    forge_env: &Env<forge::Limits>,
    home: forge::Repository,
    files: Option<&[(&[u8], &[u8])]>,
) {
    const REVISION: u64 = 3;
    let project = home.project;
    let provider = home.provider;
    forge::step(
        domain,
        forge_env,
        forge::Event::Restore { record: forge::Stored::Repository(home) },
        &mut Queue::uncapped(),
    );
    if let Some(files) = files {
        let mut stored = List::uncapped();
        for (path, bytes) in files {
            stored.push(forge::DotTemperFile { path: (*path).into(), bytes: (*bytes).into() }).expect("fixture file");
        }
        let row = forge::DotTemperRevision {
            project,
            home: provider,
            number: REVISION,
            commit: Some(METHOD_COMMIT),
            method: true,
            delivery_hook: false,
            files: stored.into_boxed(),
            observed: REVISION,
            refused: None,
        };
        forge::step(
            domain,
            forge_env,
            forge::Event::Restore { record: forge::Stored::DotTemperRevision(row) },
            &mut Queue::uncapped(),
        );
    }
}
