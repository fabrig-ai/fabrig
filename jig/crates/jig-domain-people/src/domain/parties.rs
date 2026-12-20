//! Parties, sign-ins, project roles and restart census.
use super::{Domain, again, fact, prune_unheld_roles, refused, signed_out};
use crate::{
    Again, Fact, Holding, Identity, IdentityKey, InitialOwner, Key, Kind, LimitKind, Limits, Outcome, Refusal, Reply,
    Request, Role, Seed, Stored,
};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use skein_lib::{Duration, Env, Id, List, Queue, ReplyTo, Time, Token, Wall};

const DAY: Duration = Duration::from_secs(86_400);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct SignIn {
    pub(super) person: u64,
    pub(super) expires: Wall,
    pub(super) due: Time,
}

impl Domain {
    /// People census for the host rule; restoration is conservative.
    #[must_use]
    pub fn persons(&self) -> u32 {
        if !self.ready() {
            return u32::MAX;
        }
        let mut count = 0_u32;
        for (_, identity) in &self.people {
            if self.kind_of(identity) == Kind::Person {
                count = count.saturating_add(1);
            }
        }
        count
    }
    #[must_use]
    pub fn parties(&self) -> List<u64> {
        let mut parties = List::with_capacity(self.people.len());
        if self.ready() || self.start_lookup() {
            for (party, _) in &self.people {
                parties.push(*party).expect("one entry per stored identity");
            }
        }
        parties
    }
}

pub(super) fn valid_identity(limits: &Limits, identity: &Identity) -> bool {
    let Some(first) = identity.key.subject.len().checked_add(identity.login.len()) else {
        return false;
    };
    match first.checked_add(identity.name.len()) {
        Some(bytes) => !identity.key.subject.is_empty() && bytes <= skein_lib::length::usize_of(limits.identity_bytes),
        None => false,
    }
}

#[expect(clippy::result_large_err, reason = "return the bounded contract outcome by value to the caller")]
pub(super) fn apply_roles(
    domain: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    out: &mut Queue<Request>,
) -> Result<(), Outcome> {
    if !domain.ready() {
        return Err(Outcome::Again(Again::NotReady));
    }
    let flight = domain.party_pending(Id::from_token(request)).ok_or(Outcome::refused(Refusal::Unknown))?;
    let (project, holdings) =
        flight.part.as_ref().unwrap_or(&flight.intent).roster().ok_or(Outcome::refused(Refusal::Unknown))?;
    if !domain.roles.contains_key(&project) {
        return Err(Outcome::refused(Refusal::Unknown));
    }
    if role(domain, flight.key.person, project) != Some(Role::Owner) {
        return Err(Outcome::refused(Refusal::Role { held: role(domain, flight.key.person, project) }));
    }
    valid_roles(domain, &env.limits, project, holdings)?;
    for holding in holdings {
        if holding.person == 0 {
            return Err(Outcome::refused(Refusal::Limit { which: LimitKind::Roles }));
        }
        if !domain.people.contains_key(&holding.person) {
            return Err(Outcome::refused(Refusal::Unknown));
        }
    }
    let holdings = Box::<[Holding]>::from(holdings);
    replace_roles(domain, project, holdings, out);
    Ok(())
}

pub(super) fn replace_roles(domain: &mut Domain, project: u32, holdings: Box<[Holding]>, out: &mut Queue<Request>) {
    out.push(Request::Save { record: Stored::Roles { project, holdings: holdings.clone() } });
    let previous = domain.roles.insert(project, holdings).expect("role row room validated");
    prune_unheld_roles(domain, project);
    let Some(previous) = previous else { return };
    let mut parties = List::with_capacity(u32::try_from(previous.len()).expect("bounded previous roster"));
    for holder in previous {
        if role(domain, holder.person, project).is_none() {
            domain.access.lost(super::Access::Role { project, party: holder.person });
            parties.push(holder.person).expect("subset of previous roster");
        }
    }
    if !parties.is_empty() {
        out.push(Request::ReadingLost { project, parties: parties.into_boxed() });
    }
}

