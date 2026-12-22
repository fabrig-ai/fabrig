//! Stateless application parts between the root and its channel.
use crate::{generated::worker_wire, settings};
use alloc::boxed::Box;
use skein_codec::Reason;
use skein_forge::api::{Commit, Repository};
use skein_lib::{List, Map, Reader, Secret, Writer};
use temper_domain_parts as worker;
use temper_engine_domain as engine;
use temper_engine_domain_boundary::worker_workspace;
use temper_engine_domain_forge as forge;
use temper_protocol_worker_wire::{
    self as wire,
    v1::{self, Record},
};
use temper_service_core::worker_parts;

/// Encode the commandless spec of a kind-9 job. Its pinned checkout travels in Items.
#[must_use]
pub fn trial_spec(request: &engine::wire::TrialRequest, limits: &v1::Limits) -> Option<Box<[u8]>> {
    wire::trial_spec(&worker_wire::trial_request_to_record(request).ok()?, limits)
}

/// Decode a worker's kind-9 result, rejecting bytes after the record.
#[must_use]
pub fn trial_result(bytes: &[u8], limits: &v1::Limits) -> Option<engine::wire::TrialResult> {
    Some(worker_wire::trial_result_to_domain(wire::trial_result(bytes, limits)?))
}

/// Application limits from the engine's forge and checkout bounds.
#[must_use]
pub fn limits(own: &crate::limits::Limits) -> Option<v1::Limits> {
    wire::limits(&wire::Bounds {
        repositories: own.checkout.repositories,
        name_bytes: own.checkout.name_bytes.min(own.forge.name_bytes),
        remote_bytes: own.checkout.name_bytes,
        conflicts: own.checkout.conflicts,
        path_bytes: own.checkout.path_bytes,
        token_bytes: v1::CEILINGS.token_token,
        entries: own.forges.installations,
        entry_token_bytes: own.forge_component.token_bytes,
        text_bytes: own.checkout.name_bytes.min(v1::CEILINGS.identity_name),
        reds: own.forge.branch_reds,
        red_key_bytes: own.forge.red_key_bytes,
    })
}

/// Decode the whole application ask before the root reads it.
#[must_use]
pub fn ask(bytes: &[u8], limits: &v1::Limits) -> Option<engine::wire::Ask> {
    let mut reader = Reader::new(bytes);
    let ask = v1::Ask::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    Some(match ask {
        v1::Ask::Reds => engine::wire::Ask::Reds,
        v1::Ask::Results(results) => {
            if !report_keys_fit(&results, limits) {
                return None;
            }
            engine::wire::Ask::Results(worker_wire::check_results_to_domain(results).ok()?)
        }
        v1::Ask::Landed(v1::Head { head }) => engine::wire::Ask::Landed { head },
        v1::Ask::Documents(v1::DocumentsEnd { landing, phase }) => engine::wire::Ask::Documents(
            worker_wire::documents_landing_to_domain(landing),
            if let Some(phase) = phase { Some(worker_wire::documents_save_phase_to_domain(phase)) } else { None },
        ),
        v1::Ask::CheckOfferWay(v1::CheckOfferWay { tag, branch, way }) => {
            engine::wire::Ask::CheckOfferWay { tag, branch, way }
        }
        v1::Ask::AdmitPublication(v1::AdmitPublication { tag, branch, base, commit }) => {
            engine::wire::Ask::AdmitPublication { tag, branch, base, commit }
        }
        v1::Ask::WaitingPiece(v1::WaitingPiece { number, offset }) => {
            engine::wire::Ask::WaitingPiece { number, offset }
        }
        v1::Ask::Received(v1::Received { numbers }) => engine::wire::Ask::Received { numbers: numbers.into_boxed() },
        v1::Ask::Hand(v1::HandPiece { name, size, sha256, offset, bytes }) => {
            engine::wire::Ask::Hand { name, size, sha256, offset, bytes }
        }
        v1::Ask::Admit(admit) => {
            let v1::Admit {
                tag,
                branch,
                expected,
                commit,
                offer,
                rewind,
                documents,
                documents_parent,
                claims,
                merge_base,
                finish_hook,
            } = *admit;
            let (offer, goals) = match offer {
                Some(facts) => (
                    Some(forge::OfferFacts {
                        wake: facts.wake,
                        title: facts.title,
                        body: facts.body,
                        way: facts.way,
                        hook: facts.hook,
                        finish: match facts.finish {
                            v1::FinishHook::Same => forge::FinishHook::Same,
                            v1::FinishHook::Other => forge::FinishHook::Other,
                            v1::FinishHook::None => forge::FinishHook::None,
                        },
                    }),
                    worker_wire::delivery_goals_to_domain(facts.goals),
                ),
                None => (None, engine::wire::goals::Delivery::NotRead),
            };
            engine::wire::Ask::Admit {
                goals,
                tag,
                branch,
                expected,
                commit,
                copy: Box::new(forge::CopyPush { offer, rewind, exit: None }),
                documents_parent,
                merge_base,
                finish_hook,
                claims: match claims {
                    Some(claims) => Some(Box::new(worker_wire::admit_claims_to_domain(claims))),
                    None => None,
                },
                documents: match documents {
                    Some(change) => Some(worker_wire::documents_change_to_domain(change)),
                    None => None,
                },
            }
        }
    })
}

