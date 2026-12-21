//! The reads the engine needs: listings a page at a time, an item with its
//! comments, a pull request with its reviews and statuses, a user's
//! permission, a branch, a commit's tree or one file of it, and the wiki.
//! Reads change nothing; the caller checked the permission.
//!
//! Listing items is Forgejo's: those updated at or after `since`, both at
//! the forge's resolution (Forgejo's is a second), least recently updated
//! first and then by number, a page at a time by page number. Each page is
//! read from the order as it is when its call arrives; nothing holds the
//! order between pages. So what a pass over the pages finds is this: every
//! item that matched when the pass began and did not change during it,
//! unless an item listed before it changed meanwhile, moving to the end and
//! shifting the rest back by one, so that one item can fall on a page the
//! pass already read. An item that changes during the pass shows an updated
//! time no earlier than the pass's start, which is how a client knows the
//! pass moved under it. What moves an item's updated time is what moves it
//! on Forgejo: a new comment, a review, its labels, its title or body, a
//! push to a pull request's head, closing, reopening, merging; not a status
//! on its head, nor editing or deleting a comment (unless the configuration
//! says otherwise). A client that keeps up lists again from the newest
//! updated time it has seen, inclusive, drops what it has already seen at
//! that time, and lists again from the same `since` after a pass that moved
//! under it; CI it learns from status webhooks and by reading the statuses
//! of the heads it holds.

use alloc::boxed::Box;

use skein_lib::bytes::copy_of;
use skein_lib::{Duration, Id, List, Time, len_u64, usize_of};

use crate::api::{Answer, Error, File, Kind, Order, Permission, Read, State, Summary, What};
use crate::domain::{self, Config, Domain};
use crate::store::{Repository, names, numbers};
use crate::{pulls, wiki};

/// What `read` answers on the repository `id`.
pub(crate) fn read(domain: &Domain, config: &Config, id: Id<Repository>, read: &Read) -> Result<Answer, Error> {
    read_with_run_rows(domain, config, id, read, None)
}

