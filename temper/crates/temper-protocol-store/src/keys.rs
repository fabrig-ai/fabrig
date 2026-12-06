//! Handwritten keys preserve the forge's derived order (protocol/store.md, section 3).
use alloc::boxed::Box;
use skein_kv::{KeyReader, KeyWriter};
use skein_lib::List;
use temper_engine_domain_forge_vocabulary as forge;

/// Application names for jig's census (protocol/store.md, 3).
pub const KEYSPACES: jig_protocol_store::Keyspaces = jig_protocol_store::Keyspaces {
    owner: "temper",
    families: &[
        (0, "temper.calls"),
        (1, "temper.proposed-effects"),
        (2, "temper.repositories"),
        (3, "temper.holds"),
        (4, "temper.names"),
        (5, "temper.subscriptions"),
        (6, "temper.branch-heads"),
        (7, "temper.pull-states"),
        (8, "temper.ci"),
        (9, "temper.landed"),
        (10, "temper.entries"),
        (11, "temper.clients"),
        (12, "temper.changes"),
        (13, "temper.issues"),
        (14, "temper.releases"),
        (15, "temper.applications"),
        (16, "temper.writers"),
        (18, "temper.bindings"),
        (20, "temper.settings"),
        (21, "temper.flights"),
        (22, "temper.deliveries"),
        (23, "temper.landings"),
        (24, "temper.receipts"),
        (25, "temper.forges"),
        (26, "temper.forge-number"),
        (27, "temper.playground"),
        (28, "temper.tiers"),
        (29, "temper.verifications"),
        (30, "temper.landing-log"),
        (31, "temper.findings"),
        (32, "temper.marks"),
        (33, "temper.qa-passes"),
        (34, "temper.dismissed"),
        (35, "temper.making"),
        (36, "temper.project-facts"),
        (37, "temper.looked"),
        (38, "temper.dial"),
        (39, "temper.decided"),
        (40, "temper.closers"),
        (41, "temper.landed-drafts"),
        (42, "temper.follows"),
        (43, "temper.devices"),
        (CHANGE_COLD, "temper.changes-cold"),
        (CHANGE_HOT, "temper.changes-hot"),
        (PERSON_BRIEF, "temper.person-briefs"),
        (MILESTONE, "temper.milestones"),
        (LIMIT_HOLD, "temper.limit-holds"),
        (WRITES, "temper.writes"),
        (DOT_TEMPER_REVISION, "temper.dot-temper-revision"),
        (COPY, "temper.copies"),
        (KEPT_DOCUMENTS, "temper.goal-plan"),
        (DOCUMENTS, "temper.documents"),
        (PENDING_DOCUMENTS_CHANGE, "temper.pending-documents-change"),
        (PENDING_OFFER_DOCUMENTS, "temper.pending-offer-documents"),
        (ESCALATION, "temper.escalations"),
        (REPOSITORY_REVISION, "temper.repository-revision"),
        (PERSON_LINK, "temper.person-links"),
        (WAITING_FILE, "temper.waiting-files"),
        (WAITING_PIECE, "temper.waiting-pieces"),
        (HANDED_FILE, "temper.handed-files"),
        (127, "temper.history-project"),
        (128, "temper.landing-history"),
        (129, "temper.history-change"),
        (130, "temper.history-landing"),
        (131, "temper.history-last"),
        (HANDED_PIECE, "temper.handed-pieces"),
        (HISTORY_WALL, "temper.history-wall"),
    ],
};