// Both lists share the reds and watch allowances. A key too long for a red
// uses a watch slot; the codec already bounds both widths and list lengths.
fn report_keys_fit(results: &v1::CheckResults, limits: &v1::Limits) -> bool {
    if results.passed.len().saturating_add(results.failed.len()) > limits.reds_reds.saturating_add(limits.reds_watch) {
        return false;
    }
    let mut long = 0_u32;
    for list in [&results.passed, &results.failed] {
        for key in list {
            if key.len() > skein_lib::usize_of(limits.red_key) {
                long = long.saturating_add(1);
            }
        }
    }
    long <= limits.reds_watch
}

pub(crate) fn head_to_domain(head: Box<[u8]>) -> Result<Box<[u8]>, Reason> {
    if !wire::red_head(&head) {
        return Err(Reason::Bound);
    }
    Ok(head)
}

pub(crate) fn head_to_record(head: &[u8]) -> Result<Box<[u8]>, Reason> {
    if !wire::red_head(head) {
        return Err(Reason::Bound);
    }
    Ok(head.into())
}

/// Encode the root's goal-local snapshot within the engine's bounds.
pub fn answer(answer: engine::wire::Answer, limits: &v1::Limits) -> Result<Box<[u8]>, v1::Problem> {
    let value = match answer {
        engine::wire::Answer::Admitted => v1::Answer::Admitted,
        engine::wire::Answer::PublicationAdmitted => v1::Answer::PublicationAdmitted,
        engine::wire::Answer::Offered { number, way, standing } => {
            v1::Answer::Offered(v1::Offered { number, way, standing })
        }
        engine::wire::Answer::Kept => v1::Answer::Kept,
        engine::wire::Answer::Landed => v1::Answer::Landed,
        engine::wire::Answer::Unlanded => v1::Answer::Unlanded,
        engine::wire::Answer::Unadmitted { words } => v1::Answer::Unadmitted(v1::Unadmitted { words }),
        engine::wire::Answer::Piece { bytes } => v1::Answer::Piece(v1::Piece { bytes }),
        engine::wire::Answer::Handed { number } => v1::Answer::Handed(v1::Handed { number }),
        engine::wire::Answer::NotWaiting => v1::Answer::NotWaiting,
        engine::wire::Answer::Reds { reds, watch } => {
            let mut rows = List::with_capacity(limits.reds_reds);
            // A row is checked before it takes room; no later row is checked once the list refuses one.
            for red in &reds {
                let row = worker_wire::red_to_record(red)?;
                rows.push(row).or(Err(problem(v1::paths::REDS_REDS)))?;
            }
            let mut keys = List::with_capacity(limits.reds_watch);
            for key in watch {
                keys.push(key).or(Err(problem(v1::paths::REDS_WATCH)))?;
            }
            v1::Answer::Reds(v1::Reds { reds: rows, watch: keys })
        }
    };
    value.encode(limits)
}

/// Read an application ask before its entrance to the engine root.
#[must_use]
pub fn incoming_ask(asking: engine::wire::Asking, bytes: &[u8], limits: &v1::Limits) -> engine::WorkerInput {
    let Some(ask) = ask(bytes, limits) else { return engine::WorkerInput::Ask { asking, decoded: None } };
    engine::WorkerInput::Ask { asking, decoded: Some(Box::new(ask)) }
}

/// Return a typed application answer through the fleet's ask fence.
#[must_use]
pub fn asked(
    asking: engine::wire::Asking,
    value: engine::wire::Answer,
    refused_at_fence: bool,
    limits: &v1::Limits,
) -> engine::WorkerInput {
    let answer = match answer(value, limits) {
        Ok(bytes) => jig_domain_link::AskAnswer::Bytes(bytes),
        Err(_) => jig_domain_link::AskAnswer::Refused,
    };
    engine::WorkerInput::Asked { asking, answer, refused_at_fence }
}

