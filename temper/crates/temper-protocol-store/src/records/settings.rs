//! The forge's kinds (temper/docs/design/protocol/store.md, 2; temper/docs/design/domain/forge/change/gates.md, 3).
use super::{Bounds, FITS, Undecodable, w};
use alloc::boxed::Box;
use skein_codec::Record;
use skein_lib::{List, Reader, Writer};
use temper_engine_domain_forge_vocabulary::{GatePattern, JudgeFreshness, settings as d};

fn encode_pattern(value: &GatePattern) -> w::RulePattern {
    let GatePattern { segments, last } = value;
    let mut size = 0_usize;
    for segment in segments {
        size = size.checked_add(segment.len()).expect("bounded segment").checked_add(8).expect("bounded piece");
    }
    let mut writer = Writer::new(size);
    for segment in segments {
        let item = w::Segment { name: segment.clone() };
        let encoded = item.encode(&w::CEILINGS).expect(FITS);
        skein_codec::piece::write(&mut writer, &encoded).expect("measured piece room");
    }
    let last = crate::generated::store::pattern_last_to_record(last);
    w::RulePattern { segments: writer.finish(), last }
}
fn decode_pattern(value: w::RulePattern, bounds: &Bounds) -> Result<GatePattern, Undecodable> {
    let w::RulePattern { segments, last } = value;
    let mut reader = Reader::new(&segments);
    let mut parts = List::with_capacity(bounds.forge().authority_segments);
    for _ in 0..=bounds.forge().authority_segments {
        let piece = skein_codec::piece::split(&mut reader).or(Err(Undecodable::Malformed))?;
        let Some(piece) = piece else {
            let last = crate::generated::store::pattern_last_to_domain(last);
            return Ok(GatePattern { segments: parts.into_boxed(), last });
        };
        let part = w::Segment::decode(bounds.limits(), &mut Reader::new(&piece)).or(Err(Undecodable::Malformed))?;
        parts.push(part.name).or(Err(Undecodable::Malformed))?;
    }
    Err(Undecodable::Malformed)
}

pub(super) fn encode(value: &d::SettingRow) -> w::SettingRow {
    let d::SettingRow { key: d::SettingKey { kind, scope, number, slot }, edit } = value;
    w::SettingRow {
        kind: *kind,
        scope: *scope,
        number: *number,
        slot: crate::generated::store::setting_slot_to_record(slot),
        edit: crate::generated::store::setting_edit_to_record(edit),
    }
}
pub(super) fn decode(value: w::SettingRow, bounds: &Bounds) -> Result<d::SettingRow, Undecodable> {
    let w::SettingRow { kind, scope, number, slot, edit } = value;
    d::Kind::of(kind).ok_or(Undecodable::Malformed)?;
    let context = super::Context::bounded(bounds);
    let slot = crate::generated::store::setting_slot_to_domain(slot);
    let key = d::SettingKey { kind, scope, number, slot };
    if kind == 3 && number == 3 {
        return Err(Undecodable::Setting(key));
    }
    let edit = crate::generated::store::setting_edit_to_domain(edit, &context).or(Err(Undecodable::Malformed))?;
    Ok(d::SettingRow { key, edit })
}

/// Owner-shaped `RulePattern` (skein/docs/design/data/codec/maps.md, 3.3).
#[must_use]
pub fn rule_pattern_to_record(value: &GatePattern) -> w::RulePattern {
    encode_pattern(value)
}
pub fn rule_pattern_to_domain(value: w::RulePattern, context: &super::Context) -> Result<GatePattern, w::Problem> {
    decode_pattern(value, context.bounds())
        .or(Err(w::paths::RULE_PATTERN_SEGMENTS.problem(skein_codec::Reason::Malformed)))
}

fn encode_freshness(value: JudgeFreshness) -> w::Freshness {
    match value {
        JudgeFreshness::Exact => w::Freshness::Exact,
        JudgeFreshness::Clean => w::Freshness::Clean,
    }
}
fn decode_freshness(value: w::Freshness) -> JudgeFreshness {
    match value {
        w::Freshness::Exact => JudgeFreshness::Exact,
        w::Freshness::Clean => JudgeFreshness::Clean,
    }
}