#[expect(clippy::result_large_err, reason = "return the bounded contract outcome by value to the caller")]
pub(super) fn valid_roles(domain: &Domain, limits: &Limits, project: u32, holdings: &[Holding]) -> Result<(), Outcome> {
    if holdings.len() > skein_lib::length::usize_of(limits.holdings) {
        return Err(Outcome::refused(Refusal::Limit { which: LimitKind::Roles }));
    }
    if !domain.roles.contains_key(&project) && domain.roles.len() >= limits.projects {
        return Err(Outcome::Again(Again::Busy));
    }
    for (at, holding) in holdings.iter().enumerate() {
        match holding.role {
            Role::Policy { role } if role <= 3 => {
                return Err(Outcome::refused(Refusal::Limit { which: LimitKind::Roles }));
            }
            Role::Owner | Role::Maintainer | Role::Member | Role::Observer | Role::Policy { .. } => {}
        }
        for earlier in holdings.iter().take(at) {
            if earlier.person == holding.person {
                return Err(Outcome::refused(Refusal::Limit { which: LimitKind::Roles }));
            }
        }
    }
    Ok(())
}

pub(super) fn seed(
    domain: &mut Domain,
    limits: &Limits,
    project: u32,
    collaborators: &[Seed],
    out: &mut Queue<Request>,
) {
    assert!(domain.can_seed(limits, project, collaborators), "root preflights an adoption seed");
    let old = domain.roles.get(&project).expect("preflighted project");
    let mut holdings = List::with_capacity(limits.holdings);
    for holding in &**old {
        holdings.push(*holding).expect("preflighted roster room");
    }
    let mut changed = false;
    for collaborator in collaborators {
        let person = match domain.identities.get(&collaborator.identity) {
            Some(person) => *person,
            None => {
                let person = collaborator.candidate;
                let identity = Identity { key: collaborator.identity.clone(), login: Box::new([]), name: Box::new([]) };
                domain.identities.insert(collaborator.identity.clone(), person).expect("preflighted identity room");
                domain.people.insert(person, identity.clone()).expect("preflighted person room");
                out.push(Request::Save { record: Stored::Person { number: person, identity } });
                person
            }
        };
        if !has_person(holdings.as_slice(), person) {
            holdings.push(Holding { person, role: collaborator.role }).expect("preflighted roster room");
            changed = true;
        }
    }
    if changed {
        let holdings = holdings.into_boxed();
        domain.roles.insert(project, holdings.clone()).expect("preflighted project");
        out.push(Request::Save { record: Stored::Roles { project, holdings } });
    }
}

pub(super) fn has_person(holdings: &[Holding], person: u64) -> bool {
    for holding in holdings {
        if holding.person == person {
            return true;
        }
    }
    false
}