/// Carry the fleet's refusal as the file protocol's unadmitted terminal.
#[must_use]
pub fn refused_file_ask(asking: engine::wire::Asking, limits: &v1::Limits) -> jig_domain_link::LinkDown {
    let value = engine::wire::Answer::Unadmitted { words: engine::wire::NO_LIVE_FILE_ATTEMPT.into() };
    let answer = match answer(value, limits) {
        Ok(bytes) => jig_domain_link::AskAnswer::Bytes(bytes),
        Err(_) => jig_domain_link::AskAnswer::Refused,
    };
    jig_domain_link::LinkDown::Asked { run: asking.run, attempt: asking.attempt, number: asking.number, answer }
}

/// A workspace's remotes and programs, made from each configured forge.
pub fn items(
    assignment: &engine::Assignment,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limits: &v1::Limits,
) -> Result<Option<v1::Items>, v1::Problem> {
    workspace_items(&assignment.workspace, assignment.run.policy.resume, assignment.confined, forges, tokens, limits)
}

pub(crate) fn workspace_items(
    source: &engine::ForgeWorkspace,
    resume: bool,
    confined: bool,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limits: &v1::Limits,
) -> Result<Option<v1::Items>, v1::Problem> {
    match workspace(source, resume, confined, forges, tokens, limits)? {
        Some(workspace) => Ok(Some(worker_parts::items(&workspace, limits)?)),
        None => Ok(None),
    }
}

#[expect(clippy::manual_map, reason = "step code matches optional workspace fields without closures")]
pub(crate) fn workspace(
    source: &engine::ForgeWorkspace,
    resume: bool,
    confined: bool,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limits: &v1::Limits,
) -> Result<Option<worker::Workspace>, v1::Problem> {
    if !confined && source.repositories.is_empty() && source.documents.is_none() && source.files.is_none() {
        return Ok(None);
    }
    let mut repositories = List::with_capacity(limits.items_repositories);
    // Resolve and validate each row before checking room for it. Never read a later row after refusal.
    for repository in &source.repositories {
        let value = repository_item(repository, resume, forges, tokens, limits)?;
        repositories.push(value).or(Err(problem(v1::paths::ITEMS_REPOSITORIES)))?;
    }
    Ok(Some(worker::Workspace {
        confined,
        repositories: repositories.into_boxed(),
        rerun: source.rerun,
        hook_timeout_max_seconds: source.hook_timeout_max_seconds,
        documents: match &source.documents {
            Some(item) => Some(documents_item(item, forges, tokens, limits)?),
            None => None,
        },
        files: match &source.files {
            Some(item) => Some((**item).clone()),
            None => None,
        },
    }))
}

fn repository_item(
    repository: &engine::ForgeRepository,
    resume: bool,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limits: &v1::Limits,
) -> Result<worker::Repository, v1::Problem> {
    let path = v1::paths::REPOSITORY_REMOTE;
    let projected = worker_workspace::repository(repository, resume);
    // The address is checked before access, even on a row with invalid access.
    let reference = match &projected {
        Ok(item) => &item.address,
        Err(reference) => reference,
    };
    let (address, account) = bind_checkout(reference, forges, tokens, limits.repository_remote, path)?;
    let mut item = projected.or(Err(problem(v1::paths::REPOSITORY_ACCESS)))?;
    item.qualified = worker_parts::qualified_name(&address.remote, &item.name);
    item.address = worker::CheckoutAddress::Resolved(address);
    item.account = account;
    worker_parts::check_start(&item.start, limits)?;
    Ok(item)
}

fn documents_item(
    item: &engine::DocumentsItem,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limits: &v1::Limits,
) -> Result<worker::DocumentsItem, v1::Problem> {
    let mut item = worker_workspace::documents(item);
    let (address, account) =
        bind_checkout(&item.address, forges, tokens, limits.documents_item_remote, v1::paths::DOCUMENTS_ITEM_REMOTE)?;
    item.address = worker::CheckoutAddress::Resolved(address);
    item.account = account;
    Ok(item)
}

fn bind_checkout(
    reference: &worker::CheckoutAddress,
    forges: &crate::forges::Forges,
    tokens: &crate::forge::tokens::Tokens,
    limit: u32,
    path: v1::Path,
) -> Result<(worker::GitAddress, Option<u64>), v1::Problem> {
    match reference {
        worker::CheckoutAddress::Forge { forge, owner, repository } => {
            let forge = forges.get(*forge).ok_or(problem(path))?;
            let remote = git_remote(&forge.git, owner, repository, limit, path)?;
            Ok((worker::GitAddress { remote, git: forge.git_program.clone() }, account(forge, tokens, owner)))
        }
        worker::CheckoutAddress::Resolved(_) => Err(path.problem(Reason::Malformed)),
    }
}