/// Owner-shaped `RuleGate` (skein/docs/design/data/codec/maps.md, 3.3).
#[must_use]
pub fn rule_gate_to_record(value: &d::RuleGate) -> w::RuleGate {
    w::RuleGate { number: value.number, blocking: value.blocking, freshness: encode_freshness(value.freshness) }
}
#[must_use]
pub fn rule_gate_to_domain(value: w::RuleGate) -> d::RuleGate {
    d::RuleGate { number: value.number, blocking: value.blocking, freshness: decode_freshness(value.freshness) }
}

/// Owner-shaped `RuleApproval` (skein/docs/design/data/codec/maps.md, 3.3).
#[must_use]
pub fn rule_approval_to_record(value: &d::RuleApproval) -> w::RuleApproval {
    w::RuleApproval { role: value.role, people: value.people, freshness: encode_freshness(value.freshness) }
}
#[must_use]
pub fn rule_approval_to_domain(value: w::RuleApproval) -> d::RuleApproval {
    d::RuleApproval { role: value.role, people: value.people, freshness: decode_freshness(value.freshness) }
}

fn encode_value(value: &d::Value) -> w::SettingValue {
    match value {
        d::Value::Gates => w::SettingValue::ProjectGates(w::ProjectGates {}),
        d::Value::Landing => w::SettingValue::ProjectLanding(w::ProjectLanding {}),
        d::Value::Classes(value) => w::SettingValue::Classes(project_classes_to_record(value).expect(FITS)),
        d::Value::Dependency(value) => {
            w::SettingValue::Dependency(crate::generated::store::dependency_to_record(value))
        }
        d::Value::Follow(value) => {
            w::SettingValue::Follow(crate::generated::store::follow_to_record(value).expect(FITS))
        }
        d::Value::Rule(value) => {
            w::SettingValue::Rule(crate::generated::store::landing_rule_to_record(value).expect(FITS))
        }
        d::Value::Ways => w::SettingValue::Ways(w::ProjectWays {}),
        d::Value::Goal(value) => w::SettingValue::Goal(crate::generated::store::template_goal_to_record(value)),
        d::Value::AgentFigures(value) => {
            w::SettingValue::Agents(crate::generated::store::agent_figures_to_record(value))
        }
        d::Value::Welcome(value) => w::SettingValue::Welcome(crate::generated::store::welcome_to_record(value)),
        d::Value::RunConfinement(projects) => w::SettingValue::RunConfinement(w::RunConfinement {
            projects: List::from_boxed(Box::from(projects.as_slice())),
        }),
        d::Value::StatusAgent(value) => {
            w::SettingValue::StatusAgent(crate::generated::store::status_agent_to_record(value))
        }
        d::Value::ProjectAreas(value) => {
            w::SettingValue::Areas(crate::generated::store::project_areas_to_record(value).expect(FITS))
        }
        d::Value::ProjectTriager(value) => {
            w::SettingValue::Triager(crate::generated::store::project_triager_to_record(value))
        }
        d::Value::Questions => w::SettingValue::Questions(w::ProjectQuestions {}),
        d::Value::Charter(number) => w::SettingValue::Charter(w::CharterValue { number: *number }),
        d::Value::Limits(values) => w::SettingValue::Limits(encode_limits(values)),
        d::Value::CharterWords(line) => w::SettingValue::Line(w::CharterWords { line: line.clone() }),
        d::Value::ProjectWords => w::SettingValue::Words(w::ProjectWords {}),
    }
}
fn decode_value(value: w::SettingValue, bounds: &Bounds) -> Result<d::Value, Undecodable> {
    Ok(match value {
        w::SettingValue::ProjectGates(_) => d::Value::Gates,
        w::SettingValue::ProjectLanding(_) => d::Value::Landing,
        w::SettingValue::Classes(value) => {
            d::Value::Classes(project_classes_to_domain(value).or(Err(Undecodable::Malformed))?)
        }
        w::SettingValue::Dependency(value) => {
            d::Value::Dependency(crate::generated::store::dependency_to_domain(value))
        }
        w::SettingValue::Follow(value) => d::Value::Follow(crate::generated::store::follow_to_domain(value)),
        w::SettingValue::Rule(value) => d::Value::Rule(
            crate::generated::store::landing_rule_to_domain(value, &super::Context::bounded(bounds))
                .or(Err(Undecodable::Malformed))?,
        ),
        w::SettingValue::Ways(_) => d::Value::Ways,
        w::SettingValue::Goal(value) => d::Value::Goal(crate::generated::store::template_goal_to_domain(value)),
        w::SettingValue::Agents(value) => {
            d::Value::AgentFigures(crate::generated::store::agent_figures_to_domain(value))
        }
        w::SettingValue::Welcome(value) => d::Value::Welcome(crate::generated::store::welcome_to_domain(value)),
        w::SettingValue::RunConfinement(value) => {
            let mut projects = value.projects.into_boxed();
            d::check_run_confinement(&projects).or(Err(Undecodable::Malformed))?;
            projects.sort_unstable();
            d::Value::RunConfinement(projects.into())
        }
        w::SettingValue::StatusAgent(value) => {
            d::Value::StatusAgent(crate::generated::store::status_agent_to_domain(value))
        }
        w::SettingValue::Areas(value) => {
            d::Value::ProjectAreas(crate::generated::store::project_areas_to_domain(value))
        }
        w::SettingValue::Triager(value) => {
            d::Value::ProjectTriager(crate::generated::store::project_triager_to_domain(value))
        }
        w::SettingValue::Questions(_) => d::Value::Questions,
        w::SettingValue::Charter(value) => d::Value::Charter(value.number),
        w::SettingValue::Limits(value) => d::Value::Limits(decode_limits(value)?),
        w::SettingValue::Line(value) => {
            if !d::words_fit(&value.line, d::LINE_BYTES) {
                return Err(Undecodable::Malformed);
            }
            d::Value::CharterWords(value.line)
        }
        w::SettingValue::Words(_) => d::Value::ProjectWords,
    })
}