pub(super) fn make_service(
    domain: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    person: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        out.push(Request::ServiceMade { request, outcome: Outcome::Again(Again::NotReady) });
        return;
    }
    let flight = domain.party_pending(Id::from_token(request)).expect("service creation names a live keyed flight");
    let intent = flight.part.as_ref().unwrap_or(&flight.intent);
    let Some(Op::MakeService { name, role: service_role }) = intent.single() else {
        unreachable!("service creation is routed only from its operation");
    };
    let (project, name, service_role) = (intent.project(), name.clone(), *service_role);
    let identity = Identity {
        key: IdentityKey { provider: domain.deployment_provider, subject: person.to_be_bytes().into() },
        login: Box::new([]),
        name,
    };
    let holdings = domain.roles.get(&project);
    let outcome = if role(domain, flight.key.person, project) != Some(Role::Owner) {
        Outcome::refused(Refusal::Role { held: role(domain, flight.key.person, project) })
    } else if person == 0 || domain.people.contains_key(&person) || domain.identities.contains_key(&identity.key) {
        Outcome::refused(Refusal::Unknown)
    } else if !valid_identity(&env.limits, &identity) {
        Outcome::refused(Refusal::Limit { which: LimitKind::Identity })
    } else if domain.people.len() >= env.limits.people
        || match holdings {
            Some(rows) => rows.len() >= skein_lib::length::usize_of(env.limits.holdings),
            None => true,
        }
    {
        Outcome::Again(Again::Busy)
    } else {
        let old = holdings.expect("project room checked");
        let mut next = List::with_capacity(env.limits.holdings);
        for holding in &**old {
            next.push(*holding).expect("preflighted role room");
        }
        next.push(Holding { person, role: service_role }).expect("preflighted role room");
        let next = next.into_boxed();
        let indexed = domain.identities.insert(identity.key.clone(), person);
        assert!(indexed == Ok(None), "service identity preflighted");
        let saved = domain.people.insert(person, identity.clone());
        assert!(saved == Ok(None), "service person preflighted");
        let saved = domain.roles.insert(project, next.clone());
        assert!(saved.is_ok(), "service project preflighted");
        out.push(Request::Save { record: Stored::Person { number: person, identity } });
        out.push(Request::Save { record: Stored::Roles { project, holdings: next } });
        Outcome::ServiceMade { person }
    };
    out.push(Request::ServiceMade { request, outcome });
}

/// The first owners whose first sign-ins seed their roles: none once the first start is over.
pub(super) fn seeds(owners: &[InitialOwner], seeding: bool) -> &[InitialOwner] {
    if seeding { owners } else { &[] }
}

pub(super) struct SigningIn {
    pub(super) candidate: u64,
    pub(super) number: u64,
    pub(super) identity: Identity,
    pub(super) kind: Kind,
    pub(super) held: Option<u64>,
    pub(super) until: Option<Wall>,
}