fn account(forge: &settings::Forge, tokens: &crate::forge::tokens::Tokens, owner: &[u8]) -> Option<u64> {
    match forge.kind {
        settings::Kind::GitHub => crate::forge::tokens::account(tokens, forge.number, owner),
        settings::Kind::Forgejo => None,
    }
}

/// Read an entire Bases record and identify only its adopted Git remotes.
#[must_use]
pub fn warm_bases(
    bytes: &[u8],
    domain: &engine::Domain,
    forges: &crate::forges::Forges,
    limits: &v1::Limits,
) -> Box<[(Repository, Commit)]> {
    let mut reader = Reader::new(bytes);
    let Ok(bases) = v1::Bases::decode(limits, &mut reader) else { return Box::new([]) };
    if !reader.is_empty() || bases.bases.is_empty() {
        return Box::new([]);
    }
    let mut heads = Map::with_capacity(bases.bases.len());
    for base in bases.bases.into_boxed() {
        // The worker lists the newest first.
        if !heads.contains_key(&base.remote) {
            heads.insert(base.remote, base.head).expect("bounded hello bases");
        }
    }
    let mut matched = List::uncapped();
    for forge in forges.iter() {
        for id in domain.adopted_ids(forge.number) {
            let repository =
                Repository { forge: forge.number, repository: u32::try_from(id).expect("adopted provider ID") };
            let Some(adopted) = domain.forge().repository(repository) else { continue };
            let Ok(remote) = git_remote(
                &forge.git,
                &adopted.owner,
                &adopted.name,
                limits.repository_remote,
                v1::paths::REPOSITORY_REMOTE,
            ) else {
                continue;
            };
            if let Some(head) = heads.get(&remote) {
                matched.push((repository, *head)).expect("one match per adoption");
            }
        }
    }
    matched.into_boxed()
}

fn git_remote(
    base: &[u8],
    owner: &[u8],
    repository: &[u8],
    limit: u32,
    path: v1::Path,
) -> Result<Box<[u8]>, v1::Problem> {
    let length = base.len().checked_add(owner.len()).ok_or(problem(path))?;
    let length = length.checked_add(repository.len()).ok_or(problem(path))?;
    let length = length.checked_add(6).ok_or(problem(path))?;
    if length > skein_lib::usize_of(limit) {
        return Err(problem(path));
    }
    let mut remote = Writer::new(length);
    for segment in [base, b"/", owner, b"/", repository, b".git"] {
        remote.put(segment).expect("measured remote");
    }
    Ok(remote.finish())
}

fn problem(path: v1::Path) -> v1::Problem {
    path.problem(Reason::Bound)
}

/// Decode the typed reports and let the engine interpret their evidence.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the optional preparation without a closure")]
pub fn parts(left: Option<v1::Left>, saved: Option<v1::Saved>, preparation: Option<v1::Preparation>) -> engine::Parts {
    let preparation = match preparation {
        Some(record) => Some(worker_parts::decode_preparation(record)),
        None => None,
    };
    engine::Parts::from_work(worker_parts::decode_work(left, saved), preparation)
}