/// The `Binding` family's byte, taken at landing as a version is (protocol/store.md, 2).
pub const BINDING: u8 = 18;
/// The forge's settings of kinds 1 to 3 (temper/docs/design/protocol/store.md, 2).
pub const SETTING: u8 = 20;
// Family bytes 17 and 19 are reserved and are not reused.
/// A write with a committed attempt (protocol/store.md, 2).
pub const FLIGHT: u8 = 21;
/// Forge records (temper/docs/design/protocol/store.md, 2).
pub const FORGE: u8 = 25;
/// Last forge number given (temper/docs/design/protocol/store.md, 2).
pub const FORGE_NUMBER: u8 = 26;
/// Playground state (temper/docs/design/protocol/store.md, 2).
pub const PLAYGROUND: u8 = 27;
/// One repository tier (temper/docs/design/protocol/store.md, 2).
pub const TIER: u8 = 28;
/// One landing's verification (temper/docs/design/protocol/store.md, 2).
pub const VERIFICATION: u8 = 29;
/// Retained landings per repository (protocol/store.md, 2).
pub const LANDING_LOG: u8 = 30;
/// Findings (protocol/store.md, 2).
pub const FINDING: u8 = 31;
/// Repositories being made (temper/docs/design/protocol/store.md, 2).
pub const MAKING: u8 = 35;
/// A person's dismissals (temper/docs/design/protocol/store.md, 2).
pub const DISMISSED: u8 = 34;
/// Project landings and brief (temper/docs/design/protocol/store.md, 2).
pub const PROJECT_FACTS: u8 = 36;
/// A party's sittings (temper/docs/design/protocol/store.md, 2).
pub const LOOKED: u8 = 37;
/// Dials (temper/docs/design/protocol/store.md, 2).
pub const DIAL: u8 = 38;
/// Decisions for a person (temper/docs/design/protocol/store.md, 2).
pub const DECIDED: u8 = 39;
/// A goal closer (temper/docs/design/domain/forge/branches-closer.md, 1).
pub const CLOSER: u8 = 40;
/// Landed drafts (temper/docs/design/protocol/store.md, 2).
pub const LANDED_DRAFT: u8 = 41;
/// A follow record (temper/docs/design/protocol/store.md, 2).
pub const FOLLOW: u8 = 42;
/// A person's devices (temper/docs/design/protocol/store.md, 2).
pub const DEVICE: u8 = 43;
/// A goal's reds (temper/docs/design/domain/forge/reds.md, 6).
pub const RED: u8 = 44;
pub const RED_NUMBER: u8 = 45;
pub const RED_PASS: u8 = 46;
/// Landing history (temper/docs/design/domain/landing-history.md, 4.1).
pub const HISTORY_PROJECT: u8 = 127;
/// A change's two parts (temper/docs/design/protocol/store.md, 2).
pub const CHANGE_COLD: u8 = 47;
pub const CHANGE_HOT: u8 = 48;
/// The forge's milestone row (domain/milestones.md, 8).
pub const PERSON_BRIEF: u8 = 50;
pub const MILESTONE: u8 = 49;
/// A task held on a named limit (protocol/configuration/limit-settings.md, 6).
pub const LIMIT_HOLD: u8 = 51;
/// Temper's own writes on a branch (domain/forge/writes.md, 7).
pub const WRITES: u8 = 52;
/// The project’s repository revision (temper/docs/design/protocol/store.md, 2).
pub const DOT_TEMPER_REVISION: u8 = 53;
pub const COPY: u8 = 54;
pub const KEPT_DOCUMENTS: u8 = 55;
pub const DOCUMENTS: u8 = 56;
pub const PENDING_DOCUMENTS_CHANGE: u8 = 57;
pub const PENDING_OFFER_DOCUMENTS: u8 = 58;
pub const ESCALATION: u8 = 59;
/// A writable repository's own revision (temper/docs/design/protocol/store.md, 2).
pub const REPOSITORY_REVISION: u8 = 60;
pub const PERSON_LINK: u8 = 61;
/// Waiting and handed chat files (temper/docs/design/domain/copies/files.md, 3.2 and 4.2).
pub const WAITING_FILE: u8 = 62;
pub const WAITING_PIECE: u8 = 63;
pub const HANDED_FILE: u8 = 64;
/// Kept handed pieces are loaded on demand, outside the startup walk.
pub const HANDED_PIECE: u8 = 132;
/// Landing history (temper/docs/design/domain/landing-history.md, 4.1).
pub const HISTORY_EVENT: u8 = 128;
/// Landing history (temper/docs/design/domain/landing-history.md, 4.1).
pub const HISTORY_CHANGE: u8 = 129;
/// Landing history (temper/docs/design/domain/landing-history.md, 4.1).
pub const HISTORY_LANDING: u8 = 130;
/// Landing history (temper/docs/design/domain/landing-history.md, 4.1).
pub const HISTORY_LAST: u8 = 131;
/// Change history, in recorded wall order (domain/landing-history.md, 5.4).
pub const HISTORY_WALL: u8 = 133;

fn write_name(writer: &mut KeyWriter, name: &forge::Name) {
    writer.u64(u64::from(name.forge)).u64(u64::from(name.repository));
    match &name.what {
        forge::What::Repository => {
            writer.tag(0);
        }
        forge::What::Branch(segments) => {
            writer.tag(1);
            for segment in segments {
                writer.tag(1).bytes(segment);
            }
            writer.tag(0);
        }
        forge::What::Pull(number) => {
            writer.tag(2).u64(*number);
        }
        forge::What::Issue(number) => {
            writer.tag(3).u64(*number);
        }
    }
}

fn read_name(reader: &mut KeyReader<'_>, limits: &forge::Limits) -> Option<forge::Name> {
    let forge = u16::try_from(reader.u64()?).ok()?;
    let repository = u32::try_from(reader.u64()?).ok()?;
    let what = match reader.tag()? {
        0 => forge::What::Repository,
        1 => forge::What::Branch(read_segments(reader, limits.name_bytes)?),
        2 => forge::What::Pull(reader.u64()?),
        3 => forge::What::Issue(reader.u64()?),
        _ => return None,
    };
    Some(forge::Name { forge, repository, what })
}