/// Owner-shaped `SettingValue` (skein/docs/design/data/codec/maps.md, 3.3).
#[must_use]
pub fn setting_value_to_record(value: &d::Value) -> w::SettingValue {
    encode_value(value)
}
pub fn setting_value_to_domain(value: w::SettingValue, context: &super::Context) -> Result<d::Value, w::Problem> {
    decode_value(value, context.bounds()).or(Err(w::paths::SETTING_VALUE_TAG.problem(skein_codec::Reason::Malformed)))
}

fn encode_limits(values: &[jig_domain_core_vocabulary::settings::Override]) -> w::LimitOverrides {
    let mut overrides = List::with_capacity(jig_domain_core_vocabulary::settings::OVERRIDES);
    for value in values {
        overrides.push(crate::generated::store::limit_override_to_record(value)).expect(FITS);
    }
    w::LimitOverrides { overrides }
}
fn decode_limits(
    value: w::LimitOverrides,
) -> Result<Box<[jig_domain_core_vocabulary::settings::Override]>, Undecodable> {
    let mut overrides = List::with_capacity(jig_domain_core_vocabulary::settings::OVERRIDES);
    for value in value.overrides.into_boxed() {
        overrides.push(crate::generated::store::limit_override_to_domain(value)).or(Err(Undecodable::Malformed))?;
    }
    jig_domain_core_vocabulary::settings::check_overrides(overrides.as_slice()).or(Err(Undecodable::Malformed))?;
    Ok(overrides.into_boxed())
}
/// Class tables require the owner's cross-field checks.
pub fn project_classes_to_record(value: &temper_protocol_reaches::Classes) -> Result<w::ProjectClasses, w::Problem> {
    let mut items = List::with_capacity(u32::try_from(value.items.len()).expect(FITS));
    for item in &value.items {
        items.push(crate::generated::store::class_item_to_record(item)).expect(FITS);
    }
    let mut sets = List::with_capacity(u32::try_from(value.sets.len()).expect(FITS));
    for set in &value.sets {
        sets.push(crate::generated::store::path_set_to_record(set)?).expect(FITS);
    }
    Ok(w::ProjectClasses { items, sets })
}
pub fn project_classes_to_domain(value: w::ProjectClasses) -> Result<temper_protocol_reaches::Classes, w::Problem> {
    let mut items = List::with_capacity(value.items.len());
    for item in value.items.into_boxed() {
        items.push(crate::generated::store::class_item_to_domain(item)).expect(FITS);
    }
    let mut sets = List::with_capacity(value.sets.len());
    for set in value.sets.into_boxed() {
        sets.push(crate::generated::store::path_set_to_domain(set)).expect(FITS);
    }
    let classes = temper_protocol_reaches::Classes { items: items.into_boxed(), sets: sets.into_boxed() };
    classes.check().or(Err(w::paths::PROJECT_CLASSES_ITEMS.problem(skein_codec::Reason::Malformed)))?;
    Ok(classes)
}
