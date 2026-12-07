//! Temper's setting names, family reads and values (temper/docs/design/client/ctl/README.md, 4, and temper/docs/design/client/ctl/tools-reads.md, 1).
use crate::jig::{
    call::{Call, Project, Value, number, value},
    render::Text,
    rows,
    runner::application::{Answer, Query},
};
use alloc::collections::BTreeSet;
use jig_client::{Family, Readable, Readout, contract as c};
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};
pub(crate) fn resolve_project(call: &mut Call, me: Option<&c::Me>) -> bool {
    if call.tool != rows::SETTING_AT || call.form != 2 && call.form != 4 && call.form != 7 {
        return true;
    }
    let at = if call.form == 4 { 1 } else { 2 };
    let project = match value(call, at) {
        Some(Value::Project(Project::Number(number))) => Some(*number),
        Some(Value::Project(Project::Name(name))) => {
            let mut found = None;
            if let Some(me) = me {
                for project in &me.projects {
                    if project.name.bytes() == name.as_ref() {
                        found = Some(project.project);
                        break;
                    }
                }
            }
            found
        }
        Some(_) => unreachable!("project form"),
        None => return true,
    };
    let Some(project) = project else { return false };
    *call.values.get_mut(at).expect("setting project argument") =
        Some(crate::jig::call::Values::One(Value::Project(Project::Number(project))));
    true
}
pub(crate) fn setting_query(kind: u32, scope: u32, number: u32) -> w::Read {
    w::Read::Setting(w::SettingRead { kind, scope, number })
}
pub(crate) fn read(query: Query) -> Readable {
    let query = match query {
        Query::Setting(c::Setting::Application { kind, scope, number }) => setting_query(kind, scope, number),
        Query::RevisionSetting { setting: c::Setting::Application { kind, scope, number }, revision } => {
            w::Read::RevisionSetting(w::RevisionSettingRead { kind, scope, number, revision })
        }
        Query::Setting(_) | Query::RevisionSetting { .. } => unreachable!("application setting"),
        Query::ProposalItems { key } => w::Read::ProposalItems(w::ProposalItemsRead { key }),
    };
    let record = w::Reading { read: query };
    Readable::Family {
        scope: c::Scope::Deployment,
        window: c::Window { rows: 1, after: None },
        record: Family {
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            bytes: record.encode(&w::CEILINGS).expect("fixed read"),
        },
    }
}
fn bytes(page: &Readout) -> Option<&[u8]> {
    match page {
        Readout::Family { family: wire::FORGE, record: Some(bytes) } => Some(bytes),
        Readout::Limit | Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => None,
    }
}
fn valid(kind: u32, bytes: &[u8]) -> bool {
    let mut reader = Reader::new(bytes);
    let decoded = match kind {
        1 | 2 => w::LandingRule::decode(&w::CEILINGS, &mut reader).is_ok(),
        4 => w::ProjectLanding::decode(&w::CEILINGS, &mut reader).is_ok(),
        5 => {
            let mut check =
                skein_json::writer::Encoder::measure(&skein_json::writer::Limits { depth: 32, length: u32::MAX });
            return settings_form::render::application_value(5, bytes, &mut check);
        }
        3 => w::ForgeCharter::decode(&w::CEILINGS, &mut reader).is_ok(),
        13 => w::Dependency::decode(&w::CEILINGS, &mut reader).is_ok(),
        12 => w::Follow::decode(&w::CEILINGS, &mut reader).is_ok(),
        11 => w::TemplateGoal::decode(&w::CEILINGS, &mut reader).is_ok(),
        6 => w::ProjectQuestions::decode(&w::CEILINGS, &mut reader).is_ok(),
        9 => w::CharterWords::decode(&w::CEILINGS, &mut reader).is_ok(),
        14 => w::ProjectAreas::decode(&w::CEILINGS, &mut reader).is_ok(),
        15 => w::ProjectTriager::decode(&w::CEILINGS, &mut reader).is_ok(),
        21 => w::AgentFigures::decode(&w::CEILINGS, &mut reader).is_ok(),
        22 => w::LimitOverrides::decode(&w::CEILINGS, &mut reader).is_ok(),
        20 => w::Welcome::decode(&w::CEILINGS, &mut reader).is_ok(),
        _ => false,
    };
    decoded && reader.is_empty()
}
fn setting(page: &Readout, kind: u32) -> Result<Option<c::SettingValue>, ()> {
    let record = setting_answer(page).ok_or(())?;
    match record.value {
        Some(bytes) if valid(kind, &bytes) => Ok(Some(c::SettingValue::Application(bytes))),
        Some(_) => Err(()),
        None => Ok(stock(kind)),
    }
}
fn setting_answer(page: &Readout) -> Option<w::SettingAnswer> {
    wire::decode_setting_answer(bytes(page)?, &w::CEILINGS)
}