#[expect(
    clippy::too_many_lines,
    reason = "one sign-in decision checks replay and held ownership before capacity and writes"
)]
pub(super) fn signin(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    signing: SigningIn,
    out: &mut Queue<Request>,
) {
    let SigningIn { candidate, number, identity, kind, held, until } = signing;
    if !domain.ready() {
        return again(to, Again::NotReady, out);
    }
    if !valid_identity(&env.limits, &identity) {
        return refused(to, Refusal::Limit { which: LimitKind::Identity }, out);
    }
    match kind {
        Kind::Person if identity.key.provider == domain.deployment_provider => {
            return signed_out(to, out);
        }
        Kind::Service if identity.key.provider != domain.deployment_provider => {
            return signed_out(to, out);
        }
        Kind::Person | Kind::Service => {}
    }
    let known = domain.identities.get(&identity.key).copied();
    if kind == Kind::Service && known.is_none() {
        return signed_out(to, out);
    }
    let person = known.unwrap_or(candidate);
    if let Some(old) = domain.sign_ins.get(&number) {
        if old.person != person {
            return signed_out(to, out);
        }
        if old.expires <= env.wall || old.due <= env.now {
            return signed_out(to, out);
        }
        return out
            .push(Request::Reply { to, reply: Reply::SignedIn { person, sign_in: number, expires: old.expires } });
    }
    if let Some(held) = held
        && let Some(row) = domain.sign_ins.get(&held)
    {
        // A held sign-in is kept only for the same person as the identity.
        #[expect(clippy::collapsible_if, reason = "held ownership is an explicit comparison")]
        if row.person == person {
            if row.expires > env.wall && row.due > env.now {
                return out.push(Request::Reply {
                    to,
                    reply: Reply::SignedIn { person, sign_in: held, expires: row.expires },
                });
            }
        }
    }
    if let Some(cap) = until
        && cap <= env.wall
    {
        return refused(to, Refusal::Unknown, out);
    }
    if domain.sign_ins.len() >= env.limits.sign_ins {
        if let Some(number) = domain.alarms.expire(env.now) {
            end_signin(domain, number, out);
        } else if let Some(&(expires, number)) = domain.expiries.first()
            && expires <= env.wall
        {
            end_signin(domain, number, out);
        } else {
            let &(earliest, _) = domain.expiries.first().expect("positive full sign-in pool has an expiry");
            assert!(earliest > env.wall, "full sign-ins are live by both clocks");
            return out.push(Request::Reply { to, reply: Reply::Full { sign_ins: env.limits.sign_ins, earliest } });
        }
    }
    if known.is_none() {
        if domain.people.len() >= env.limits.people {
            return again(to, Again::Busy, out);
        }
        assert!(!domain.people.contains_key(&person), "root gives a fresh candidate person number");
        // Reserve all bootstrap role slots before making either record.
        for owner in seeds(&domain.owners, domain.seeding) {
            if owner.identity == identity.key {
                let Some(holdings) = domain.roles.get(&owner.project) else {
                    return refused(to, Refusal::Unknown, out);
                };
                if holdings.len() >= skein_lib::length::usize_of(env.limits.holdings) && !has_person(holdings, person) {
                    return again(to, Again::Busy, out);
                }
            }
        }
    }
    let Some((lifetime_expiry, _)) = life_window(env) else {
        return refused(to, Refusal::Limit { which: LimitKind::Arithmetic }, out);
    };
    let expires = match until {
        None => lifetime_expiry,
        Some(cap) => core::cmp::min(lifetime_expiry, cap),
    };
    if known.is_none() {
        let indexed = domain.identities.insert(identity.key.clone(), person);
        assert!(indexed == Ok(None), "new identity has room");
        // Each project occurs at most once for this identity in configuration.
        for owner in seeds(&domain.owners, domain.seeding) {
            if owner.identity != identity.key {
                continue;
            }
            let old = domain.roles.get(&owner.project).expect("bootstrap project admitted");
            let mut amended = List::with_capacity(env.limits.holdings);
            for holding in &**old {
                if holding.person != person {
                    amended.push(*holding).expect("bounded list room checked");
                }
            }
            amended.push(Holding { person, role: Role::Owner }).expect("bounded list room checked");
            let holdings = amended.into_boxed();
            out.push(Request::Save { record: Stored::Roles { project: owner.project, holdings: holdings.clone() } });
            let saved = domain.roles.insert(owner.project, holdings);
            assert!(saved.is_ok(), "existing bootstrap project");
        }
    }
    let changed = kind == Kind::Person
        && match domain.people.get(&person) {
            Some(old) => old != &identity,
            None => true,
        };
    if changed {
        out.push(Request::Save { record: Stored::Person { number: person, identity: identity.clone() } });
        let saved = domain.people.insert(person, identity);
        assert!(saved.is_ok(), "person admitted before mutation");
    }
    save_signin(domain, number, SignIn { person, expires, due: deadline(env, expires) }, out);
    out.push(Request::Reply { to, reply: Reply::SignedIn { person, sign_in: number, expires } });
    fact(domain, Fact::SignedIn { person, sign_in: number });
}

pub(super) fn deadline(env: &Env<Limits>, expires: Wall) -> Time {
    let left = Duration::from_nanos(expires.as_nanos().saturating_sub(env.wall.as_nanos()));
    env.now.saturating_add(left)
}

fn life_window(env: &Env<Limits>) -> Option<(Wall, Duration)> {
    let lifetime = env.limits.sign_in_lifetime;
    let half = Duration::from_nanos(lifetime.as_nanos().div_euclid(2));
    let span = lifetime.checked_add(core::cmp::min(DAY, half))?;
    let expires = Wall::from_nanos(env.wall.as_nanos().checked_add(span.as_nanos())?);
    Some((expires, span))
}