/// Decode the worker's bounded guide report independently of its run answer.
#[must_use]
#[expect(clippy::disallowed_methods, reason = "validates exact text before giving the root its guide report")]
pub fn guides(bytes: &[u8], limits: &v1::Limits) -> Option<Box<[jig_domain_core::tasks::Guide]>> {
    let mut reader = Reader::new(bytes);
    let record = v1::Guides::decode(limits, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    let mut rows = List::with_capacity(record.guides.len());
    for guide in record.guides.into_boxed() {
        rows.push(jig_domain_core::tasks::Guide {
            workspace: Box::from(core::str::from_utf8(&guide.repository).ok()?),
            commit: Box::from(core::str::from_utf8(&guide.commit).ok()?),
            path: Box::from(core::str::from_utf8(&guide.path).ok()?),
            digest: guide.digest,
            bytes: guide.bytes,
            whole: guide.whole,
        })
        .expect("bounded guide report");
    }
    Some(rows.into_boxed())
}

/// Encode one configured identity as the single secret the table holds.
pub fn identity(identity: &settings::Identity, limits: &v1::Limits) -> Result<Secret, v1::Problem> {
    let value = v1::Identity {
        kind: v1::Kind::Forgejo(v1::Token { token: identity.token.clone() }),
        login: identity.login.clone(),
        name: identity.author.name.clone(),
        email: identity.author.email.clone(),
    };
    Ok(Secret::new(value.encode(limits)?))
}

/// Encode a GitHub value with configuration's login and author or the App bot's defaults.
pub fn github_identity(
    entries: List<v1::Entry>,
    login: &[u8],
    author: &settings::Author,
    slug: &[u8],
    id: u64,
    limits: &v1::Limits,
) -> Result<Secret, v1::Problem> {
    let name = if author.name.is_empty() {
        let mut name = Writer::new(slug.len().checked_add(5).expect("bot name"));
        name.put(slug).expect("slug room");
        name.put(b"[bot]").expect("suffix room");
        name.finish()
    } else {
        author.name.clone()
    };
    let email = if author.email.is_empty() {
        let id = skein_lib::Decimal::of(id);
        let suffix = b"[bot]@users.noreply.github.com";
        let mut email = Writer::new(
            id.as_bytes()
                .len()
                .checked_add(1)
                .expect("separator")
                .checked_add(slug.len())
                .expect("slug")
                .checked_add(suffix.len())
                .expect("email"),
        );
        for part in [id.as_bytes(), b"+", slug, suffix] {
            email.put(part).expect("measured email");
        }
        email.finish()
    } else {
        author.email.clone()
    };
    let value = v1::Identity {
        kind: v1::Kind::Github(v1::Entries { entries }),
        login: if login.is_empty() { b"x-access-token".as_slice().into() } else { login.into() },
        name,
        email,
    };
    Ok(Secret::new(value.encode(limits)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offer_ask_decodes_the_delivery_way_and_hook_into_admission_facts() {
        let way = Some(b"land".as_slice().into());
        let hook = Some(Box::<[u8]>::from([b'd'; 40]));
        let bytes = temper_protocol_worker_wire::ask(&v1::Ask::Admit(Box::new(v1::Admit {
            documents_parent: None,
            merge_base: None,
            finish_hook: false,
            claims: None,
            documents: None,
            tag: 4,
            branch: b"offer".as_slice().into(),
            expected: Some([2; 32]),
            commit: [3; 32],
            offer: Some(v1::OfferFacts {
                wake: true,
                goals: v1::DeliveryGoals::NotRead,
                title: b"Offer".as_slice().into(),
                body: b"Checked".as_slice().into(),
                finish: v1::FinishHook::Other,
                way: way.clone(),
                hook: hook.clone(),
            }),
            rewind: false,
        })));
        let Some(engine::wire::Ask::Admit { copy, .. }) = ask(&bytes, &v1::CEILINGS) else { panic!("admit ask") };
        assert_eq!(
            copy.offer,
            Some(forge::OfferFacts {
                wake: true,
                title: b"Offer".as_slice().into(),
                body: b"Checked".as_slice().into(),
                finish: forge::FinishHook::Other,
                way,
                hook,
            })
        );
    }

    #[test]
    fn documents_end_decodes_the_push_failure_into_the_engine_ask() {
        let bytes = wire::ask(&v1::Ask::Documents(v1::DocumentsEnd {
            phase: None,
            landing: v1::DocumentsLanding::Explained(v1::PushFailure {
                repository: None,
                reason: v1::PushReason::Unreachable,
                diagnostic: v1::Diagnostic { output: b"connection lost".as_slice().into(), cut: 8 },
            }),
        }));
        assert_eq!(
            ask(&bytes, &v1::CEILINGS),
            Some(engine::wire::Ask::Documents(
                forge::CopyLanding::Explained(forge::CopyPushFailure {
                    repository: None,
                    reason: forge::CopyPushReason::Unreachable,
                    diagnostic: forge::CopyDiagnostic { output: b"connection lost".as_slice().into(), cut: 8 },
                }),
                None
            ))
        );
    }

    #[test]
    fn check_reports_admit_64_wide_watch_keys_beside_the_configured_reds() {
        let limits = v1::Limits { reds_reds: 2, red_key: 12, ..v1::CEILINGS };
        for (short, long, admitted) in [(2, 64, true), (3, 64, false), (1, 65, false)] {
            let mut passed = List::with_capacity(short);
            let mut failed = List::with_capacity(long);
            for i in 0..short {
                passed.push(Box::from([u8::try_from(i).unwrap(); 12])).unwrap();
            }
            for i in 0..long {
                failed.push(Box::from([u8::try_from(i).unwrap(); 512])).unwrap();
            }
            let bytes = wire::ask(&v1::Ask::Results(v1::CheckResults {
                tag: 1,
                check_number: 1,
                tree: Box::new([1; 20]),
                base: None,
                verdict: v1::Verdict::Refused,
                passed,
                failed,
                flakes: List::with_capacity(0),
            }));
            assert_eq!(ask(&bytes, &limits).is_some(), admitted, "short {short}, long {long}");
        }
    }

    #[test]
    fn reds_check_the_first_row_that_exceeds_capacity_but_no_later_rows() {
        const FIRST_ROW_ONLY: u32 = 1;
        const SHA1_BYTES: usize = 20;
        const SHORT_HEAD: usize = SHA1_BYTES - 1;
        let limits = v1::Limits { reds_reds: FIRST_ROW_ONLY, ..v1::CEILINGS };
        for (head, path) in [
            (Box::<[u8]>::from([0; SHORT_HEAD]), v1::paths::RED_HEAD),
            (Box::<[u8]>::from([0; SHA1_BYTES]), v1::paths::REDS_REDS),
        ] {
            let reds = Box::new([
                engine::RunRed { key: Box::from([1]), head: Box::from([0; SHA1_BYTES]) },
                engine::RunRed { key: Box::from([2]), head },
                engine::RunRed { key: Box::from([3]), head: Box::from([0; SHORT_HEAD]) },
            ]);
            assert_eq!(answer(engine::wire::Answer::Reds { reds, watch: Box::new([]) }, &limits), Err(problem(path)));
        }
    }

    #[test]
    fn items_look_up_the_first_repository_that_exceeds_capacity_but_no_later_ones() {
        use crate::tests::fixtures;
        const FIRST_REPOSITORY_ONLY: u32 = 1;
        const UNKNOWN_FORGE: u16 = 99;
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let first = fixtures::repository(1, b"acme", b"first");
        let limits = v1::Limits { items_repositories: FIRST_REPOSITORY_ONLY, ..fixtures::wire_limits() };
        for (forge, path) in
            [(UNKNOWN_FORGE, v1::paths::REPOSITORY_REMOTE), (first.provider.forge, v1::paths::ITEMS_REPOSITORIES)]
        {
            let mut second = fixtures::repository(2, b"acme", b"second");
            second.provider.forge = forge;
            let mut third = fixtures::repository(3, b"acme", b"third");
            third.provider.forge = UNKNOWN_FORGE;
            let workspace = engine::ForgeWorkspace {
                repositories: Box::new([first.clone(), second, third]),
                ..engine::ForgeWorkspace::default()
            };
            assert_eq!(workspace_items(&workspace, false, false, &forges, &tokens, &limits), Err(problem(path)));
        }
    }

    #[test]
    fn repository_addresses_are_checked_before_invalid_publication_access() {
        use crate::tests::fixtures;
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let limits = fixtures::wire_limits();
        let mut repository = fixtures::repository(1, b"acme", b"home");
        repository.start = engine::ForgeStart::PublishWays { base: [3; 32], branch: b"temper/ways".as_slice().into() };
        // The fixture still has a save and a push, neither allowed for publication.
        for (forge, repository_remote, path) in [
            (99, limits.repository_remote, v1::paths::REPOSITORY_REMOTE),
            (1, 1, v1::paths::REPOSITORY_REMOTE),
            (1, limits.repository_remote, v1::paths::REPOSITORY_ACCESS),
        ] {
            repository.provider.forge = forge;
            let limits = v1::Limits { repository_remote, ..limits };
            assert_eq!(repository_item(&repository, false, &forges, &tokens, &limits), Err(problem(path)));
        }
    }

    #[test]
    fn items_validate_the_first_repository_that_exceeds_capacity_before_refusing_the_list() {
        use crate::tests::fixtures;
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let limits = v1::Limits { items_repositories: 1, merged_heads: 1, ..fixtures::wire_limits() };
        let first = fixtures::repository(1, b"acme", b"first");
        let mut second = fixtures::repository(2, b"acme", b"second");
        second.start =
            engine::ForgeStart::Merged { branch: b"base".as_slice().into(), heads: Box::new([[1; 32], [2; 32]]) };
        let mut third = fixtures::repository(3, b"acme", b"third");
        third.provider.forge = 99; // A lookup error if the third row were visited.
        let workspace = engine::ForgeWorkspace {
            repositories: Box::new([first, second, third]),
            ..engine::ForgeWorkspace::default()
        };
        assert_eq!(
            workspace_items(&workspace, false, false, &forges, &tokens, &limits),
            Err(problem(v1::paths::MERGED_HEADS))
        );
    }

    #[test]
    fn copy_items_encode_the_home_pin_and_each_lease() {
        use crate::tests::fixtures;
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let limits = fixtures::wire_limits();
        let mut repo = fixtures::repository(1, b"acme", b"home");
        let copy: &[u8] = b"temper/5/p5";
        let offer: &[u8] = b"temper/5/o5";
        let base = [1; 32];
        let head = [2; 32];
        let offered = [3; 32];
        let onto = [4; 32];
        repo.start = engine::ForgeStart::Replay { branch: copy.into(), from: offered, onto };
        repo.push = Some(copy.into());
        repo.save = Some(copy.into());
        repo.landing = None;
        repo.pin = Some(base);
        repo.copy = Some(Box::new(forge::workspace::CopyCheckout {
            copy_head: head,
            offer: offer.into(),
            offer_head: offered,
            due: Some(forge::CopyDue::Replay { from: offered, onto }),
        }));
        let workspace = engine::ForgeWorkspace { repositories: Box::new([repo]), ..engine::ForgeWorkspace::default() };
        let items = workspace_items(&workspace, true, false, &forges, &tokens, &limits).unwrap().unwrap();
        let bytes = items.encode(&limits).unwrap();
        let mut reader = Reader::new(&bytes);
        let items = v1::Items::decode(&limits, &mut reader).unwrap();
        assert!(reader.is_empty());
        let [repo] = items.repositories.as_slice() else { panic!("one home") };
        assert!(repo.copy && repo.admit && items.check_offer_way && items.read_offer_wake);
        assert_eq!(repo.name.as_ref(), b"home");
        assert_eq!(repo.start, v1::Start::Replay(v1::Replay { branch: copy.into(), from: offered, onto }));
        assert_eq!(repo.save.as_deref(), Some(copy));
        let v1::Access::Writable(writable) = &repo.access else { panic!("copy must be writable") };
        assert_eq!(writable.push.as_ref(), copy);
        assert_eq!(writable.expected, Some(head));
        assert_eq!(writable.offer, Some(v1::Target { branch: offer.into(), expected: Some(offered) }));
        assert_eq!(writable.pin, Some(base));
        assert_eq!(writable.landing, None);
    }

    #[test]
    fn workspace_items_encode_the_deployments_hook_ceiling() {
        use crate::tests::fixtures;
        let limits = fixtures::wire_limits();
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let mut forge_limits = crate::limits::stock().forge;
        forge_limits.hook_timeout_max_ms = 1_800_500;
        let workspace = engine::ForgeWorkspace {
            hook_timeout_max_seconds: forge_limits.hook_ceiling_seconds(),
            repositories: Box::new([fixtures::repository(1, b"acme", b"shop")]),
            ..engine::ForgeWorkspace::default()
        };
        let items = workspace_items(&workspace, false, false, &forges, &tokens, &limits)
            .expect("items within bounds")
            .expect("workspace items");
        let bytes = items.encode(&limits).expect("encode items");
        let decoded = v1::Items::decode(&limits, &mut Reader::new(&bytes)).expect("wire items");
        assert_eq!(decoded.hook_timeout_max_seconds, 1_801);
    }

    #[test]
    fn merged_start_refuses_a_head_past_the_configured_bound() {
        use crate::tests::fixtures;
        const FIRST_HEAD_ONLY: u32 = 1;
        let limits = v1::Limits { merged_heads: FIRST_HEAD_ONLY, ..v1::CEILINGS };
        let merged =
            engine::ForgeStart::Merged { branch: b"base".as_slice().into(), heads: Box::new([[1; 32], [2; 32]]) };
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let mut repository = fixtures::repository(1, b"acme", b"home");
        repository.start = merged;
        assert_eq!(
            repository_item(&repository, false, &forges, &tokens, &limits),
            Err(problem(v1::paths::MERGED_HEADS))
        );
    }

    fn encoded_repository(
        repository: &engine::ForgeRepository,
        forges: &crate::forges::Forges,
        tokens: &crate::forge::tokens::Tokens,
        limits: &v1::Limits,
    ) -> v1::Repository {
        let workspace = engine::ForgeWorkspace {
            repositories: Box::new([repository.clone()]),
            ..engine::ForgeWorkspace::default()
        };
        let items = workspace_items(&workspace, false, false, forges, tokens, limits).unwrap().unwrap();
        let [item] = items.repositories.as_slice() else { panic!("one repository item") };
        let bytes = item.encode(limits).expect("repository within bounds");
        v1::Repository::decode(limits, &mut Reader::new(&bytes)).expect("wire item")
    }

    #[test]
    fn repository_items_encode_the_tasks_own_delivery_without_an_expected_head() {
        use crate::tests::fixtures;
        let limits = fixtures::wire_limits();
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        for delivered in [None, Some([7; 32])] {
            let mut repository = fixtures::repository(7, b"acme", b"shop");
            repository.delivered = delivered;
            let decoded = encoded_repository(&repository, &forges, &tokens, &limits);
            let v1::Access::Writable(value) = decoded.access else { panic!("writable repository") };
            assert_eq!(value.delivered, delivered);
            assert_eq!(value.expected, None);
        }
    }

    #[test]
    fn repository_items_encode_a_named_pin_or_none() {
        use crate::tests::fixtures;
        let limits = fixtures::wire_limits();
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        for pin in [None, Some([8; 32])] {
            let mut repository = fixtures::repository(7, b"acme", b"shop");
            repository.landing = None;
            repository.pin = pin;
            let decoded = encoded_repository(&repository, &forges, &tokens, &limits);
            let v1::Access::Writable(value) = decoded.access else { panic!("writable repository") };
            assert_eq!(value.pin, pin);
            assert_eq!(value.expected, None);
            assert_eq!(value.landing, None);
        }
    }

    #[test]
    fn publish_ways_items_bind_one_create_target_to_the_pinned_base() {
        use crate::tests::fixtures;
        let limits = fixtures::wire_limits();
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let mut repository = fixtures::repository(7, b"acme", b"shop");
        let branch = b"ways-1".as_slice();
        let base = [16; 32];
        repository.start = engine::ForgeStart::PublishWays { base, branch: branch.into() };
        repository.save = None;
        repository.push = None;
        let decoded = encoded_repository(&repository, &forges, &tokens, &limits);
        assert_eq!(decoded.start, v1::Start::Commit(v1::Commit { commit: base }));
        assert_eq!(decoded.access, v1::Access::CreateOnly(v1::Branch { branch: branch.into() }));
        assert!(decoded.admit && !decoded.copy && decoded.save.is_none());
        let ask_record = v1::Ask::AdmitPublication(v1::AdmitPublication {
            tag: repository.tag,
            branch: branch.into(),
            base,
            commit: [23; 32],
        });
        let bytes = temper_protocol_worker_wire::ask(&ask_record);
        assert_eq!(
            ask(&bytes, &limits),
            Some(engine::wire::Ask::AdmitPublication {
                tag: repository.tag,
                branch: branch.into(),
                base,
                commit: [23; 32],
            })
        );
        let bytes = answer(engine::wire::Answer::PublicationAdmitted, &limits).expect("encode the admission");
        assert_eq!(
            v1::Answer::decode(&limits, &mut Reader::new(&bytes)).expect("wire answer"),
            v1::Answer::PublicationAdmitted
        );
        repository.push = Some(b"temper/leased".as_slice().into());
        assert_eq!(
            repository_item(&repository, false, &forges, &tokens, &limits),
            Err(problem(v1::paths::REPOSITORY_ACCESS))
        );
    }

    #[test]
    fn repository_items_ask_admission_only_for_writable_access() {
        use crate::tests::fixtures;
        let limits = fixtures::wire_limits();
        let forges = fixtures::forge_table(&fixtures::forges());
        let tokens = crate::forge::tokens::Tokens::empty();
        let mut repository = fixtures::repository(7, b"acme", b"shop");
        let writable = encoded_repository(&repository, &forges, &tokens, &limits);
        assert!(writable.admit);
        repository.push = None;
        let readonly = encoded_repository(&repository, &forges, &tokens, &limits);
        assert!(!readonly.admit);
        repository.prefixes = Box::new([b"landing/7".as_slice().into()]);
        let prefixes = encoded_repository(&repository, &forges, &tokens, &limits);
        assert!(prefixes.admit);
    }

    #[test]
    fn pushed_heads_keep_the_workers_check_status() {
        for checked in [false, true] {
            let mut landed = List::with_capacity(1);
            landed.push(v1::Landed { tag: 7, commit: [3; 32], checked }).expect("room");
            let left = v1::Left { replayed: List::with_capacity(0), landed };
            assert_eq!(
                parts(Some(left), None, None).pushed.as_ref(),
                &[temper_engine_domain_forge::Pushed { tag: 7, commit: [3; 32], checked }]
            );
        }
    }
}