pub(crate) fn notice_text(setting: c::Setting, me: Option<&c::Me>, page: &Readout, out: &mut Text) {
    let c::Setting::Application { kind: 4 | 5 | 14, scope, .. } = setting else { return };
    let Some(answer) = setting_answer(page) else { return };
    let Some(refusal) = &answer.stock else { return };
    let number = skein_lib::Decimal::of(u64::from(scope));
    let name = project_name(scope, me).unwrap_or(number.as_bytes());
    out.put(name);
    out.put(b"'s .temper/ at ");
    out.put(refusal_commit(refusal));
    out.put(b" isn't read: ");
    out.put(&refusal.words);
    out.put(b"; ");
    out.put(name);
    out.put(b" runs by temper's stock until a landing fixes it.\n");
}

fn project_name(scope: u32, me: Option<&c::Me>) -> Option<&[u8]> {
    for project in &me?.projects {
        if project.project == scope {
            return Some(project.name.bytes());
        }
    }
    None
}

pub(crate) fn details_text(kind: u32, page: &Readout, out: &mut Text) {
    if kind != 4 && kind != 5 && kind != 14 {
        return;
    }
    let Some(answer) = setting_answer(page) else { return };
    if kind == 14 {
        if let Some(held) = &answer.areas_from {
            areas_text(held, answer.value.as_deref(), out);
        }
        return;
    }
    for row in &answer.files {
        out.put(b"repository ");
        out.put(&row.name);
        out.put(b": gates and tiers from ");
        if let Some(taken) = &row.taken {
            out.put(b".temper/ci.toml at ");
            revision_text(taken, out);
            out.put(b"; its entry here is ignored\n");
        } else {
            out.put(b"its settings\n");
        }
        if let Some(not_taken) = &row.not_taken {
            out.put(b"  .temper/ci.toml at ");
            out.put(refusal_commit(not_taken));
            out.put(b" isn't taken at this start: ");
            out.put(&not_taken.words);
            out.put(b"\n");
        } else {
            match &row.stored {
                w::FileState::Held(stored) if Some(stored) != row.taken.as_ref() => {
                    out.put(b"  .temper/ci.toml at ");
                    revision_text(stored, out);
                    out.put(b", waits for the next start\n");
                }
                w::FileState::Absent(stored) if row.taken.is_some() => {
                    out.put(b"  its file was removed at ");
                    revision_text(stored, out);
                    out.put(b"; its settings take over at the next start\n");
                }
                w::FileState::Unread | w::FileState::Held(_) | w::FileState::Absent(_) => {}
            }
        }
        if let Some(refused) = &row.refused {
            out.put(b"  a read at ");
            out.put(refusal_commit(refused));
            out.put(b" was refused: ");
            out.put(&refused.words);
            out.put(b"\n");
        }
        if kind == 4 && row.taken.is_some() {
            out.put(b"gate_retries, gate_timeout_ms and tier_retries: ");
            out.put(&row.name);
            out.put(b"'s .temper/ci.toml sets them for its own gates and tiers where it names them\n");
        }
    }
    if kind == 4
        && let Some(held) = &answer.combine_from
    {
        out.put(b"combine: ");
        out.put(&held.home);
        out.put(b"'s .temper/ways.toml at ");
        revision_text(&held.revision, out);
        out.put(b", sets it, main ");
        out.put(combine_word(&held.main));
        out.put(b" and other ");
        out.put(combine_word(&held.other));
        out.put(b"; its value here is ignored\n");
    }
}