fn read_segments(reader: &mut KeyReader<'_>, limit: u32) -> Option<Box<[Box<[u8]>]>> {
    let mut segments = List::with_capacity(limit);
    let mut size = 0_u32;
    for _ in 0..=limit {
        match reader.tag()? {
            0 => return Some(segments.into_boxed()),
            1 => {
                let segment = reader.bytes()?;
                size = size.checked_add(u32::try_from(segment.len()).ok()?.checked_add(1)?)?;
                if size > limit {
                    return None;
                }
                segments.push(segment).ok()?;
            }
            _ => return None,
        }
    }
    None
}

/// The longest relative key under the forge's bounds.
#[must_use]
pub fn largest(limits: &forge::Limits) -> Option<u32> {
    // A pending offer documents key appends the write order to the name.
    let name = limits.name_bytes.checked_mul(3)?.checked_add(27)?;
    let topic = limits.name_bytes.checked_mul(2)?.checked_add(28)?;
    // Writer is one family byte and an eight-byte forge number: 9 bytes.
    // Binding: family byte, two bytes per NUL, and byte-string terminator.
    let making = limits.name_bytes.min(1024).checked_mul(4)?.checked_add(13)?;
    let red = limits.red_key_bytes.checked_mul(2)?.checked_add(11)?;
    // The wall index holds four eight-byte numbers plus the family.
    let history = 33;
    Some(name.max(topic).max(making).max(red).max(history).max(159).max(1 + 2 * 254 + 2))
}

