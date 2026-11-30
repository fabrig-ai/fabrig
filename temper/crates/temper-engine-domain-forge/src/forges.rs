//! Forge records and the machine's places (temper/docs/design/protocol/forge/engine.md, 1; temper/docs/design/domain/forge/adoption-connection.md, 1).
use crate::{
    Bot, Configured, Domain, FirstIntent, ForgeFull, ForgeRecord, ForgeState, ForgeTable, Key, Kind, Machine, Mode,
    Owned, Place, Request, Role, Stored,
};
use alloc::boxed::Box;
use skein_lib::{Map, Queue};

impl Domain {
    /// Keep the machine's places for new forges.
    pub fn set_machine(&mut self, machine: Machine) {
        self.machine = Some(machine);
    }

    /// The kept record, whatever its state.
    #[must_use]
    pub fn record(&self, forge: u16) -> Option<&ForgeRecord> {
        self.records.get(&forge)
    }

    /// The kept forge's link, absent for an ended or unknown forge (temper/docs/design/domain/forge/adoption-person.md, 1).
    #[must_use]
    pub fn link(&self, forge: u16) -> Option<crate::Link> {
        let record = self.records.get(&forge)?;
        match record.state {
            ForgeState::Kept => record.person,
            ForgeState::Ended { .. } => None,
        }
    }

    /// The project and forge pairs whose repositories can take a landing.
    #[must_use]
    pub fn writable_forge_pairs(&self) -> Map<(u32, u16), &[u8]> {
        let mut pairs = Map::with_capacity(self.repositories.len());
        for (_, row) in &self.repositories {
            let forge = row.provider.forge;
            if row.role != Role::Context && row.kinds.push && !self.forge_ended(forge) {
                pairs.insert((row.project, forge), row.host.as_ref()).expect("one pair per writable repository");
            }
        }
        pairs
    }

    /// Ended at removal's decision, or absent (temper/docs/design/domain/forge/adoption-connection.md, 1).
    #[must_use]
    pub fn forge_ended(&self, forge: u16) -> bool {
        match self.record(forge) {
            Some(record) => match record.state {
                ForgeState::Kept => false,
                ForgeState::Ended { .. } => true,
            },
            None => !self.configured.contains_key(&forge),
        }
    }

    /// Whether a real forge of any state is kept (temper/docs/design/protocol/setup/playground.md).
    #[must_use]
    pub fn real_forge_kept(&self) -> bool {
        for (_, record) in &self.records {
            if record.mode != Mode::Fake {
                return true;
            }
        }
        false
    }
}

/// Pending place choices reserve a record slot and a number until their answer.
pub(crate) fn full(d: &Domain) -> Option<ForgeFull> {
    let figure = d.records.capacity();
    if d.records.len().saturating_add(d.choosing.len()) >= figure {
        Some(ForgeFull { table: ForgeTable::Forges, figure })
    } else {
        None
    }
}

pub(crate) fn room(d: &Domain) -> bool {
    full(d).is_none() && d.choosing.len() < u32::from(u16::MAX.saturating_sub(d.forge_number))
}

/// Make a record numbered next; refuse at the kept-forges bound or when numbers are spent.
#[expect(clippy::too_many_arguments, reason = "shared forge-making surface carries the record fields")]
pub(crate) fn make(
    d: &mut Domain,
    kind: Kind,
    mode: Mode,
    place: Place,
    git_program: Option<Box<[u8]>>,
    read_only: bool,
    bot: Bot,
    asked: bool,
    first: Option<FirstIntent>,
    out: &mut Queue<Request>,
) -> Option<u16> {
    if !room(d) {
        return None;
    }
    let number = d.forge_number.checked_add(1)?;
    d.forge_number = number;
    out.push(Request::Save { record: Stored::ForgeNumber { last: number }, release: None, read_afresh: None });
    let record = ForgeRecord {
        link_client: None,
        number,
        kind,
        mode,
        state: ForgeState::Kept,
        place,
        git_program,
        read_only,
        bot,
        asked,
        first,
        person: None,
    };
    save(d, record.clone(), out);
    out.push(Request::ForgeKept(record));
    Some(number)
}

/// Save a changed record and keep its public configuration in step.
pub(crate) fn save(d: &mut Domain, record: ForgeRecord, out: &mut Queue<Request>) {
    d.identities.insert(record.number, u32::from(record.number)).expect("admitted forge credential");
    d.configured.insert(record.number, configured_of(&record)).expect("admitted configured forge");
    d.records.insert(record.number, record.clone()).expect("admitted forge record");
    out.push(Request::Save { record: Stored::Forge(record), release: None, read_afresh: None });
}

/// Erase a record whole; its number stays spent (temper/docs/design/domain/forge/adoption-connection.md, 1).
pub(crate) fn erase(d: &mut Domain, forge: u16, out: &mut Queue<Request>) {
    d.identities.remove(&forge);
    d.records.remove(&forge);
    d.configured.remove(&forge);
    d.catching_up_seen.remove(&forge);
    out.push(Request::Erase { key: Key::Forge(forge) });
}

pub(crate) fn configured_of(record: &ForgeRecord) -> Configured {
    Configured {
        number: record.number,
        kind: record.kind,
        mode: record.mode,
        bot: record.bot.login.clone(),
        owned: match record.mode {
            Mode::Owned => Some(Owned { forgejo: Box::new([]), runner: None, password: Box::new([]) }),
            Mode::Connected | Mode::Managed | Mode::Fake => None,
        },
        git: record.place.git.clone(),
        web: record.place.web.clone(),
        asked: record.asked,
        admin_connect: record.mode == Mode::Managed,
        read_only: record.read_only,
    }
}

/// Admit document forges until startup supplies only records.
pub(crate) fn document(
    limit: u32,
    forges: &[Configured],
) -> Result<(Map<u16, Configured>, u16), skein_forge::api::Error> {
    if forges.len() > usize::try_from(limit).expect("forge count fits usize") {
        return Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::exact(
            skein_forge::api::Bound::Forge,
            u64::from(limit),
            skein_lib::len_u64(forges.len()),
        )));
    }
    // Document forges and records each enter at the kept-forges bound.
    let mut configured = Map::uncapped();
    let mut forge_number = 0;
    for forge in forges {
        forge_number = forge_number.max(forge.number);
        if forge.git.len() > skein_lib::usize_of(crate::PULL_ADDRESS_BYTES) {
            return Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::exact(
                skein_forge::api::Bound::Forge,
                u64::from(crate::PULL_ADDRESS_BYTES),
                skein_lib::len_u64(forge.git.len()),
            )));
        }
        if configured.insert(forge.number, forge.clone()).is_err() {
            return Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed()));
        }
    }
    Ok((configured, forge_number))
}