fn areas_text(held: &w::HeldAreas, stored: Option<&[u8]>, out: &mut Text) {
    out.put(b"areas from ");
    out.put(&held.home);
    out.put(b"'s .temper/areas.toml at ");
    revision_text(&held.revision, out);
    out.put(b": ");
    for (at, name) in held.names.iter().enumerate() {
        if at != 0 {
            out.put(b", ");
        }
        out.put(name);
    }
    out.put(b"; names and words here are ignored, and each entry sets the owner of the file's area of its name\n");
    if let Some(bytes) = stored {
        let mut reader = Reader::new(bytes);
        if let Ok(value) = w::ProjectAreas::decode(&w::CEILINGS, &mut reader)
            && reader.is_empty()
        {
            for row in &value.areas {
                if !held.names.as_slice().contains(&row.name) {
                    out.put(b"area ");
                    out.put(&row.name);
                    out.put(b" is not in .temper/areas.toml: its owner owns nothing\n");
                }
            }
        }
    }
}

fn combine_word(method: &w::SettingsCombine) -> &'static [u8] {
    match method {
        w::SettingsCombine::Merge => b"merge",
        w::SettingsCombine::Squash => b"squash",
    }
}

pub(crate) fn short_commit(commit: &[u8]) -> &[u8] {
    commit.get(..commit.len().min(12)).expect("bounded commit prefix")
}

fn refusal_commit(refusal: &w::FileRefusal) -> &[u8] {
    match &refusal.commit {
        Some(commit) => short_commit(commit),
        None => b"an unknown commit",
    }
}

fn revision_text(revision: &w::FileRevision, out: &mut Text) {
    out.put(short_commit(&revision.commit));
    out.put(b", revision ");
    out.number(revision.number);
}

pub(crate) fn details_json(kind: u32, page: &Readout, out: &mut skein_json::writer::Encoder) {
    if kind != 4 && kind != 5 && kind != 14 {
        return;
    }
    let Some(answer) = setting_answer(page) else { return };
    if let Some(stock) = &answer.stock {
        out.key(b"stock");
        refusal_json(stock, out);
    }
    if kind == 14 {
        if let Some(held) = &answer.areas_from {
            areas_json(held, out);
        }
        return;
    }
    out.key(b"files");
    out.array_start();
    for row in &answer.files {
        out.object_start();
        out.key(b"forge");
        out.unsigned(u64::from(row.forge));
        out.key(b"repository");
        out.unsigned(u64::from(row.repository));
        out.key(b"name");
        out.string(&row.name);
        out.key(b"stored");
        out.object_start();
        out.key(b"state");
        match &row.stored {
            w::FileState::Unread => out.string(b"unread"),
            w::FileState::Absent(revision) => {
                out.string(b"absent");
                revision_json(revision, out);
            }
            w::FileState::Held(revision) => {
                out.string(b"held");
                revision_json(revision, out);
            }
        }
        out.object_end();
        out.key(b"taken");
        if let Some(taken) = &row.taken {
            out.object_start();
            revision_json(taken, out);
            out.object_end();
        } else {
            out.null();
        }
        out.key(b"refused");
        if let Some(refused) = &row.refused {
            refusal_json(refused, out);
        } else {
            out.null();
        }
        if let Some(not_taken) = &row.not_taken {
            out.key(b"not_taken");
            refusal_json(not_taken, out);
        }
        out.object_end();
    }
    out.array_end();
    if kind == 4
        && let Some(held) = &answer.combine_from
    {
        out.key(b"combine_from");
        out.object_start();
        out.key(b"home");
        out.string(&held.home);
        out.key(b"revision");
        out.object_start();
        revision_json(&held.revision, out);
        out.object_end();
        out.key(b"main");
        out.string(combine_word(&held.main));
        out.key(b"other");
        out.string(combine_word(&held.other));
        out.object_end();
    }
}