/// The neutral run page uses its own row limit instead of the raw page size.
#[expect(clippy::too_many_lines, reason = "the read dispatcher names every variant of the domain vocabulary")]
#[expect(clippy::manual_map, reason = "step code spells Option transformations with exhaustive matches")]
pub(crate) fn read_with_run_rows(
    domain: &Domain,
    config: &Config,
    id: Id<Repository>,
    read: &Read,
    run_rows: Option<u32>,
) -> Result<Answer, Error> {
    let limits = &config.limits;
    let repository = domain.repositories.get(id).expect("a repository of the forge");
    if repository.gone {
        return Err(Error::Missing(What::Repository));
    }
    match read {
        Read::Artifacts { run } => {
            let kept = crate::actions::run(repository, *run).or(Err(Error::Missing(What::Job)))?;
            let values: Box<[crate::api::ArtifactInfo]> = match &kept.artifact {
                Some(artifact) => Box::from([crate::api::ArtifactInfo {
                    id: *run,
                    name: artifact.name.clone(),
                    size_in_bytes: len_u64(artifact.bytes.len()),
                }]),
                None => Box::new([]),
            };
            Ok(Answer::Artifacts(values))
        }
        Read::ArtifactById { id } => {
            let kept = crate::actions::run(repository, *id).or(Err(Error::Missing(What::File)))?;
            let artifact = kept.artifact.as_ref().ok_or(Error::Missing(What::File))?;
            Ok(Answer::Artifact { commit: kept.run.commit, artifact: artifact.clone() })
        }
        Read::Artifact { run, name } => {
            let kept = crate::actions::run(repository, *run).or(Err(Error::Missing(What::File)))?;
            match &kept.artifact {
                Some(artifact) if artifact.name == *name => {
                    Ok(Answer::Artifact { commit: kept.run.commit, artifact: artifact.clone() })
                }
                Some(_) | None => Err(Error::Missing(What::File)),
            }
        }
        Read::History { head } => crate::reports::history(domain, repository, *head),
        Read::Commits { before, after } => crate::reports::commits(domain, repository, limits, *before, *after),
        Read::ListingPermission => Err(Error::Refused),
        Read::Locate => Ok(Answer::Located { id: repository.id }),
        Read::Items { state, kind, labels, author, order, since, page, limit } => {
            let (items, more) =
                items(repository, config, domain.now, *state, *kind, labels, *author, *order, *since, *page, *limit);
            Ok(Answer::Items { items, more, now: domain.clock })
        }
        Read::Item { number, after, since } => item(repository, config, domain.now, *number, *after, *since),
        Read::Comment { id } => {
            let Some(&number) = repository.comments.get(id) else {
                return Err(Error::Missing(What::Comment));
            };
            let item = repository.item(number)?;
            let comment = item.comments.get(id).expect("the index names comments").view(*id);
            Ok(Answer::Comment { number, comment })
        }
        Read::Dependencies { number } => Ok(Answer::Dependencies(numbers(&repository.item(*number)?.dependencies))),
        Read::Labels => Ok(Answer::Labels(names(&repository.labels))),
        Read::Pull { number } => pulls::view(domain, config, repository, *number),
        Read::PullFiles { number, page, limit } => {
            crate::next::pull_files(domain, limits, repository, *number, *page, *limit)
        }
        Read::Compare { base, head, page: _, limit: _ } => {
            crate::next::compare(domain, limits, repository, *base, *head)
        }
        Read::Checks { commit } => crate::next::checks(repository, limits, *commit, config.ci),
        Read::Job { job } => crate::next::job(domain, limits, repository, *job),
        Read::Log { job, attempt, step } => crate::next::log(domain, limits, repository, *job, *attempt, *step),
        Read::Protection { branch } => {
            let protection = match &repository.protection {
                Some(protection) if protection.branch == *branch => Some(protection.clone()),
                Some(_) | None => None,
            };
            Ok(Answer::Protection(protection))
        }
        Read::Settings => Ok(crate::next::settings(repository)),
        Read::Collaborators => Ok(crate::next::collaborators(repository)),
        Read::PullFor { head, base } => {
            match shown_open_pull(repository, domain.now, head, base).or(repository.first_pull(head, base)) {
                Some(number) => pulls::view(domain, config, repository, number),
                None => Err(Error::Missing(What::Pull)),
            }
        }
        Read::FirstPull { head, base } => match repository.first_pull(head, base) {
            Some(number) => pulls::view(domain, config, repository, number),
            None => Err(Error::Missing(What::Pull)),
        },
        Read::OpenPulls { head, base, page, limit } => {
            open_pulls(domain, config, repository, head.as_deref(), base.as_deref(), *page, *limit)
        }
        Read::Comments { number, since } => {
            let since = match since {
                Some(time) => Some(domain::stamp(config, *time)),
                None => None,
            };
            let item = repository.item(*number)?;
            let mut comments = List::with_capacity(limits.comments);
            for (&id, comment) in &item.comments {
                if !comment_since(comment, since) {
                    continue;
                }
                comments.push(comment.view(id)).expect("bounded thread");
            }
            Ok(Answer::Comments(comments.into_boxed()))
        }
        Read::Runs { workflow, commit, number, page, limit } => {
            let size = match run_rows {
                Some(rows) => rows,
                None if *limit == 0 => limits.page_size,
                None => (*limit).min(limits.page_size),
            };
            Ok(crate::actions::runs(repository, workflow.as_deref(), *commit, *number, *page, size))
        }
        Read::GitTree { object, page, limit } => crate::trees::read(domain, repository, limits, *object, *page, *limit),
        Read::Run { run } => Ok(Answer::Run(crate::actions::run(repository, *run)?.run.clone())),
        Read::Jobs { run } => crate::actions::jobs(domain, limits, repository, *run),
        Read::Statuses { commit } => {
            if !repository.has.contains(commit) {
                return Err(Error::Missing(What::Commit));
            }
            Ok(Answer::Statuses(pulls::statuses(repository, limits, *commit)))
        }
        Read::Permission { user } => Ok(Answer::Permission(crate::api::UserPermission {
            user: *user,
            login: Box::new([]),
            permission: repository.permission(*user),
        })),
        Read::Ref { name } => {
            crate::store::fits(name, limits.name_bytes)?;
            let tip = match name.strip_prefix(b"refs/heads/") {
                Some(branch) => repository.branches.get(branch),
                None => repository.refs.get(name.as_ref()),
            };
            Ok(Answer::Commit(*tip.ok_or(Error::Missing(What::Commit))?))
        }
        Read::Branch { branch } => match repository.branches.get(&**branch) {
            Some(&commit) => Ok(Answer::Commit(commit)),
            None => Err(Error::Missing(What::Branch)),
        },
        Read::Tree { commit } => {
            if !repository.has.contains(commit) {
                return Err(Error::Missing(What::Commit));
            }
            let tree = &domain.commits.get(commit).expect("a commit of the store").tree;
            let mut files = List::with_capacity(tree.len());
            for (path, content) in tree {
                files
                    .push(File { path: copy_of(path), content: copy_of(content) })
                    .expect("a list as long as the tree");
            }
            Ok(Answer::Tree(files.into_boxed()))
        }
        Read::File { commit, path } => file(domain, repository, *commit, path),
        Read::Pages { after } => Ok(wiki::pages(repository, limits, after.as_deref())),
        Read::Page { name } => wiki::page(repository, name),
    }
}