/// Encode one relative key, or refuse it when it exceeds `limit`.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one exhaustive encoder preserves ordered family tags")]
pub fn encode(key: &forge::Key, limit: u32) -> Option<Box<[u8]>> {
    let mut writer = KeyWriter::new(limit);
    match key {
        forge::Key::HistoryProject { project } => {
            writer.tag(HISTORY_PROJECT).u64(u64::from(*project));
        }
        forge::Key::HistoryEvent { project, number } => {
            writer.tag(HISTORY_EVENT).u64(u64::from(*project)).u64(*number);
        }
        forge::Key::HistoryChange { project, change, number } => {
            writer.tag(HISTORY_CHANGE).u64(u64::from(*project)).u64(*change).u64(*number);
        }
        forge::Key::HistoryLanding { project, landing, number } => {
            writer.tag(HISTORY_LANDING).u64(u64::from(*project)).u64(*landing).u64(*number);
        }
        forge::Key::HistoryLast { project, number, change } => {
            writer.tag(HISTORY_LAST).u64(u64::from(*project)).u64(*number).u64(*change);
        }
        forge::Key::HistoryWall { project, change, wall_order, number } => {
            writer.tag(HISTORY_WALL).u64(u64::from(*project)).u64(*change).u64(*wall_order).u64(*number);
        }
        forge::Key::Setting(key) => {
            writer.tag(SETTING).u64(u64::from(key.kind)).u64(u64::from(key.scope)).u64(u64::from(key.number));
            match key.slot {
                forge::settings::SettingSlot::Default => {
                    writer.tag(0);
                }
                forge::settings::SettingSlot::Change => {
                    writer.tag(1);
                }
                forge::settings::SettingSlot::Proposal(proposal) => {
                    writer.tag(2).u64(proposal);
                }
                forge::settings::SettingSlot::Replaced(revision) => {
                    writer.tag(3).u64(revision);
                }
            }
        }
        forge::Key::Follow { project, follow } => {
            writer.tag(FOLLOW).u64(u64::from(*project)).u64(u64::from(*follow));
        }
        forge::Key::Tier { repository, tier } => {
            writer.tag(TIER);
            write_repository(&mut writer, *repository);
            writer.bytes(tier);
        }
        forge::Key::Milestone(task) => {
            writer.tag(MILESTONE).u64(*task);
        }
        forge::Key::LandingLog { repository } => {
            writer.tag(LANDING_LOG);
            write_repository(&mut writer, *repository);
        }
        forge::Key::Verification { repository, commit } => {
            writer.tag(VERIFICATION);
            write_repository(&mut writer, *repository);
            writer.bytes(commit);
        }
        forge::Key::Forge(number) => {
            writer.tag(FORGE).u64(u64::from(*number));
        }
        forge::Key::Red { goal, key } => {
            writer.tag(RED).u64(*goal).bytes(key);
        }
        forge::Key::RedPass { change, key } => {
            writer.tag(RED_PASS).u64(*change).bytes(key);
        }
        forge::Key::RedNumber => {
            writer.tag(RED_NUMBER);
        }
        forge::Key::PersonLink { forge, person } => {
            if *person == 0 {
                return None;
            }
            writer.tag(PERSON_LINK).u64(u64::from(*forge)).u64(*person);
        }
        forge::Key::WaitingFile { task, number } => {
            writer.tag(WAITING_FILE).u64(*task).u64(*number);
        }
        forge::Key::WaitingPiece { task, number, index } => {
            writer.tag(WAITING_PIECE).u64(*task).u64(*number).u64(u64::from(*index));
        }
        forge::Key::HandedFile { task, number } => {
            writer.tag(HANDED_FILE).u64(*task).u64(*number);
        }
        forge::Key::HandedPiece { task, number, index } => {
            writer.tag(HANDED_PIECE).u64(*task).u64(*number).u64(u64::from(*index));
        }
        forge::Key::ForgeNumber => {
            writer.tag(FORGE_NUMBER);
        }
        forge::Key::Playground => {
            writer.tag(PLAYGROUND);
        }
        forge::Key::Landing(task) => {
            writer.tag(23).u64(*task);
        }
        forge::Key::Receipt(key) => {
            writer.tag(24).u64(u64::from(key.project));
            write_repository(&mut writer, key.repository);
            match &key.check {
                forge::Check::Gate(name) => {
                    writer.tag(0).bytes(name);
                }
                forge::Check::Tier(name) => {
                    writer.tag(1).bytes(name);
                }
            }
            writer.bytes(&key.key);
        }
        forge::Key::Call(call) => {
            writer
                .tag(0)
                .u64(call.task)
                .u64(call.attempt)
                .u64(u64::from(call.completion))
                .u64(u64::from(call.position));
        }
        forge::Key::ProposedEffect(number) => {
            writer.tag(1).u64(*number);
        }
        forge::Key::Repository(repository) => {
            writer.tag(2);
            write_repository(&mut writer, *repository);
        }
        forge::Key::Hold(name) => {
            writer.tag(3);
            write_name(&mut writer, name);
        }
        forge::Key::Copy(task) => {
            writer.tag(COPY).u64(*task);
        }
        forge::Key::LimitHold(task) => {
            writer.tag(LIMIT_HOLD).u64(*task);
        }
        forge::Key::Names(task) => {
            writer.tag(4).u64(*task);
        }
        forge::Key::Subscription { task, topic } => {
            writer.tag(5).u64(*task);
            write_topic(&mut writer, topic);
        }
        forge::Key::Writes(name) => {
            let forge::What::Branch(_) = &name.what else { return None };
            writer.tag(WRITES);
            write_name(&mut writer, name);
        }
        forge::Key::BranchHead(name) => {
            writer.tag(6);
            write_name(&mut writer, name);
        }
        forge::Key::PullState(name) => {
            writer.tag(7);
            write_name(&mut writer, name);
        }
        forge::Key::Ci { repository, head } => {
            writer.tag(8);
            write_repository(&mut writer, *repository);
            writer.bytes(head);
        }
        forge::Key::Landed(commit) => {
            writer.tag(9).bytes(commit);
        }
        forge::Key::Entry(number) => {
            writer.tag(10).u64(*number);
        }
        forge::Key::Client(key) => {
            writer.tag(11);
            write_client(&mut writer, key);
        }
        forge::Key::Closer(task) => {
            writer.tag(CLOSER).u64(*task);
        }
        forge::Key::Change(task) => {
            writer.tag(12).u64(*task);
        }
        forge::Key::ChangeCold(task) => {
            writer.tag(CHANGE_COLD).u64(*task);
        }
        forge::Key::ChangeHot(task) => {
            writer.tag(CHANGE_HOT).u64(*task);
        }
        forge::Key::Issue(goal) => {
            writer.tag(13).u64(*goal);
        }
        forge::Key::Release(task) => {
            writer.tag(14).u64(*task);
        }
        forge::Key::Application(token) => {
            writer.tag(15).u64(*token);
        }
        forge::Key::Making(key) => {
            writer.tag(MAKING).u64(u64::from(key.forge)).bytes(&key.org).bytes(&key.name);
        }
        forge::Key::PersonBrief { party, project } => {
            writer.tag(PERSON_BRIEF).u64(*party).u64(u64::from(*project));
        }
        forge::Key::Escalation { task } => {
            writer.tag(ESCALATION).u64(*task);
        }
        forge::Key::KeptDocuments { work } => {
            writer.tag(KEPT_DOCUMENTS).u64(*work);
        }
        forge::Key::Documents { work } => {
            writer.tag(DOCUMENTS).u64(*work);
        }
        forge::Key::PendingDocumentsChange { work, order } => {
            writer.tag(PENDING_DOCUMENTS_CHANGE).u64(*work).u64(*order);
        }
        forge::Key::PendingOfferDocuments { name, order } => {
            let forge::What::Branch(_) = &name.what else { return None };
            writer.tag(PENDING_OFFER_DOCUMENTS);
            write_name(&mut writer, name);
            writer.u64(*order);
        }
        forge::Key::RepositoryRevision { forge, repository } => {
            writer.tag(REPOSITORY_REVISION).u64(u64::from(*forge)).u64(u64::from(*repository));
        }
        forge::Key::DotTemperRevision { project } => {
            writer.tag(DOT_TEMPER_REVISION).u64(u64::from(*project));
        }
        forge::Key::ProjectFacts { project } => {
            writer.tag(PROJECT_FACTS).u64(u64::from(*project));
        }
        forge::Key::Device { party, number } => {
            writer.tag(DEVICE).u64(*party).u64(u64::from(*number));
        }
        forge::Key::LandedDraft { repository, path } => {
            writer.tag(LANDED_DRAFT).u64(u64::from(repository.forge)).u64(u64::from(repository.repository)).bytes(path);
        }
        forge::Key::Dial { party, project } => {
            writer.tag(DIAL).u64(*party).u64(u64::from(*project));
        }
        forge::Key::Finding { project, number } => {
            writer.tag(FINDING).u64(u64::from(*project)).u64(u64::from(*number));
        }
        forge::Key::Decided { project, number } => {
            writer.tag(DECIDED).u64(u64::from(*project)).u64(u64::from(*number));
        }
        forge::Key::Looked { party, project } => {
            writer.tag(LOOKED).u64(*party).u64(u64::from(*project));
        }
        forge::Key::Dismissed { party, what } => {
            writer.tag(DISMISSED).u64(*party);
            match what {
                forge::PersonFact::KeepAsking { project, subject, at } => {
                    writer.tag(2).u64(u64::from(*project));
                    match subject {
                        temper_protocol_reaches::Subject::Kind(kind) => {
                            writer.tag(0);
                            for (number, candidate) in temper_protocol_reaches::Kind::ALL.iter().enumerate() {
                                if candidate == kind {
                                    writer.u64(u64::try_from(number).expect("kind number fits"));
                                    break;
                                }
                            }
                        }
                        temper_protocol_reaches::Subject::Set(number) => {
                            writer.tag(1).u64(u64::from(*number));
                        }
                    }
                    writer.u64(*at);
                }
                forge::PersonFact::ToBegin { project } => {
                    writer.tag(0).u64(u64::from(*project));
                }
                forge::PersonFact::GoalFrom { project, chat, goal, at } => {
                    writer.tag(1).u64(u64::from(*project)).u64(*chat).u64(*goal).u64(*at);
                }
                forge::PersonFact::Ways { project } => {
                    writer.tag(3).u64(u64::from(*project));
                }
            }
        }
        forge::Key::Binding(address) => {
            if address.len() > 254 {
                return None;
            }
            writer.tag(BINDING).bytes(address);
        }
        forge::Key::Flight { task, entry } => {
            writer.tag(FLIGHT).u64(*task).u64(*entry);
        }
        forge::Key::Writer(forge) => {
            writer.tag(16).u64(u64::from(*forge));
        }
    }
    writer.finish()
}

