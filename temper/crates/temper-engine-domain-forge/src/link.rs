//! A box's person and people's own links (temper/docs/design/domain/forge/adoption-person.md, 1–3).
//! Only a connector built under a box keeps the box's link. A closed pipe stops new box links but clears none.
use crate::{
    Domain, ForgeState, Key, Kind, Link, LinkNote, Linking, Mode, PersonAnswer, PersonLink, PersonLinkNote, RecordKind,
    Request, RestoreFit, RestoreSet, Stored, forges,
};
use skein_lib::{List, Map, Queue};

/// Hand the sole owner: clear every link off-box, else those whose person is not that party.
pub(crate) fn owner(d: &mut Domain, party: Option<u64>, out: &mut Queue<Request>) {
    d.owner = party;
    let mut cleared = List::with_capacity(d.records.len());
    for (_, record) in &d.records {
        if let Some(link) = record.person
            && (!d.built_under_box || Some(link.person) != party)
        {
            let mut record = record.clone();
            record.person = None;
            cleared.push(record).expect("one cleared link per kept record");
        }
    }
    for record in &cleared {
        let forge = record.number;
        forges::save(d, record.clone(), out);
        out.push(Request::LinkNoted { forge, note: LinkNote::Cleared });
    }
}

pub(crate) fn person_of(d: &mut Domain, forge: u16, answer: PersonAnswer, out: &mut Queue<Request>) {
    if !d.under_box {
        return;
    }
    let Some(person) = d.owner else { return };
    let Some(record) = d.records.get(&forge) else { return };
    match record.state {
        ForgeState::Kept => {}
        ForgeState::Ended { .. } => return,
    }
    match record.kind {
        Kind::Forgejo => {
            if record.mode != Mode::Owned {
                return;
            }
        }
        Kind::GitHub => {}
    }
    let mut record = record.clone();
    let note = match answer {
        PersonAnswer::Is(user) => {
            if d.is_writer(forge, user) {
                out.push(Request::LinkNoted { forge, note: LinkNote::Writer });
                return;
            }
            let link = Some(Link { user, person });
            if record.person == link {
                return;
            }
            let note = match record.person {
                Some(_) => Some(LinkNote::Replaced),
                None => None,
            };
            record.person = link;
            note
        }
        PersonAnswer::Gone => {
            out.push(Request::LinkNoted { forge, note: LinkNote::Gone });
            return;
        }
        PersonAnswer::NotTheirs => {
            if record.person.take().is_none() {
                return;
            }
            Some(LinkNote::Cleared)
        }
    };
    forges::save(d, record, out);
    if let Some(note) = note {
        out.push(Request::LinkNoted { forge, note });
    }
}

/// Owning both directions keeps forward and reverse lookups in step, even when a box's link shadows one.
#[derive(Hash, Debug)]
pub(crate) struct PersonLinks {
    forges: Map<u16, OnForge>,
    bindings: u32,
    bad: Option<Key>,
}

#[derive(Hash, Debug)]
struct OnForge {
    by_person: Map<u64, u64>,
    by_user: Map<u64, u64>,
}

impl PersonLinks {
    pub(crate) fn new(forges: u32, bindings: u32) -> Self {
        Self { forges: Map::with_capacity(forges), bindings, bad: None }
    }

    fn open(&mut self, forge: u16) -> &mut OnForge {
        if !self.forges.contains_key(&forge) {
            self.forges.insert(forge, OnForge::new(self.bindings)).expect("person links fit the kept forges");
        }
        self.forges.get_mut(&forge).expect("person links opened")
    }

    pub(crate) fn fit(&self, row: &PersonLink) -> Result<(), RestoreFit> {
        let kind = RecordKind::PersonLink;
        crate::domain::restore_room(
            kind,
            RestoreSet::Rows(RecordKind::Forge),
            self.forges.len(),
            self.forges.capacity(),
            self.forges.contains_key(&row.forge),
        )?;
        let (held, replacing) = match self.forges.get(&row.forge) {
            Some(links) => (links.by_person.len(), links.by_person.contains_key(&row.person)),
            None => (0, false),
        };
        crate::domain::restore_room(kind, RestoreSet::Rows(kind), held, self.bindings, replacing)
    }

    pub(crate) fn restore(&mut self, row: PersonLink) {
        let links = self.open(row.forge);
        let taken = match links.by_user.get(&row.user) {
            Some(held) => *held != row.person,
            None => false,
        };
        if row.person == 0 || row.user == 0 || taken {
            self.bad.get_or_insert(Key::PersonLink { forge: row.forge, person: row.person });
        } else {
            links.put(row.person, row.user);
        }
    }