fn refusal_json(refusal: &w::FileRefusal, out: &mut skein_json::writer::Encoder) {
    out.object_start();
    out.key(b"commit");
    match &refusal.commit {
        Some(commit) => out.string(commit),
        None => out.null(),
    }
    out.key(b"words");
    out.string(&refusal.words);
    out.object_end();
}

fn areas_json(held: &w::HeldAreas, out: &mut skein_json::writer::Encoder) {
    out.key(b"areas_from");
    out.object_start();
    out.key(b"home");
    out.string(&held.home);
    out.key(b"revision");
    out.object_start();
    revision_json(&held.revision, out);
    out.object_end();
    out.key(b"names");
    out.array_start();
    for name in &held.names {
        out.string(name);
    }
    out.array_end();
    out.object_end();
}

pub(crate) fn revision_json(revision: &w::FileRevision, out: &mut skein_json::writer::Encoder) {
    out.key(b"number");
    out.unsigned(revision.number);
    out.key(b"commit");
    out.string(&revision.commit);
}

fn stock(kind: u32) -> Option<c::SettingValue> {
    let bytes = match kind {
        6 => {
            let value = w::ProjectQuestions { route: w::QuestionsRoute::None };
            value.encode(&w::CEILINGS).expect("stock setting within ceilings")
        }
        _ => return None,
    };
    Some(c::SettingValue::Application(bytes))
}
fn proposal_items(page: &Readout) -> Option<w::ProposalItemsAnswer> {
    let record = wire::decode_proposal_items_answer(bytes(page)?, &w::CEILINGS)?;
    let mut keys = BTreeSet::new();
    for item in &record.items {
        if !keys.insert((item.kind, item.scope, item.number)) {
            return None;
        }
        if let w::SettingEdit::Set(set) = &item.edit
            && !valid(item.kind, &set.value)
        {
            return None;
        }
    }
    Some(record)
}
pub(crate) fn decode(query: Query, page: &Readout) -> Option<Answer> {
    match query {
        Query::Setting(c::Setting::Application { kind, .. })
        | Query::RevisionSetting { setting: c::Setting::Application { kind, .. }, .. } => match setting(page, kind) {
            Ok(value) => Some(Answer::Setting(value)),
            Err(()) => None,
        },
        Query::Setting(_) | Query::RevisionSetting { .. } => unreachable!("application setting"),
        Query::ProposalItems { .. } => {
            let record = proposal_items(page)?;
            let mut items = List::with_capacity(record.items.len());
            for item in record.items.into_boxed() {
                let edit = crate::generated::client_wire::setting_edit_to_domain(item.edit);
                items
                    .push(c::SettingItem {
                        setting: c::Setting::Application { kind: item.kind, scope: item.scope, number: item.number },
                        edit,
                    })
                    .expect("one decoded item");
            }
            Some(Answer::ProposalItems(items))
        }
    }
}
pub(crate) fn setting_value_to_domain(record: w::SettingValue) -> c::SettingSet {
    c::SettingSet { value: c::SettingValue::Application(record.value) }
}

pub(crate) fn name_kind(call: &Call) -> Option<crate::jig::names::Kind> {
    match call.form {
        5 => Some(crate::jig::names::Kind::Charter),
        6 => Some(crate::jig::names::Kind::Template),
        _ => None,
    }
}

pub(crate) fn selector(call: &Call) -> Option<c::Setting> {
    if call.form == 11 {
        return Some(c::Setting::Limits);
    }
    if call.form == 12 {
        return Some(c::Setting::Application { kind: 22, scope: 0, number: 1 });
    }
    if call.form == 9 || call.form == 10 {
        return Some(c::Setting::Application { kind: if call.form == 9 { 21 } else { 20 }, scope: 0, number: 1 });
    }
    if call.form == 4 {
        let Some(Value::Project(Project::Number(project))) = value(call, 1) else { unreachable!("resolved project") };
        let Some(Value::Word(kind)) = value(call, 0) else { unreachable!("setting kind") };
        return Some(c::Setting::Application {
            kind: match *kind {
                0 => 6,
                1 => 14,
                2 => 15,
                3 => 4,
                4 => 5,
                _ => unreachable!("project setting kind"),
            },
            scope: *project,
            number: 1,
        });
    }
    if call.form == 2 || call.form == 3 || call.form == 5 || call.form == 6 || call.form == 7 || call.form == 8 {
        let scope = if call.form == 3 || call.form == 5 || call.form == 6 {
            0
        } else {
            match value(call, 2) {
                Some(Value::Project(Project::Number(project))) => *project,
                Some(_) => unreachable!("resolved project"),
                None => 0,
            }
        };
        return Some(c::Setting::Application {
            kind: if call.form == 8 {
                13
            } else if call.form == 7 {
                12
            } else if call.form == 6 {
                11
            } else if call.form == 5 {
                9
            } else if call.form == 3 {
                3
            } else if scope == 0 {
                1
            } else {
                2
            },
            scope,
            number: u32::try_from(number(call, 1).expect("setting number")).expect("parsed u32"),
        });
    }
    None
}

