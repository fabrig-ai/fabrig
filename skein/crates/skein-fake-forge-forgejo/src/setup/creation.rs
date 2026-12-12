//! Creates repositories and files in the lent domain, keeping protocol identities bounded.
use super::{Store, absent, concat, encoded, full, refusal};
use crate::{Config, Hosted, Limits, Repository, response::Reply};
use alloc::boxed::Box;
use skein_fake_forge_domain::{
    self as domain,
    api::{Error, Permission},
};
use skein_forge::forgejo::{
    document::CreatedRepository,
    request::{Repo, Request},
    server::Answer,
};
use skein_lib::{Env, usize_of};

impl Store {
    pub(super) fn creation(
        &mut self,
        request: &Request,
        user: u64,
        config: &mut Config,
        env: &Env<Limits>,
        hosted: &mut Hosted<'_>,
    ) -> Option<Reply> {
        if let Some(reply) = contents(request, user, env, hosted) {
            return Some(reply);
        }
        if let Request::CreateRepository { org, name, private } = request {
            let limits = &env.limits;
            if !self.resolve_user(config, user).is_admin {
                return Some(refusal(403, b"user should be the site admin", limits));
            }
            let Some(organization) = self.organization(org) else {
                return Some(absent(limits));
            };
            let Some(owner) = self.find(&organization.owner) else {
                return Some(absent(limits));
            };
            let owner = owner.id;
            if !repository_name(name) {
                return Some(refusal(422, b"invalid repository name", limits));
            }
            let full_name = concat(&[org, b"/", name]);
            if hosted.domain.metadata(&full_name).is_ok() {
                return Some(refusal(409, b"repository already exists", limits));
            }
            if full_name.len() > usize_of(limits.documents.target_bytes)
                || config.repositories.room() == 0
                || (*private && self.private.room() == 0)
            {
                return Some(full(limits));
            }
            let Some(id) = self.repository_high.checked_add(1) else {
                return Some(full(limits));
            };
            if let Err(error) = domain::create_repository(hosted.domain, hosted.config, id, &full_name, name, owner) {
                return Some(failed(error, limits));
            }
            self.repository_high = id;
            if hosted.domain.can_grant(&full_name, user) == Ok(true) {
                domain::grant(hosted.domain, &full_name, user, Permission::Admin);
            }
            config
                .repositories
                .push(Repository { id, full: full_name.clone(), protected: None })
                .expect("identity room checked");
            if *private {
                self.private.push(u64::from(id)).expect("private room checked");
            }
            return Some(encoded(
                201,
                Answer::CreatedRepository(CreatedRepository {
                    id: u64::from(id),
                    full_name: full_name.clone(),
                    default_branch: b"main".as_slice().into(),
                    clone_url: concat(&[&config.base, b"/", &full_name, b".git"]),
                    ssh_url: concat(&[b"ssh://git@localhost/", &full_name, b".git"]),
                }),
                limits,
            ));
        }
        if let Request::CreateFile { at, path, branch, content, message, author } = request {
            let limits = &env.limits;
            let full_name = path_of(at);
            let signature = domain::Signature { name: author.name.clone(), email: author.email.clone() };
            let domain_env = env.with(hosted.config.clone());
            let result = domain::create_file(
                hosted.domain,
                &domain_env,
                &full_name,
                branch,
                path,
                content,
                message,
                signature,
                user,
            );
            return Some(match result {
                Ok(commit) => encoded(201, Answer::CreatedFile { commit: crate::routes::object(commit) }, limits),
                Err(Error::Exists) => refusal(422, b"file already exists", limits),
                Err(error) => failed(error, limits),
            });
        }
        None
    }
}
fn path_of(at: &Repo) -> Box<[u8]> {
    concat(&[&at.owner, b"/", &at.name])
}
pub(super) fn repository_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 100 || name == b"." || name == b".." {
        return false;
    }
    for byte in name {
        if !byte.is_ascii_alphanumeric() && !b"._-".contains(byte) {
            return false;
        }
    }
    true
}
fn failed(error: Error, limits: &Limits) -> Reply {
    let failure = crate::errors::answer(&error, crate::Route::CreateFile, skein_lib::Time::ZERO);
    crate::response::failure(limits, failure)
}

fn contents(request: &Request, user: u64, env: &Env<Limits>, hosted: &mut Hosted<'_>) -> Option<Reply> {
    if let Request::ChangeFiles { at, branch, new_branch, message, files } = request {
        let limits = &env.limits;
        let mut changes = skein_lib::List::with_capacity(limits.documents.inner);
        for file in files {
            let expected = match &file.sha {
                Some(sha) => {
                    let Some(id) = skein_forge::forgejo::id::read(sha) else {
                        return Some(refusal(422, b"invalid blob sha", limits));
                    };
                    if id.format != skein_forge::forgejo::id::ObjectFormat::Sha1 {
                        return Some(refusal(422, b"invalid blob sha", limits));
                    }
                    let mut bytes = [0; 20];
                    for (out, byte) in bytes.iter_mut().zip(id.bytes) {
                        *out = byte;
                    }
                    Some(bytes)
                }
                None => None,
            };
            if changes
                .push(domain::ContentsChange { path: file.path.clone(), content: file.content.clone(), expected })
                .is_err()
            {
                return Some(full(limits));
            }
        }
        let result = domain::change_files(
            hosted.domain,
            &env.with(hosted.config.clone()),
            &path_of(at),
            branch,
            new_branch.as_deref(),
            message,
            changes.as_slice(),
            user,
        );
        return Some(match result {
            Ok(commit) => encoded(201, Answer::CreatedFile { commit: crate::routes::object(commit) }, limits),
            Err(Error::Exists) => refusal(422, b"file already exists", limits),
            Err(error) => failed(error, limits),
        });
    }
    None
}