/// Decode a whole key, refusing unknown tags, widths, bounds and trailing bytes.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one exhaustive decoding map for durable family keys")]
pub fn decode(bytes: &[u8], limits: &forge::Limits) -> Option<forge::Key> {
    let mut reader = KeyReader::new(bytes);
    let key = match reader.tag()? {
        FOLLOW => forge::Key::Follow {
            project: u32::try_from(reader.u64()?).ok()?,
            follow: u32::try_from(reader.u64()?).ok()?,
        },
        FORGE => forge::Key::Forge(u16::try_from(reader.u64()?).ok()?),
        FORGE_NUMBER => forge::Key::ForgeNumber,
        PERSON_LINK => {
            let forge = u16::try_from(reader.u64()?).ok()?;
            let person = reader.u64()?;
            if person == 0 {
                return None;
            }
            forge::Key::PersonLink { forge, person }
        }
        WAITING_FILE => forge::Key::WaitingFile { task: reader.u64()?, number: reader.u64()? },
        WAITING_PIECE => forge::Key::WaitingPiece {
            task: reader.u64()?,
            number: reader.u64()?,
            index: u32::try_from(reader.u64()?).ok()?,
        },
        HANDED_FILE => forge::Key::HandedFile { task: reader.u64()?, number: reader.u64()? },
        HANDED_PIECE => forge::Key::HandedPiece {
            task: reader.u64()?,
            number: reader.u64()?,
            index: u32::try_from(reader.u64()?).ok()?,
        },
        PLAYGROUND => forge::Key::Playground,
        0 => forge::Key::Call(forge::NamedCall {
            task: reader.u64()?,
            attempt: reader.u64()?,
            completion: u32::try_from(reader.u64()?).ok()?,
            position: u32::try_from(reader.u64()?).ok()?,
        }),
        1 => forge::Key::ProposedEffect(reader.u64()?),
        2 => forge::Key::Repository(read_repository(&mut reader)?),
        3 => forge::Key::Hold(read_name(&mut reader, limits)?),
        4 => forge::Key::Names(reader.u64()?),
        5 => forge::Key::Subscription { task: reader.u64()?, topic: read_topic(&mut reader, limits)? },
        6 => forge::Key::BranchHead(read_name(&mut reader, limits)?),
        WRITES => {
            let name = read_name(&mut reader, limits)?;
            let forge::What::Branch(_) = &name.what else { return None };
            forge::Key::Writes(name)
        }
        7 => forge::Key::PullState(read_name(&mut reader, limits)?),
        8 => forge::Key::Ci { repository: read_repository(&mut reader)?, head: read_commit(&mut reader)? },
        9 => forge::Key::Landed(read_commit(&mut reader)?),
        10 => forge::Key::Entry(reader.u64()?),
        11 => forge::Key::Client(read_client(&mut reader, limits)?),
        CLOSER => forge::Key::Closer(reader.u64()?),
        12 => forge::Key::Change(reader.u64()?),
        CHANGE_COLD => forge::Key::ChangeCold(reader.u64()?),
        CHANGE_HOT => forge::Key::ChangeHot(reader.u64()?),
        13 => forge::Key::Issue(reader.u64()?),
        14 => forge::Key::Release(reader.u64()?),
        15 => forge::Key::Application(reader.u64()?),
        16 => forge::Key::Writer(u16::try_from(reader.u64()?).ok()?),
        TIER => {
            let repository = read_repository(&mut reader)?;
            let tier = reader.bytes()?;
            if tier.is_empty() || tier.len() > forge::CHECK_NAME_BYTES {
                return None;
            }
            for byte in &tier {
                if !byte.is_ascii_alphanumeric() && *byte != b'-' && *byte != b'_' {
                    return None;
                }
            }
            forge::Key::Tier { repository, tier }
        }
        MILESTONE => forge::Key::Milestone(reader.u64()?),
        LIMIT_HOLD => forge::Key::LimitHold(reader.u64()?),
        COPY => forge::Key::Copy(reader.u64()?),
        LANDING_LOG => forge::Key::LandingLog { repository: read_repository(&mut reader)? },
        VERIFICATION => {
            forge::Key::Verification { repository: read_repository(&mut reader)?, commit: read_commit(&mut reader)? }
        }
        SETTING => {
            let kind = u32::try_from(reader.u64()?).ok()?;
            forge::settings::Kind::of(kind)?;
            let scope = u32::try_from(reader.u64()?).ok()?;
            let number = u32::try_from(reader.u64()?).ok()?;
            let slot = match reader.tag()? {
                0 => forge::settings::SettingSlot::Default,
                1 => forge::settings::SettingSlot::Change,
                2 => forge::settings::SettingSlot::Proposal(reader.u64()?),
                3 => forge::settings::SettingSlot::Replaced(reader.u64()?),
                _ => return None,
            };
            forge::Key::Setting(forge::settings::SettingKey { kind, scope, number, slot })
        }
        FLIGHT => forge::Key::Flight { task: reader.u64()?, entry: reader.u64()? },
        MAKING => forge::Key::Making(forge::MakingKey {
            forge: u16::try_from(reader.u64()?).ok()?,
            org: read_branch(&mut reader, limits)?,
            name: read_branch(&mut reader, limits)?,
        }),
        PERSON_BRIEF => forge::Key::PersonBrief { party: reader.u64()?, project: u32::try_from(reader.u64()?).ok()? },
        KEPT_DOCUMENTS => forge::Key::KeptDocuments { work: reader.u64()? },
        DOCUMENTS => forge::Key::Documents { work: reader.u64()? },
        PENDING_DOCUMENTS_CHANGE => forge::Key::PendingDocumentsChange { work: reader.u64()?, order: reader.u64()? },
        PENDING_OFFER_DOCUMENTS => {
            let name = read_name(&mut reader, limits)?;
            let forge::What::Branch(_) = &name.what else { return None };
            forge::Key::PendingOfferDocuments { name, order: reader.u64()? }
        }
        ESCALATION => forge::Key::Escalation { task: reader.u64()? },
        REPOSITORY_REVISION => forge::Key::RepositoryRevision {
            forge: u16::try_from(reader.u64()?).ok()?,
            repository: u32::try_from(reader.u64()?).ok()?,
        },
        DOT_TEMPER_REVISION => forge::Key::DotTemperRevision { project: u32::try_from(reader.u64()?).ok()? },
        PROJECT_FACTS => forge::Key::ProjectFacts { project: u32::try_from(reader.u64()?).ok()? },
        HISTORY_PROJECT => forge::Key::HistoryProject { project: u32::try_from(reader.u64()?).ok()? },
        HISTORY_EVENT => {
            forge::Key::HistoryEvent { project: u32::try_from(reader.u64()?).ok()?, number: reader.u64()? }
        }
        HISTORY_CHANGE => forge::Key::HistoryChange {
            project: u32::try_from(reader.u64()?).ok()?,
            change: reader.u64()?,
            number: reader.u64()?,
        },
        HISTORY_LANDING => forge::Key::HistoryLanding {
            project: u32::try_from(reader.u64()?).ok()?,
            landing: reader.u64()?,
            number: reader.u64()?,
        },
        HISTORY_LAST => forge::Key::HistoryLast {
            project: u32::try_from(reader.u64()?).ok()?,
            number: reader.u64()?,
            change: reader.u64()?,
        },
        HISTORY_WALL => forge::Key::HistoryWall {
            project: u32::try_from(reader.u64()?).ok()?,
            change: reader.u64()?,
            wall_order: reader.u64()?,
            number: reader.u64()?,
        },
        DEVICE => forge::Key::Device { party: reader.u64()?, number: u32::try_from(reader.u64()?).ok()? },
        LANDED_DRAFT => {
            let repository = read_repository(&mut reader)?;
            let path = reader.bytes()?;
            if !forge::draft_path(&path) {
                return None;
            }
            forge::Key::LandedDraft { repository, path }
        }
        RED => {
            let goal = reader.u64()?;
            let key = reader.bytes()?;
            if !forge::reds::key_fits(&key, limits.red_key_bytes) {
                return None;
            }
            forge::Key::Red { goal, key }
        }
        RED_PASS => {
            let change = reader.u64()?;
            let key = reader.bytes()?;
            if !forge::reds::key_fits(&key, limits.red_key_bytes) {
                return None;
            }
            forge::Key::RedPass { change, key }
        }
        RED_NUMBER => forge::Key::RedNumber,
        DIAL => forge::Key::Dial { party: reader.u64()?, project: u32::try_from(reader.u64()?).ok()? },
        FINDING => forge::Key::Finding {
            project: u32::try_from(reader.u64()?).ok()?,
            number: u32::try_from(reader.u64()?).ok()?,
        },
        DECIDED => forge::Key::Decided {
            project: u32::try_from(reader.u64()?).ok()?,
            number: u32::try_from(reader.u64()?).ok()?,
        },
        LOOKED => forge::Key::Looked { party: reader.u64()?, project: u32::try_from(reader.u64()?).ok()? },
        DISMISSED => {
            let party = reader.u64()?;
            let what = match reader.tag()? {
                0 => forge::PersonFact::ToBegin { project: u32::try_from(reader.u64()?).ok()? },
                1 => forge::PersonFact::GoalFrom {
                    project: u32::try_from(reader.u64()?).ok()?,
                    chat: reader.u64()?,
                    goal: reader.u64()?,
                    at: reader.u64()?,
                },
                2 => forge::PersonFact::KeepAsking {
                    project: u32::try_from(reader.u64()?).ok()?,
                    subject: match reader.tag()? {
                        0 => temper_protocol_reaches::Subject::Kind(
                            *temper_protocol_reaches::Kind::ALL.get(usize::try_from(reader.u64()?).ok()?)?,
                        ),
                        1 => temper_protocol_reaches::Subject::Set(u8::try_from(reader.u64()?).ok()?),
                        _ => return None,
                    },
                    at: reader.u64()?,
                },
                3 => forge::PersonFact::Ways { project: u32::try_from(reader.u64()?).ok()? },
                _ => return None,
            };
            forge::Key::Dismissed { party, what }
        }
        BINDING => {
            let address = reader.bytes()?;
            if address.len() > 254 {
                return None;
            }
            forge::Key::Binding(address)
        }
        23 => forge::Key::Landing(reader.u64()?),
        24 => {
            let project = u32::try_from(reader.u64()?).ok()?;
            let repository = read_repository(&mut reader)?;
            let tag = reader.tag()?;
            let name = reader.bytes()?;
            if name.len() > 32 {
                return None;
            }
            let check = match tag {
                0 => forge::Check::Gate(name),
                1 => forge::Check::Tier(name),
                _ => return None,
            };
            forge::Key::Receipt(forge::ReceiptKey { project, repository, check, key: read_commit(&mut reader)? })
        }
        _ => return None,
    };
    if !reader.is_empty() {
        return None;
    }
    Some(key)
}