use crate::jig::table::{
    Kind,
    Occurs::{Optional, Required},
    Tool, flag, positional,
};
#[expect(clippy::indexing_slicing, reason = "the host keeps the kit's named and rules forms first")]
pub const SETTING: Tool = Tool {
    prints:
        b"`KIND N, revision R`, or `rules, revision R`, then the whole value; temper's settings also show their state",
    forms: &[
        rows::SETTING.forms[0],
        rows::SETTING.forms[1],
        &[
            positional(b"kind", b"landing-rule", Kind::Word { set: &[b"landing-rule"] }, Required, b"A landing rule"),
            positional(
                b"number",
                b"NUMBER",
                Kind::NumberRange { min: 1, max: 4_294_967_295 },
                Required,
                b"The rule's number",
            ),
            flag(
                b"project",
                b"PROJECT",
                Kind::Project { empty: false },
                Optional,
                b"The project's rule; the deployment's when absent",
            ),
            revision_flag(),
        ],
        &[
            positional(
                b"kind",
                b"forge-charter",
                Kind::Word { set: &[b"forge-charter"] },
                Required,
                b"One of the forge's charters",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NumberRange { min: 1, max: 2 },
                Required,
                b"1 the change's charter, 2 its reviews'",
            ),
            revision_flag(),
        ],
        &[
            positional(
                b"kind",
                b"project-questions|project-areas|project-triager|project-landing|project-gates",
                Kind::Word {
                    set: &[
                        b"project-questions",
                        b"project-areas",
                        b"project-triager",
                        b"project-landing",
                        b"project-gates",
                    ],
                },
                Required,
                b"A project's questions, areas, triager, landing or gates",
            ),
            positional(
                b"project",
                b"PROJECT",
                Kind::Project { empty: false },
                Required,
                b"The project by number or name",
            ),
            revision_flag(),
        ],
        &[
            positional(
                b"kind",
                b"charter-words",
                Kind::Word { set: &[b"charter-words"] },
                Required,
                b"A charter's words",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NameOrNumber { min: 1, max: 4_294_967_295 },
                Required,
                b"The charter's name or number",
            ),
            revision_flag(),
        ],
        &[
            positional(
                b"kind",
                b"template-goal",
                Kind::Word { set: &[b"template-goal"] },
                Required,
                b"A goal template's work",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NameOrNumber { min: 1, max: 4_294_967_295 },
                Required,
                b"The template's name or number",
            ),
            revision_flag(),
        ],
        &[
            positional(b"kind", b"follow", Kind::Word { set: &[b"follow"] }, Required, b"A project's follow"),
            positional(
                b"number",
                b"NUMBER",
                Kind::NumberRange { min: 1, max: 4_294_967_295 },
                Required,
                b"The follow's number",
            ),
            flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The follow's project"),
            revision_flag(),
        ],
        &[
            positional(
                b"kind",
                b"dependency",
                Kind::Word { set: &[b"dependency"] },
                Required,
                b"A project's dependency",
            ),
            positional(
                b"number",
                b"NUMBER",
                Kind::NumberRange { min: 1, max: 4_294_967_295 },
                Required,
                b"The dependency's number",
            ),
            flag(b"project", b"PROJECT", Kind::Project { empty: false }, Required, b"The dependent project"),
            revision_flag(),
        ],
        &[
            positional(b"kind", b"agents", Kind::Word { set: &[b"agents"] }, Required, b"The agents' figures"),
            revision_flag(),
        ],
        &[
            positional(b"kind", b"welcome", Kind::Word { set: &[b"welcome"] }, Required, b"The deployment's welcome"),
            revision_flag(),
        ],
        &[positional(b"kind", b"limits", Kind::Word { set: &[b"limits"] }, Required, b"Overrides of jig's limits")],
        &[
            positional(
                b"kind",
                b"temper-limits",
                Kind::Word { set: &[b"temper-limits"] },
                Required,
                b"Overrides of temper's limits",
            ),
            revision_flag(),
        ],
        rows::SETTING.forms[2],
        rows::CHARTER_PREVIEW,
    ],
    ..rows::SETTING
};