fn save_signin(domain: &mut Domain, number: u64, signin: SignIn, out: &mut Queue<Request>) {
    let old = domain.sign_ins.insert(number, signin).expect("room for a new or existing sign-in");
    if let Some(old) = old {
        if old.person != signin.person {
            domain.access.lost(super::Access::SignIn(number));
        }
        let removed = domain.expiries.remove(&(old.expires, number));
        assert!(removed, "each held sign-in has its saved expiry indexed");
    }
    let indexed = domain.expiries.insert((signin.expires, number));
    assert!(indexed == Ok(true), "one saved expiry per sign-in");
    let armed = domain.alarms.arm(number, signin.due);
    assert!(armed.is_ok(), "one alarm per admitted sign-in");
    out.push(Request::Save { record: Stored::SignIn { number, person: signin.person, expires: signin.expires } });
}

pub(super) fn renew(domain: &mut Domain, env: &Env<Limits>, to: ReplyTo, number: u64, out: &mut Queue<Request>) {
    if !domain.ready() {
        return again(to, Again::NotReady, out);
    }
    let Some(old) = domain.sign_ins.get(&number).copied() else {
        return signed_out(to, out);
    };
    if old.expires <= env.wall || old.due <= env.now {
        end_signin(domain, number, out);
        return signed_out(to, out);
    }
    let Some((candidate, span)) = life_window(env) else {
        return refused(to, Refusal::Limit { which: LimitKind::Arithmetic }, out);
    };
    let expires = core::cmp::max(old.expires, candidate);
    // The saved wall expiry can be further away after a backward correction.
    let due = env.now.saturating_add(span);
    save_signin(domain, number, SignIn { person: old.person, expires, due }, out);
    out.push(Request::Reply { to, reply: Reply::Renewed { expires } });
}

pub(super) fn reissue_service(domain: &mut Domain, env: &Env<Limits>, request: Token, out: &mut Queue<Request>) {
    let id = Id::from_token(request);
    let flight = domain.party_pending(id).expect("pending service reissue");
    let Some(Op::ReissueService { party }) = flight.intent.single() else { unreachable!("service reissue flight") };
    let party = *party;
    let outcome = match may_reissue(domain, flight.key.person, party) {
        Ok(()) => {
            let mut ending = List::with_capacity(domain.sign_ins.len());
            for (number, signin) in &domain.sign_ins {
                if signin.person == party {
                    ending.push(*number).expect("at most one entry per sign-in");
                }
            }
            for number in ending.into_boxed() {
                end_signin(domain, number, out);
            }
            Outcome::ServiceReissued { party }
        }
        Err(why) => Outcome::refused(why),
    };
    super::answer_decided(domain, env, id, outcome, out);
}

fn may_reissue(domain: &Domain, asker: u64, service: u64) -> Result<(), Refusal> {
    match domain.kind(service) {
        None => return Err(Refusal::Unknown),
        Some(Kind::Person) => return Err(Refusal::NotOffered),
        Some(Kind::Service) if asker == service => return Err(Refusal::NotOffered),
        Some(Kind::Service) => {}
    }
    let held = role(domain, asker, crate::DEPLOYMENT);
    if held == Some(Role::Owner) {
        return Ok(());
    }
    let mut has_project = false;
    for (project, holdings) in &domain.roles {
        if *project != crate::DEPLOYMENT && has_person(holdings, service) {
            if role(domain, asker, *project) != Some(Role::Owner) {
                return Err(Refusal::Role { held });
            }
            has_project = true;
        }
    }
    if has_project { Ok(()) } else { Err(Refusal::Role { held }) }
}

pub(super) fn end_signin(domain: &mut Domain, number: u64, out: &mut Queue<Request>) {
    if let Some(signin) = domain.sign_ins.remove(&number) {
        domain.access.lost(super::Access::SignIn(number));
        domain.expiries.remove(&(signin.expires, number));
        domain.alarms.cancel(number);
        out.push(Request::Erase { key: Key::SignIn(number) });
        fact(domain, Fact::SignedOut { sign_in: number });
    }
}

pub(super) fn role(domain: &Domain, person: u64, project: u32) -> Option<Role> {
    for holding in &**domain.roles.get(&project)? {
        if holding.person == person {
            return Some(holding.role);
        }
    }
    None
}
