//! Cross-domain judgement of kind 13 (temper/docs/design/domain/forge/dependencies.md, 2).
use alloc::boxed::Box;
use jig_domain_contract::settings::Project;
use skein_lib::{Decimal, List};
use temper_engine_domain_forge::settings;

pub(crate) fn refusal(projects: &[Project], asked: &settings::Asked) -> Option<Box<[u8]>> {
    let settings::Edit::Set(value) = &asked.edit else { return None };
    let settings::Value::Dependency(value) = &value.value else { return None };
    let project = Decimal::of(u64::from(value.project));
    if value.project == asked.scope {
        return Some(words(asked.number, &[b"project ", project.as_bytes(), b" cannot depend on itself"]));
    }
    for row in projects {
        if row.number == value.project && row.open {
            return None;
        }
    }
    Some(words(asked.number, &[b"project ", project.as_bytes(), b" is not a project of this deployment"]))
}

/// A refusal naming its dependency by number.
#[must_use]
pub fn words(number: u32, parts: &[&[u8]]) -> Box<[u8]> {
    let number = Decimal::of(u64::from(number));
    let mut words = List::uncapped();
    for part in [b"dependency ".as_slice(), number.as_bytes(), b": "] {
        for &byte in part {
            words.push(byte).expect("dependency refusal prefix");
        }
    }
    for part in parts {
        for &byte in *part {
            words.push(byte).expect("dependency refusal");
        }
    }
    words.into_boxed()
}
