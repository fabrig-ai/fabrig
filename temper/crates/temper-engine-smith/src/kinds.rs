//! Values of temper's kinds, typed at the entrance
//! (temper/docs/design/domain/routing.md, 6;
//! temper/docs/design/protocol/configuration/settings-kinds.md, 1).

use crate::generated::client_wire::{
    dependency_to_domain, dependency_to_record, landing_rule_to_domain, landing_rule_to_record,
    project_areas_to_domain, project_areas_to_record, project_triager_to_domain, project_triager_to_record,
    status_agent_to_domain, status_agent_to_record, template_goal_to_domain, template_goal_to_record,
    welcome_to_domain, welcome_to_record,
};
use alloc::boxed::Box;
use skein_lib::{List, Reader};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1};
use temper_engine_domain_forge::settings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    pub segments: u32,
    pub segment_bytes: u32,
    pub gates: u32,
    pub approvals: u32,
}

/// Decode one complete value within the receiving side's bounds.
#[must_use]
pub fn decode(kind: u32, bytes: &[u8], bounds: &Bounds) -> Option<settings::SizedValue> {
    let size = u32::try_from(bytes.len()).ok()?;
    let mut reader = Reader::new(bytes);
    let value = match kind {
        1 | 2 => {
            let limits = wire::limits(&wire::Bounds {
                segments: bounds.segments,
                segment_bytes: bounds.segment_bytes,
                gates: bounds.gates,
                approvals: bounds.approvals,
                field_bytes: 0,
                checks: 0,
                refusal_bytes: 0,
            })?;
            let record = v1::LandingRule::decode(&limits, &mut reader).ok()?;
            settings::Value::Rule(landing_rule_to_domain(record))
        }
        3 => {
            let record = v1::ForgeCharter::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::Charter(record.charter)
        }
        // A set of a retired kind reaches the forge's refusal without interpreting the payload.
        4 => return Some(settings::SizedValue { value: settings::Value::Landing, size }),
        5 => return Some(settings::SizedValue { value: settings::Value::Gates, size }),
        6 => return Some(settings::SizedValue { value: settings::Value::Questions, size }),
        7 => return Some(settings::SizedValue { value: settings::Value::Ways, size }),
        8 => {
            return Some(settings::SizedValue {
                value: settings::Value::Classes(temper_protocol_reaches::Classes::default()),
                size,
            });
        }
        9 => {
            let record = v1::CharterWords::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::CharterWords(record.line)
        }
        // A set of this kind reaches the forge's refusal without interpreting the payload.
        10 => return Some(settings::SizedValue { value: settings::Value::ProjectWords, size }),
        13 => {
            let record = v1::Dependency::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::Dependency(dependency_to_domain(record))
        }
        12 => settings::Value::Follow(settings::follow_from(v1::Follow::decode(&v1::CEILINGS, &mut reader).ok()?)),
        11 => {
            let record = v1::TemplateGoal::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::Goal(template_goal_to_domain(record))
        }
        14 => {
            let record = v1::ProjectAreas::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::ProjectAreas(project_areas_to_domain(record))
        }
        21 => settings::Value::AgentFigures(v1::AgentFigures::decode(&v1::CEILINGS, &mut reader).ok()?),
        15 => {
            let record = v1::ProjectTriager::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::ProjectTriager(project_triager_to_domain(record))
        }
        22 => {
            settings::Value::Limits(settings::limits_from(v1::LimitOverrides::decode(&v1::CEILINGS, &mut reader).ok()?))
        }
        20 => {
            let record = v1::Welcome::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::Welcome(welcome_to_domain(record))
        }
        23 => {
            let record = v1::StatusAgent::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::StatusAgent(status_agent_to_domain(record))
        }
        24 => {
            let record = v1::RunConfinement::decode(&v1::CEILINGS, &mut reader).ok()?;
            settings::Value::RunConfinement(record.projects.into_boxed().into())
        }
        _ => return None,
    };
    if !reader.is_empty() {
        return None;
    }
    Some(settings::SizedValue { value, size })
}

/// Encode a typed value within the wire's schema ceilings.
#[must_use]
pub fn encode(value: &settings::Value) -> Box<[u8]> {
    match value {
        settings::Value::AgentFigures(record) => {
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Limits(value) => {
            let record = settings::limits_record(value);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Welcome(value) => {
            let record = welcome_to_record(value);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::RunConfinement(projects) => {
            run_confinement(projects).encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::StatusAgent(value) => {
            let record = status_agent_to_record(value);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::ProjectAreas(value) => {
            let record = project_areas_to_record(value).expect("admitted area count");
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::ProjectTriager(value) => {
            let record = project_triager_to_record(value);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Rule(rule) => {
            let record = landing_rule_to_record(rule).expect("admitted landing rule counts");
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Charter(charter) => {
            let record = wire_charter(*charter);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Classes(classes) => {
            let record = temper_protocol_reaches::classes_record(classes).expect("admitted classes fit the record");
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Dependency(value) => {
            let record = dependency_to_record(value);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Follow(follow) => {
            let record = settings::follow_record(follow).expect("admitted follow fits the record");
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Goal(goal) => {
            let record = template_goal_to_record(goal);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::CharterWords(line) => {
            let record = wire_charter_words(line);
            record.encode(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Landing
        | settings::Value::Gates
        | settings::Value::Questions
        | settings::Value::Ways
        | settings::Value::ProjectWords => Box::new([]),
    }
}

/// The encoding's byte length, as counted for a stock default.
#[must_use]
pub fn size(value: &settings::Value) -> u32 {
    match value {
        settings::Value::AgentFigures(record) => {
            record.measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Rule(rule) => landing_rule_to_record(rule)
            .expect("admitted landing rule counts")
            .measure(&v1::CEILINGS)
            .expect("admitted setting within ceilings"),
        settings::Value::Charter(charter) => {
            wire_charter(*charter).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Classes(classes) => temper_protocol_reaches::classes_record(classes)
            .expect("admitted classes fit the record")
            .measure(&v1::CEILINGS)
            .expect("admitted setting within ceilings"),
        settings::Value::CharterWords(line) => {
            wire_charter_words(line).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Landing
        | settings::Value::Gates
        | settings::Value::Questions
        | settings::Value::Ways
        | settings::Value::ProjectWords => 0,
        settings::Value::Goal(goal) => {
            template_goal_to_record(goal).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Dependency(value) => {
            dependency_to_record(value).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Follow(follow) => settings::follow_record(follow)
            .expect("admitted follow fits the record")
            .measure(&v1::CEILINGS)
            .expect("admitted setting within ceilings"),
        settings::Value::ProjectAreas(value) => project_areas_to_record(value)
            .expect("admitted area count")
            .measure(&v1::CEILINGS)
            .expect("admitted setting within ceilings"),
        settings::Value::ProjectTriager(value) => {
            project_triager_to_record(value).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Limits(value) => {
            settings::limits_record(value).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::Welcome(value) => {
            welcome_to_record(value).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::RunConfinement(projects) => {
            run_confinement(projects).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
        settings::Value::StatusAgent(value) => {
            status_agent_to_record(value).measure(&v1::CEILINGS).expect("admitted setting within ceilings")
        }
    }
}

fn wire_charter(charter: u32) -> v1::ForgeCharter {
    v1::ForgeCharter { charter }
}

fn wire_charter_words(line: &[u8]) -> v1::CharterWords {
    v1::CharterWords { line: Box::from(line) }
}

fn run_confinement(projects: &[u32]) -> v1::RunConfinement {
    v1::RunConfinement { projects: List::from_boxed(Box::from(projects)) }
}