fn write_repository(writer: &mut KeyWriter, repository: skein_forge::api::Repository) {
    writer.u64(u64::from(repository.forge)).u64(u64::from(repository.repository));
}
fn read_repository(reader: &mut KeyReader<'_>) -> Option<skein_forge::api::Repository> {
    Some(skein_forge::api::Repository {
        forge: u16::try_from(reader.u64()?).ok()?,
        repository: u32::try_from(reader.u64()?).ok()?,
    })
}
fn read_commit(reader: &mut KeyReader<'_>) -> Option<skein_forge::api::Commit> {
    reader.bytes()?.as_ref().try_into().ok()
}
fn read_branch(reader: &mut KeyReader<'_>, limits: &forge::Limits) -> Option<Box<[u8]>> {
    let branch = reader.bytes()?;
    if branch.len() > usize::try_from(limits.name_bytes).ok()? {
        return None;
    }
    Some(branch)
}
fn write_topic(writer: &mut KeyWriter, topic: &forge::Topic) {
    match topic {
        forge::Topic::Documents { goal } => {
            writer.tag(6).u64(*goal);
        }
        forge::Topic::Copy { holder } => {
            writer.tag(5).u64(*holder);
        }
        forge::Topic::Findings { project } => {
            writer.tag(4).u64(u64::from(*project));
        }
        forge::Topic::Landings { repository, branch } => {
            writer.tag(0);
            write_repository(writer, *repository);
            writer.bytes(branch);
        }
        forge::Topic::Ci { repository, head } => {
            writer.tag(1);
            write_repository(writer, *repository);
            writer.bytes(head);
        }
        forge::Topic::Pull { repository, number } => {
            writer.tag(2);
            write_repository(writer, *repository);
            writer.u64(*number);
        }
        forge::Topic::Participation { repository, number } => {
            writer.tag(3);
            write_repository(writer, *repository);
            writer.u64(*number);
        }
    }
}
fn read_topic(reader: &mut KeyReader<'_>, limits: &forge::Limits) -> Option<forge::Topic> {
    let tag = reader.tag()?;
    if tag == 6 {
        return Some(forge::Topic::Documents { goal: reader.u64()? });
    }
    if tag == 5 {
        return Some(forge::Topic::Copy { holder: reader.u64()? });
    }
    if tag == 4 {
        return Some(forge::Topic::Findings { project: u32::try_from(reader.u64()?).ok()? });
    }
    let repository = read_repository(reader)?;
    match tag {
        0 => Some(forge::Topic::Landings { repository, branch: read_branch(reader, limits)? }),
        1 => Some(forge::Topic::Ci { repository, head: read_commit(reader)? }),
        2 => Some(forge::Topic::Pull { repository, number: reader.u64()? }),
        3 => Some(forge::Topic::Participation { repository, number: reader.u64()? }),
        _ => None,
    }
}
fn write_client(writer: &mut KeyWriter, key: &skein_forge_client::Key) {
    match key {
        skein_forge_client::Key::Writer(_) => unreachable!("the connector keeps the client's writer as Stored::Writer"),
        skein_forge_client::Key::Live(resource) => {
            writer.tag(0);
            write_repository(writer, resource.repository);
            match &resource.what {
                skein_forge_client::What::Repository => {
                    writer.tag(0);
                }
                skein_forge_client::What::Branch(branch) => {
                    writer.tag(1).bytes(branch);
                }
                skein_forge_client::What::Pull(number) => {
                    writer.tag(2).u64(*number);
                }
                skein_forge_client::What::Issue(number) => {
                    writer.tag(3).u64(*number);
                }
            }
        }
        skein_forge_client::Key::Repository(repository) => {
            writer.tag(1);
            write_repository(writer, *repository);
        }
    }
}
fn read_client(reader: &mut KeyReader<'_>, limits: &forge::Limits) -> Option<skein_forge_client::Key> {
    match reader.tag()? {
        0 => {
            let repository = read_repository(reader)?;
            let what = match reader.tag()? {
                0 => skein_forge_client::What::Repository,
                1 => skein_forge_client::What::Branch(read_branch(reader, limits)?),
                2 => skein_forge_client::What::Pull(reader.u64()?),
                3 => skein_forge_client::What::Issue(reader.u64()?),
                _ => return None,
            };
            Some(skein_forge_client::Key::Live(skein_forge_client::Resource { repository, what }))
        }
        1 => Some(skein_forge_client::Key::Repository(read_repository(reader)?)),
        _ => None,
    }
}

/// Decode a Flight key alone, before startup has any application limits.
#[must_use]
pub fn flight(bytes: &[u8]) -> Option<(u64, u64)> {
    let mut reader = KeyReader::new(bytes);
    if reader.tag()? != FLIGHT {
        return None;
    }
    let task = reader.u64()?;
    let entry = reader.u64()?;
    if !reader.is_empty() {
        return None;
    }
    Some((task, entry))
}