    pub(crate) fn bad_row(&self, d: &Domain) -> Option<Key> {
        if let Some(key) = &self.bad {
            return Some(key.clone());
        }
        for (forge, links) in &self.forges {
            if !kept(d, *forge)
                && let Some((person, _)) = links.by_person.first()
            {
                return Some(Key::PersonLink { forge: *forge, person: *person });
            }
        }
        None
    }
}

impl OnForge {
    fn new(bindings: u32) -> Self {
        Self { by_person: Map::with_capacity(bindings), by_user: Map::with_capacity(bindings) }
    }

    /// Write a link after the user is free and a slot has been checked.
    fn put(&mut self, person: u64, user: u64) {
        if let Some(was) = self.by_person.insert(person, user).expect("person links fit the forge's bindings") {
            self.by_user.remove(&was);
        }
        self.by_user.insert(user, person).expect("one user for each person");
    }
}

fn kept(d: &Domain, forge: u16) -> bool {
    let Some(record) = d.record(forge) else { return false };
    record.state == ForgeState::Kept
}

impl Domain {
    /// The party a forge link answers for this user, the box's link first (adoption-person.md, 3).
    #[must_use]
    pub fn linked_person(&self, forge: u16, user: u64) -> Option<u64> {
        if !kept(self, forge) {
            return None;
        }
        let box_link = self.link(forge);
        if let Some(link) = box_link
            && link.user == user
        {
            return Some(link.person);
        }
        let person = *self.person_links.forges.get(&forge)?.by_user.get(&user)?;
        if let Some(link) = box_link
            && link.person == person
        {
            return None;
        }
        Some(person)
    }

    /// The forge user a link answers for this party, the box's link first (adoption-person.md, 3).
    #[must_use]
    pub fn linked_user(&self, forge: u16, person: u64) -> Option<u64> {
        if !kept(self, forge) {
            return None;
        }
        let box_link = self.link(forge);
        if let Some(link) = box_link
            && link.person == person
        {
            return Some(link.user);
        }
        let user = *self.person_links.forges.get(&forge)?.by_person.get(&person)?;
        if let Some(link) = box_link
            && link.user == user
        {
            return None;
        }
        Some(user)
    }
}

/// Record the latest evidence of a person's own account, apart from any box's link.
#[cfg_attr(not(test), expect(dead_code, reason = "the link exchange wiring calls this decision"))]
pub(crate) fn person_link(
    d: &mut Domain,
    forge: u16,
    person: u64,
    user: u64,
    at: u64,
    out: &mut Queue<Request>,
) -> Linking {
    if !kept(d, forge) {
        return Linking::Ended;
    }
    if d.is_writer(forge, user) {
        out.push(Request::PersonLinkNoted { forge, person, note: PersonLinkNote::Writer { user } });
        return Linking::Writer;
    }
    let (was, from, full) = match d.person_links.forges.get(&forge) {
        Some(links) => (
            links.by_person.get(&person).copied(),
            links.by_user.get(&user).copied(),
            links.by_person.len() == links.by_person.capacity(),
        ),
        None => (None, None, d.person_links.bindings == 0),
    };
    if was == Some(user) {
        return Linking::Same;
    }
    if was.is_none() && from.is_none() && full {
        out.push(Request::PersonLinkNoted { forge, person, note: PersonLinkNote::Full { user } });
        return Linking::Full;
    }
    let links = d.person_links.open(forge);
    if let Some(from) = from {
        links.by_person.remove(&from);
        links.by_user.remove(&user);
        out.push(Request::Erase { key: Key::PersonLink { forge, person: from } });
    }
    links.put(person, user);
    out.push(Request::Save {
        record: Stored::PersonLink(PersonLink { forge, person, user, at }),
        release: None,
        read_afresh: None,
    });
    if let Some(was) = was {
        out.push(Request::PersonLinkNoted { forge, person, note: PersonLinkNote::Replaced { was, user } });
    }
    if let Some(from) = from {
        out.push(Request::PersonLinkNoted { forge, person, note: PersonLinkNote::Taken { from, user } });
    }
    if was.is_none() && from.is_none() {
        out.push(Request::PersonLinkNoted { forge, person, note: PersonLinkNote::Linked { user } });
    }
    Linking::Linked { was, from }
}

pub(crate) fn remove(d: &mut Domain, forge: u16, out: &mut Queue<Request>) {
    if let Some(links) = d.person_links.forges.remove(&forge) {
        for (person, _) in &links.by_person {
            out.push(Request::Erase { key: Key::PersonLink { forge, person: *person } });
        }
    }
}