pub(crate) fn name(setting: c::Setting, out: &mut Text) -> bool {
    let c::Setting::Application { kind, scope, number } = setting else { return false };
    if !wire::settings_kind(kind) {
        return false;
    }
    if kind == 22 {
        out.put(b"temper-limits");
        return true;
    }
    if kind == 20 || kind == 21 {
        out.put(if kind == 21 { b"agents" } else { b"welcome" });
        return true;
    }
    out.put(match kind {
        3 => b"forge-charter ",
        4 => b"project-landing ",
        5 => b"project-gates ",
        11 => b"template-goal ",
        12 => b"follow ",
        13 => b"dependency ",
        6 => b"project-questions ",
        7 => b"project-ways ",
        8 => b"project-classes ",
        9 => b"charter-words ",
        10 => b"project-words ",
        14 => b"project-areas ",
        15 => b"project-triager ",
        _ => b"landing-rule ",
    });
    out.number(u64::from(
        if kind == 4 || kind == 5 || kind == 6 || kind == 7 || kind == 8 || kind == 10 || kind == 14 || kind == 15 {
            scope
        } else {
            number
        },
    ));
    if kind == 2 || kind == 12 || kind == 13 {
        out.put(b" --project ");
        out.number(u64::from(scope));
    }
    true
}

mod value;
pub(crate) fn render(kind: u32, bytes: &[u8], out: &mut skein_json::writer::Encoder) -> bool {
    let mut reader = Reader::new(bytes);
    match kind {
        4 | 5 | 12 | 13 | 20 | 21 | 22 => return settings_form::render::application_value(kind, bytes, out),
        9 => {
            let Ok(value) = w::CharterWords::decode(&w::CEILINGS, &mut reader) else { return false };
            if !reader.is_empty() {
                return false;
            }
            out.string(&value.line);
        }
        _ => return value::render(kind, bytes, out),
    }
    true
}

const fn revision_flag() -> crate::jig::table::Argument {
    flag(
        b"revision",
        b"REVISION",
        Kind::NumberRange { min: 1, max: 4_294_967_295 },
        Optional,
        b"The value set by this retained revision; the current value when absent",
    )
}

pub(crate) fn inventory_next(reading: &crate::jig::runner::reads::Reading) -> Option<(u32, Readable)> {
    if reading.called.call.tool != rows::SETTINGS_AT {
        return None;
    }
    let Readout::Jig(c::ReadResult::Value(c::ReadValue::Settings(document))) = reading.pages.get(&1)? else {
        return None;
    };
    let mut jig_limits = false;
    let mut temper_limits = false;
    for line in &document.settings {
        jig_limits |= line.setting == c::Setting::Limits;
        temper_limits |= line.setting == (c::Setting::Application { kind: 22, scope: 0, number: 1 });
    }
    if jig_limits && !reading.pages.contains_key(&2) {
        return Some((
            2,
            Readable::Jig(c::Read::Setting(c::ReadSetting {
                project: None,
                setting: c::Setting::Limits,
                revision: document.newest,
                proposal: None,
            })),
        ));
    }
    if temper_limits && !reading.pages.contains_key(&3) {
        return Some((3, read(Query::Setting(c::Setting::Application { kind: 22, scope: 0, number: 1 }))));
    }
    None
}