/// A page of the items that match, least recently updated first.
#[expect(clippy::too_many_arguments, reason = "a listing takes the read's filters as they come")]
fn items(
    repository: &Repository,
    config: &Config,
    now: Time,
    state: Option<State>,
    kind: Option<Kind>,
    labels: &[Box<[u8]>],
    author: Option<u64>,
    order: Order,
    since: Time,
    page: u32,
    limit: u32,
) -> (Box<[Summary]>, bool) {
    let size = if limit == 0 { config.limits.page_size } else { limit.min(config.limits.page_size) };
    let since = domain::stamp(config, since);
    // Forgejo takes a page before the first as the first.
    let skip = u64::from(page.saturating_sub(1)).saturating_mul(u64::from(size));
    let mut skipped: u64 = 0;
    let mut items = List::with_capacity(size);
    let mut more = false;
    let mut ordered = skein_lib::Set::with_capacity(repository.items.len());
    for (&number, item) in &repository.items {
        let key = match order {
            Order::LeastUpdated => (item.updated, number),
            Order::NewestCreated => (Time::ZERO, u64::MAX.saturating_sub(number)),
        };
        ordered.insert(key).expect("one key per item");
    }
    for &(stamp, key) in &ordered {
        let number = match order {
            Order::LeastUpdated => key,
            Order::NewestCreated => u64::MAX.saturating_sub(key),
        };
        let updated = match order {
            Order::LeastUpdated => stamp,
            Order::NewestCreated => repository.items.get(&number).expect("indexed item").updated,
        };
        if updated < since {
            continue;
        }
        let item = repository.items.get(&number).expect("the listing index names items");
        let wanted = match state {
            Some(state) => crate::lag::state(item, now) == state,
            None => true,
        } && match kind {
            Some(kind) => item.kind() == kind,
            None => true,
        } && match author {
            Some(author) => item.author == author,
            None => true,
        } && item.has_labels(labels);
        if !wanted {
            continue;
        }
        if skipped < skip {
            skipped = skipped.saturating_add(1);
            continue;
        }
        if items.room() == 0 {
            more = true;
            break;
        }
        items.push(summary(item, number, now)).expect("checked for room above");
    }
    (items.into_boxed(), more)
}

/// The item `number` and a page of its comments with ids above `after`.
#[expect(clippy::manual_map, reason = "step code spells Option transformations with exhaustive matches")]
fn item(
    repository: &Repository,
    config: &Config,
    now: Time,
    number: u64,
    after: u64,
    since: Option<Time>,
) -> Result<Answer, Error> {
    let limits = &config.limits;
    let since = match since {
        Some(time) => Some(domain::stamp(config, time)),
        None => None,
    };
    let item = repository.item(number)?;
    let mut comments = List::with_capacity(limits.page_size);
    let mut more = false;
    for (&id, comment) in &item.comments {
        if id <= after || !comment_since(comment, since) {
            continue;
        }
        if comments.room() == 0 {
            more = true;
            break;
        }
        comments.push(comment.view(id)).expect("checked for room above");
    }
    Ok(Answer::Item { item: summary(item, number, now), comments: comments.into_boxed(), more })
}

fn summary(item: &crate::store::Item, number: u64, now: Time) -> Summary {
    let mut summary = item.summary(number);
    if let Some(pull) = &item.pull
        && let Some(shown) = crate::lag::active(pull, now)
    {
        summary.state = shown.state;
        summary.merged = shown.merged.is_some();
    }
    summary
}

// An edit's time is the comment's update, even when the item's time stays still.
fn comment_since(comment: &crate::store::Comment, since: Option<Time>) -> bool {
    let updated = match comment.edited {
        Some(time) => time,
        None => comment.created,
    };
    match since {
        Some(since) => updated >= since,
        None => true,
    }
}

fn shown_open_pull(repository: &Repository, now: Time, head: &[u8], base: &[u8]) -> Option<u64> {
    for (&number, item) in &repository.items {
        if let Some(pull) = &item.pull
            && crate::lag::state(item, now) == State::Open
            && *pull.head == *head
            && *pull.base == *base
        {
            return Some(number);
        }
    }
    None
}

fn open_pulls(
    domain: &Domain,
    config: &Config,
    repository: &Repository,
    head: Option<&[u8]>,
    base: Option<&[u8]>,
    page: u32,
    limit: u32,
) -> Result<Answer, Error> {
    let size = if limit == 0 { config.limits.page_size } else { limit.min(config.limits.page_size) };
    let skip = u64::from(page.saturating_sub(1)).saturating_mul(u64::from(size));
    let mut skipped: u64 = 0;
    let mut answer = List::with_capacity(size);
    for (&number, item) in &repository.items {
        let Some(pull) = &item.pull else { continue };
        if crate::lag::state(item, domain.now) != State::Open {
            continue;
        }
        if let Some(head) = head
            && pull.head.as_ref() != head
        {
            continue;
        }
        if let Some(base) = base
            && pull.base.as_ref() != base
        {
            continue;
        }
        if skipped < skip {
            skipped = skipped.saturating_add(1);
            continue;
        }
        if answer.room() == 0 {
            break;
        }
        let Answer::Pull(pull) = pulls::view(domain, config, repository, number)? else { unreachable!("pull view") };
        answer.push(pull).expect("a pull page");
    }
    Ok(Answer::Pulls(answer.into_boxed()))
}

/// A read's hold is declared on the requested commit, not the current head.
pub(crate) fn held(
    domain: &Domain,
    config: &Config,
    repository: &[u8],
    user: u64,
    commit: u64,
    path: &[u8],
) -> Option<Duration> {
    let cue = config.held_reads.as_deref()?;
    if path.is_empty() {
        return None;
    }
    let repository = domain.repositories.get(*domain.names.get(repository)?)?;
    if repository.gone || !repository.has.contains(&commit) {
        return None;
    }
    repository.require(user, Permission::Read).ok()?;
    let mut file = domain.object(commit)?.tree.get(cue)?.as_ref();
    if file.len() > usize_of(config.limits.content_bytes) {
        return None;
    }
    loop {
        let end = match skein_lib::bytes::find(file, b"\n") {
            Some(end) => end,
            None => file.len(),
        };
        let (line, rest) = file.split_at_checked(end)?;
        if let Some((span, named)) = crate::ci::phase(line)
            && named == path
        {
            return Some(span);
        }
        file = rest.strip_prefix(b"\n")?;
    }
}

fn file(domain: &Domain, repository: &Repository, commit: u64, path: &[u8]) -> Result<Answer, Error> {
    if !repository.has.contains(&commit) {
        return Err(Error::Missing(What::Commit));
    }
    let tree = &domain.commits.get(&commit).expect("a commit of the store").tree;
    if !path.is_empty()
        && let Some(content) = tree.get(path)
    {
        return Ok(Answer::File(copy_of(content)));
    }
    let links = domain.directory_links.get(&commit);
    let mut children = skein_lib::Map::with_capacity(tree.len());
    for (key, _) in tree {
        let child = if path.is_empty() {
            key.as_ref()
        } else {
            let Some(tail) = key.strip_prefix(path) else { continue };
            let Some(child) = tail.strip_prefix(b"/") else { continue };
            child
        };
        let (name, kind) = match skein_lib::bytes::find(child, b"/") {
            Some(at) => (child.get(..at).expect("slash position"), crate::api::EntryKind::Directory),
            None => {
                let kind = if let Some(links) = links
                    && links.contains(&**key)
                {
                    crate::api::EntryKind::Link
                } else {
                    crate::api::EntryKind::File
                };
                (child, kind)
            }
        };
        // An exact key wins even when other keys have it as their prefix.
        if children.get(name).is_none() || kind != crate::api::EntryKind::Directory {
            children.insert(copy_of(name), kind).expect("at most one child per key");
        }
    }
    if children.is_empty() {
        return Err(Error::Missing(What::File));
    }
    let mut entries = List::with_capacity(children.len());
    for (name, kind) in &children {
        entries.push(crate::api::Entry { name: copy_of(name), kind: *kind }).expect("one entry per child");
    }
    Ok(Answer::Directory(entries.into_boxed()))
}
