//! Whole-set settings value checks (domain/engine/settings.md, 1).
use crate::{
    Limits, Settings,
    settings::{Current, Edit, Failure, Fault, Item, Setting, Value},
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::settings::Budgets;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::length::len_u64;

#[must_use]
pub fn edit(items: &[Item], setting: Setting) -> Option<&Edit> {
    for item in items {
        if item.setting == setting {
            return Some(&item.edit);
        }
    }
    None
}
// The shared lifetime borrows a value from either the current maps or the decision; no view is stored.
#[must_use]
pub fn overlay_value<'a>(
    current: &'a Current,
    defaults: bool,
    items: &'a [Item],
    setting: Setting,
) -> Option<&'a Value> {
    super::preview::Preview::new(current).overlay_value(defaults, items, setting)
}
#[must_use]
pub fn offered(current: &Current, defaults: bool, items: &[Item]) -> skein_lib::List<Setting> {
    super::preview::Preview::new(current).offered_values(defaults, items)
}
/// One constructor for every range refusal (domain/engine/settings.md, 1).
#[must_use]
pub fn range_failure(setting: Setting) -> Failure {
    Failure { setting, fault: Fault::Range, detail: None }
}

fn out_of_range(current: &Current, defaults: bool, setting: Setting, value: &Value) -> bool {
    let number = match setting {
        Setting::Charter(number) | Setting::Template(number) | Setting::Policy(number) | Setting::Model(number) => {
            number
        }
        Setting::Rules
        | Setting::Limits
        | Setting::Provider(_)
        | Setting::Worker(_)
        | Setting::Application { .. }
        | Setting::ProjectPolicy { .. } => {
            return false;
        }
    };
    if let Some(model) = value.as_model()
        && model.withdrawn
    {
        return false;
    }
    number > super::NUMBERS
        || if defaults {
            number > super::STOCK_NUMBERS
        } else {
            number <= super::STOCK_NUMBERS
                && current.default_value(setting).is_none()
                && match current.changes.get(&setting) {
                    Some(change) => change.value.is_none(),
                    None => true,
                }
        }
}

fn check_ranges(current: &Current, defaults: bool, items: &[Item]) -> Result<(), Failure> {
    for &setting in &offered(current, defaults, items) {
        let value = overlay_value(current, defaults, items, setting).expect("offered setting");
        if out_of_range(current, defaults, setting, value)
            && super::preview::Preview::new(current).returned_default(items, setting).is_none()
        {
            return Err(range_failure(setting));
        }
    }
    Ok(())
}

/// Stored values kept at stock numbers without a default, in setting order (domain/engine/settings-store.md, 1).
#[must_use]
pub fn kept(current: &Current) -> Box<[Setting]> {
    let mut result = skein_lib::List::with_capacity(current.changes.len());
    for (&setting, change) in &current.changes {
        let number = match setting {
            Setting::Charter(number) | Setting::Template(number) | Setting::Policy(number) | Setting::Model(number) => {
                number
            }
            Setting::Rules
            | Setting::Limits
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. } => continue,
        };
        if number != 0
            && number <= super::STOCK_NUMBERS
            && change.value.is_some()
            && current.default_value(setting).is_none()
        {
            result.push(setting).expect("one per held change");
        }
    }
    result.into_boxed()
}

/// All defaults and offered changes outside their numbers, in setting order (domain/engine/settings-store.md, 1).
#[must_use]
pub fn numbers(current: &Current) -> Box<[crate::start::Numbered]> {
    let capacity = current.defaults.len().checked_add(current.changes.len()).expect("held settings count");
    let mut names = skein_lib::Map::with_capacity(capacity);
    for (&setting, _) in &current.defaults {
        names.insert(setting, ()).expect("held default name");
    }
    for (&setting, _) in &current.changes {
        names.insert(setting, ()).expect("held change name");
    }
    let mut result = skein_lib::List::with_capacity(capacity);
    for (&setting, ()) in &names {
        if let Some(default) = current.defaults.get(&setting)
            && out_of_range(current, true, setting, &default.value)
        {
            result.push(crate::start::Numbered { setting, changed: false }).expect("one per default");
        }
        if let Some(change) = current.changes.get(&setting)
            && let Some(value) = &change.value
            && out_of_range(current, false, setting, value)
        {
            result.push(crate::start::Numbered { setting, changed: true }).expect("one per change");
        }
    }
    result.into_boxed()
}

/// Admission judges the offered numbers before the edits' other faults (domain/engine/settings.md, 1).
pub fn check_edits(current: &Current, items: &[Item], limits: &Limits) -> Result<(), Failure> {
    check_ranges(current, false, items)?;
    super::change_shape(items, limits)?;
    super::names::check_edits(current, items)
}

/// Check proposed settings through the same borrowed selection as startup.
pub fn check_change(
    current: &Current,
    items: &[Item],
    settings: &Settings,
    connectors: &[u16],
    limits: &Limits,
) -> Result<(), Failure> {
    check_change_with_budgets(current, items, settings, connectors, limits, Budgets::On)
}

pub fn check_change_with_budgets(
    current: &Current,
    items: &[Item],
    settings: &Settings,
    connectors: &[u16],
    limits: &Limits,
    budgets: Budgets,
) -> Result<(), Failure> {
    check_edits(current, items, limits)?;
    super::workers::check_change(current, items)?;
    super::providers::check_change(current, items)?;
    for item in items {
        let number = match item.setting {
            Setting::Model(number) => number,
            Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Charter(_)
            | Setting::Template(_)
            | Setting::Policy(_)
            | Setting::Rules
            | Setting::Limits
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. } => continue,
        };
        let failure = Failure { setting: item.setting, fault: Fault::Shape, detail: None };
        match &item.edit {
            Edit::Reset => {
                let preview = super::preview::Preview::new(current);
                if current.default_value(item.setting).is_none()
                    && super::returns::for_holder(preview, items, item.setting).is_none()
                    && preview.returned_default(items, item.setting).is_none()
                {
                    return Err(failure);
                }
            }
            Edit::Removed => {}
            Edit::Set(value) => {
                let value = value.as_model().ok_or(failure)?;
                for previous in [current.default_value(item.setting), current.value(item.setting)] {
                    if let Some(previous) = previous
                        && let Some(previous) = previous.as_model()
                        && previous.model.name != value.model.name
                    {
                        return Err(failure);
                    }
                }
                if !super::catalogue::fits(value, number) {
                    return Err(failure);
                }
            }
        }
    }
    check_set_with_budgets(current, (false, budgets), items, settings, connectors, limits)
}
pub fn check_set(
    current: &Current,
    defaults: bool,
    items: &[Item],
    settings: &Settings,
    connectors: &[u16],
    limits: &Limits,
) -> Result<(), Failure> {
    check_set_with_budgets(current, (defaults, Budgets::On), items, settings, connectors, limits)
}

#[expect(
    clippy::too_many_lines,
    reason = "the whole-set check judges catalogue, charters, templates, policies and rules"
)]
fn check_set_with_budgets(
    current: &Current,
    (defaults, budgets): (bool, Budgets),
    items: &[Item],
    settings: &Settings,
    connectors: &[u16],
    limits: &Limits,
) -> Result<(), Failure> {
    check_ranges(current, defaults, items)?;
    if defaults {
        super::names::check_defaults(current)?;
    }
    super::workers::check_set(current, defaults, items)?;
    super::providers::check_set(current, defaults, items)?;
    let providers = super::providers::overlay(current, defaults, items);
    let mut counts = [0_u32; 3];
    for (&setting, _) in &current.defaults {
        count(setting, &mut counts, limits)?;
    }
    counts = [0; 3];
    for (&setting, _) in &current.changes {
        let retained = match edit(items, setting) {
            Some(Edit::Reset) => false,
            Some(Edit::Removed) => current.defaults.get(&setting).is_some(),
            Some(Edit::Set(_)) | None => true,
        };
        if !retained {
            continue;
        }
        count(setting, &mut counts, limits)?;
    }
    for item in items {
        let retained = match &item.edit {
            Edit::Set(_) => true,
            Edit::Removed => current.defaults.get(&item.setting).is_some(),
            Edit::Reset => false,
        };
        if current.changes.get(&item.setting).is_none() && retained {
            count(item.setting, &mut counts, limits)?;
        }
    }
    counts = [0; 3];
    let names = offered(current, defaults, items);
    for &setting in &names {
        count(setting, &mut counts, limits)?;
    }
    let rules = match overlay_value(current, defaults, items, Setting::Rules) {
        Some(value) => value.as_rules(),
        None => None,
    }
    .ok_or(Failure { setting: Setting::Rules, fault: Fault::Rules, detail: None })?;
    if let Some(fault) = rules_fault(rules, &limits.authority, Fault::Rules) {
        return Err(Failure { setting: Setting::Rules, fault, detail: None });
    }
    let mut catalogue = super::catalogue::overlay(current, defaults, items);
    if catalogue.is_empty() && super::catalogue::entries(current).is_empty() {
        catalogue = super::catalogue::defaults(settings);
    }
    for (at, model) in catalogue.iter().enumerate() {
        for previous in catalogue.iter().take(at) {
            if previous.model.name == model.model.name {
                return Err(Failure { setting: Setting::Model(model.number), fault: Fault::Shape, detail: None });
            }
        }
    }
    let models = super::catalogue::rows(&catalogue);
    let held = if defaults { with_held_names(current, items, &catalogue) } else { Box::default() };
    let held_rows = if defaults { super::catalogue::rows(&held) } else { Box::default() };
    let (charter_catalogue, charter_models): (&[super::catalogue::CatalogueModel], &[crate::Model]) =
        if defaults { (&*held, &*held_rows) } else { (&*catalogue, &*models) };
    if !authority_refs(current, defaults, items, &rules.ceiling, None, connectors, &models)
        || !requirement_refs(&rules.requirements, connectors)
    {
        return Err(Failure { setting: Setting::Rules, fault: Fault::Reference, detail: None });
    }
    for pair in rules.implies.entries() {
        if !connectors.contains(&pair.connector) {
            return Err(Failure { setting: Setting::Rules, fault: Fault::Reference, detail: None });
        }
    }
    // Hidden defaults still obey their own byte bounds; removals do not remove that cost.
    for (&setting, default) in &current.defaults {
        shape(setting, &default.value, limits)?;
    }
    for (&setting, change) in &current.changes {
        if let Some(value) = &change.value {
            shape(setting, value, limits)?;
        }
    }

    for &setting in &names {
        let stored = overlay_value(current, defaults, items, setting).expect("offered setting");
        let made = if let Setting::Charter(number) = setting
            && (if let Value::Overlay(_) = stored { true } else { current.inherits_capabilities(number) }
                || current.inherits_capabilities(number))
        {
            let charter = current.made_charter(number, defaults, items).ok_or(Failure {
                setting,
                fault: Fault::Reference,
                detail: None,
            })?;
            if charter.policy.resume && !charter.parts.is_empty() {
                return Err(Failure { setting, fault: Fault::Shape, detail: None });
            }
            let value = Value::Charter(Box::new(charter));
            shape(setting, &value, limits)?;
            Some(value)
        } else {
            None
        };
        let fault = match made.as_ref().unwrap_or(stored) {
            Value::Charter(charter) => {
                registered_documents(setting, charter, connectors)?;
                if let Some(failure) =
                    charter_catalogue_fault(setting, charter, charter_catalogue, charter_models, limits)
                {
                    return Err(failure);
                }
                None
            }
            Value::Template(template) => {
                match template.flags.ended_by {
                    tasks::EndedBy::Result | tasks::EndedBy::Requester | tasks::EndedBy::Standing => {}
                    tasks::EndedBy::Closer(closer) => {
                        if !connectors.contains(&closer.connector) {
                            return Err(Failure { setting, fault: Fault::Reference, detail: None });
                        }
                    }
                }
                if let Some(fault) = contract_fault(&template.contract, connectors) {
                    return Err(Failure { setting, fault, detail: None });
                }
                template_fault(current, defaults, items, template, template.executor, (&catalogue, &models), limits)
            }
            Value::Policy(policy) => {
                match authority::policy_refusal_with_budgets(rules, &limits.authority, &policy.policy, budgets) {
                    Some(authority::PolicyRefusal::AboveRules) => Some(Fault::Rules),
                    Some(authority::PolicyRefusal::Oversized | authority::PolicyRefusal::InvalidRole) => {
                        Some(Fault::Shape)
                    }
                    Some(authority::PolicyRefusal::Full) => Some(Fault::Count),
                    None => policy_fault(current, defaults, items, policy, (&catalogue, &models), connectors, limits),
                }
            }
            Value::Model(value) => super::catalogue::shape(value, value.number, &providers).err(),
            Value::Overlay(_) => unreachable!("overlay made into a charter"),
            Value::Provider(_) | Value::Limits(_) | Value::Worker(_) | Value::Rules(_) | Value::Application(_) => None,
        };
        if let Some(fault) = fault {
            return Err(Failure { setting, fault, detail: None });
        }
    }
    Ok(())
}
pub fn shape(setting: Setting, value: &Value, limits: &Limits) -> Result<(), Failure> {
    let valid = match value {
        Value::Overlay(_) => match setting {
            Setting::Charter(number) => number != 0,
            Setting::Template(_)
            | Setting::Policy(_)
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Model(_)
            | Setting::Rules
            | Setting::Limits
            | Setting::Application { .. }
            | Setting::ProjectPolicy { .. } => false,
        },
        Value::Charter(value) => {
            setting == Setting::Charter(value.number) && value.number != 0 && tasks::wake_valid(&value.wake)
        }
        Value::Template(value) => {
            setting == Setting::Template(value.number)
                && value.number != 0
                && tasks::valid_contract(&limits.tasks, &value.contract)
        }
        Value::Policy(_) => match setting {
            Setting::Policy(number) => number != 0,
            Setting::ProjectPolicy { project } => project != 0,
            Setting::Charter(_)
            | Setting::Template(_)
            | Setting::Provider(_)
            | Setting::Worker(_)
            | Setting::Model(_)
            | Setting::Rules
            | Setting::Limits
            | Setting::Application { .. } => false,
        },
        Value::Rules(value) => {
            if setting == Setting::Rules
                && let Some(fault) = rules_fault(value, &limits.authority, Fault::Shape)
            {
                return Err(Failure { setting, fault, detail: None });
            }
            setting == Setting::Rules
        }
        Value::Model(value) => setting == Setting::Model(value.number) && super::catalogue::fits(value, value.number),
        Value::Limits(value) => setting == Setting::Limits && super::check_overrides(value).is_ok(),
        Value::Provider(value) => setting == Setting::Provider(value.provider.number) && super::providers::fits(value),
        Value::Worker(value) => setting == Setting::Worker(value.number) && super::workers::fits(value, limits),
        Value::Application(_) => super::application::is_application(setting),
    };
    if !valid {
        return Err(Failure { setting, fault: Fault::Shape, detail: None });
    }
    restore_fit(setting, value, limits)
}
/// Stored values retain their byte and count bounds without judging their writer.
pub fn restore_fit(setting: Setting, value: &Value, limits: &Limits) -> Result<(), Failure> {
    if let Some(name) = value.name()
        && !people::is_name(name)
    {
        return Err(Failure { setting, fault: Fault::Shape, detail: None });
    }
    let valid = match value {
        Value::Overlay(value) => return overlay_fit(setting, value, limits),
        Value::Charter(value) => {
            if !charter_lists_fit(&value.policy, limits) {
                return Err(Failure { setting, fault: Fault::Count, detail: None });
            }
            if let Some(detail) = documents_fit(&value.documents, limits) {
                return Err(document_failure(setting, detail));
            }
            if let Some(failure) = parts_fault(setting, value, limits) {
                return Err(failure);
            }
            true
        }
        Value::Template(value) => {
            value.shown.len() <= skein_lib::length::usize_of(limits.documents.text_bytes)
                && contract_fits(&value.contract, &limits.tasks)
        }
        Value::Policy(value) => {
            value.permissions.len() <= skein_lib::length::usize_of(limits.settings.permissions)
                && value.templates.len() <= skein_lib::length::usize_of(limits.templates)
                && match crate::admission::policy::snapshot(&value.policy, &value.permissions, &value.templates) {
                    Some(value) => match people::policy_bytes(&value) {
                        Some(bytes) => bytes <= limits.policy_bytes,
                        None => false,
                    },
                    None => false,
                }
        }
        Value::Rules(value) => {
            let bound = &limits.authority;
            if !delegation_fits(value, bound) {
                return Err(Failure { setting, fault: Fault::Count, detail: None });
            }
            value.ceiling.grants.len() <= skein_lib::length::usize_of(bound.grants)
                && value.ceiling.note_resources.len() <= skein_lib::length::usize_of(bound.grants)
                && value.requirements.len() <= skein_lib::length::usize_of(bound.requirements)
                && value.implies.len() <= bound.implications
                && rules_patterns_fit(value, bound)
        }
        Value::Model(value) => setting == Setting::Model(value.number) && super::catalogue::fits(value, value.number),
        Value::Limits(value) => setting == Setting::Limits && super::check_overrides(value).is_ok(),
        Value::Provider(value) => setting == Setting::Provider(value.provider.number) && super::providers::fits(value),
        Value::Worker(value) => setting == Setting::Worker(value.number) && super::workers::fits(value, limits),
        Value::Application(_) => super::application::is_application(setting),
    };
    if valid { Ok(()) } else { Err(Failure { setting, fault: Fault::Shape, detail: None }) }
}
fn overlay_fit(setting: Setting, overlay: &super::Overlay, limits: &Limits) -> Result<(), Failure> {
    let failure = Failure { setting, fault: Fault::Shape, detail: None };
    if overlay.parts.len() > skein_lib::usize_of(limits.tasks.charter_parts) {
        return Err(Failure { fault: Fault::Count, ..failure });
    }
    for part in &overlay.parts {
        if part.on.is_empty() || !part.on.is_known() {
            return Err(failure);
        }
    }
    if let Some(documents) = &overlay.documents
        && let Some(detail) = documents_fit(documents, limits)
    {
        return Err(document_failure(setting, detail));
    }
    let subagents = match &overlay.subagents {
        Some(value) => value.as_deref(),
        None => None,
    };
    let later = match &overlay.later {
        Some(value) => value.as_deref(),
        None => None,
    };
    if !lists_fit(overlay.alternatives.as_deref().unwrap_or(&[]), subagents, later, limits) {
        return Err(Failure { fault: Fault::Count, ..failure });
    }
    if let Some(supplied) = policy_past(crate::limits::overlay_policy_bytes(overlay), limits.run_bytes) {
        return Err(stored_policy_failure(setting, supplied, limits.run_bytes));
    }
    Ok(())
}
fn delegation_fits(rules: &authority::Rules, limits: &authority::Limits) -> bool {
    rules.ceiling.delegation.kinds.len() <= skein_lib::length::usize_of(limits.executors)
}
fn rules_fault(rules: &authority::Rules, limits: &authority::Limits, malformed: Fault) -> Option<Fault> {
    if !delegation_fits(rules, limits) {
        Some(Fault::Count)
    } else if !authority::valid_rules(rules, limits) {
        Some(malformed)
    } else {
        None
    }
}
fn registered_documents(setting: Setting, charter: &crate::Charter, connectors: &[u16]) -> Result<(), Failure> {
    for (at, document) in charter.documents.iter().enumerate() {
        if !connectors.contains(&document.connector) {
            return Err(document_failure(
                setting,
                people::SettingDetail {
                    member: people::SettingMember::Connector,
                    document: u32::try_from(at).expect("bounded documents"),
                    segment: 0,
                    rule: people::SettingRule::Registered,
                    supplied: u32::from(document.connector),
                    bound: 0,
                },
            ));
        }
    }
    Ok(())
}
fn document_failure(setting: Setting, detail: people::SettingDetail) -> Failure {
    Failure { setting, fault: Fault::Shape, detail: Some(detail) }
}
fn document_bound(
    member: people::SettingMember,
    document: u32,
    segment: u32,
    supplied: usize,
    minimum: u32,
    maximum: u32,
) -> Option<people::SettingDetail> {
    let (rule, bound) = if supplied < skein_lib::usize_of(minimum) {
        (people::SettingRule::Minimum, minimum)
    } else if supplied > skein_lib::usize_of(maximum) {
        (people::SettingRule::Maximum, maximum)
    } else {
        return None;
    };
    Some(people::SettingDetail {
        member,
        document,
        segment,
        rule,
        supplied: u32::try_from(supplied).expect("admitted settings bytes"),
        bound,
    })
}
fn documents_fit(documents: &[crate::Document], limits: &Limits) -> Option<people::SettingDetail> {
    use people::SettingMember as M;
    let count = document_bound(M::Documents, 0, 0, documents.len(), 0, limits.tasks.charter_documents);
    if count.is_some() {
        return count;
    }
    for (at, document) in documents.iter().enumerate() {
        let at = u32::try_from(at).expect("bounded documents");
        let name = document_name_fit(document, at, &limits.authority);
        if name.is_some() {
            return name;
        }
        let path = document_bound(M::Path, at, 0, document.path.len(), 1, crate::DOCUMENT_PATH_BYTES);
        if path.is_some() {
            return path;
        }
        if let Some(heading) = &document.heading {
            let heading = document_bound(M::Heading, at, 0, heading.len(), 1, crate::DOCUMENT_HEADING_BYTES);
            if heading.is_some() {
                return heading;
            }
        }
    }
    None
}
fn document_name_fit(document: &crate::Document, at: u32, limits: &authority::Limits) -> Option<people::SettingDetail> {
    use people::SettingMember as M;
    let count = document_bound(M::NameSegments, at, 0, document.name.segments.len(), 0, limits.segments);
    if count.is_some() {
        return count;
    }
    for (segment, bytes) in document.name.segments.iter().enumerate() {
        let segment = u32::try_from(segment).expect("admitted name segments");
        let detail = document_bound(M::NameSegmentBytes, at, segment, bytes.len(), 0, limits.segment_bytes);
        if detail.is_some() {
            return detail;
        }
    }
    None
}
fn rules_patterns_fit(value: &authority::Rules, limits: &authority::Limits) -> bool {
    for grant in &value.ceiling.grants {
        if !pattern_fits(&grant.pattern, limits) {
            return false;
        }
    }
    for scope in &value.ceiling.note_resources {
        if !pattern_fits(&scope.pattern, limits) {
            return false;
        }
    }
    for requirement in &value.requirements {
        if !pattern_fits(&requirement.pattern, limits) {
            return false;
        }
    }
    true
}
fn pattern_fits(value: &authority::Pattern, limits: &authority::Limits) -> bool {
    if value.segments.len() > skein_lib::length::usize_of(limits.segments) {
        return false;
    }
    let bound = skein_lib::length::usize_of(limits.segment_bytes);
    for segment in &value.segments {
        if segment.len() > bound {
            return false;
        }
    }
    match &value.last {
        authority::Last::Exact(bytes) | authority::Last::Open(bytes) => bytes.len() <= bound,
    }
}
fn contract_fits(value: &tasks::Contract, limits: &tasks::Limits) -> bool {
    match value {
        tasks::Contract::Job { .. } => false,
        tasks::Contract::Report { words } | tasks::Contract::Change { words, .. } => *words <= limits.result_bytes,
        tasks::Contract::Approval { state, part } => {
            if state.len() > skein_lib::length::usize_of(limits.result_bytes) {
                return false;
            }
            match &part.key {
                tasks::PartKey::Number(_) => true,
                tasks::PartKey::Path(segments) => {
                    if segments.len() > limits.hold_segments || segments.capacity() > limits.hold_segments {
                        return false;
                    }
                    let mut bytes = 0_usize;
                    for segment in segments {
                        let Some(total) = bytes.checked_add(segment.len()) else {
                            return false;
                        };
                        bytes = total;
                    }
                    bytes <= skein_lib::length::usize_of(limits.hold_bytes)
                }
            }
        }
        tasks::Contract::Verdict { choices } => {
            if choices.len() > skein_lib::length::usize_of(limits.contract_choices) {
                return false;
            }
            for choice in choices {
                if choice.fields.len() > skein_lib::length::usize_of(limits.result_bytes)
                    || choice.followups > limits.batch
                {
                    return false;
                }
                let mut bytes = u64::from(choice.words);
                for field in &choice.fields {
                    let Some(total) = bytes.checked_add(len_u64(field.name.len())) else {
                        return false;
                    };
                    let Some(total) = total.checked_add(u64::from(field.max)) else {
                        return false;
                    };
                    bytes = total;
                }
                if bytes > u64::from(limits.result_bytes) {
                    return false;
                }
            }
            true
        }
    }
}
/// The defaults' catalogue and, for the defaults' charters, each model change as the items
/// leave it whose name and number no default holds: a release's default left out for a name
/// the deployment holds is named by those charters as the deployment's own model
/// (jig/docs/design/domain/engine/settings-store.md, 1).
fn with_held_names(
    current: &Current,
    items: &[Item],
    defaults: &[super::catalogue::CatalogueModel],
) -> Box<[super::catalogue::CatalogueModel]> {
    let changed = super::catalogue::overlay(current, false, items);
    let count = defaults.len().checked_add(changed.len()).expect("bounded catalogue rows");
    let mut models = skein_lib::List::with_capacity(u32::try_from(count).expect("bounded catalogue rows"));
    for model in defaults {
        models.push(model.clone()).expect("bounded catalogue rows");
    }
    for model in &changed {
        let mut held = model.model.is_hole();
        for default in defaults {
            held |= default.number == model.number || default.model.name == model.model.name;
        }
        if !held {
            models.push(model.clone()).expect("bounded catalogue rows");
        }
    }
    models.into_boxed()
}
fn charter_catalogue_fault(
    setting: Setting,
    charter: &crate::Charter,
    catalogue: &[super::CatalogueModel],
    models: &[crate::Model],
    limits: &Limits,
) -> Option<Failure> {
    if let Some(fault) = named_fault(charter, models, limits) {
        return Some(Failure { setting, fault, detail: None });
    }
    match super::charters::resolved(charter, catalogue, limits) {
        Some(resolved) => charter_fault(setting, &resolved, limits),
        None => Some(Failure { setting, fault: Fault::Reference, detail: None }),
    }
}

/// For a failure of a returned model or of the charter that resolves it, name
/// the edit that brought the model back, not an appended reset or an unedited charter.
#[must_use]
pub fn return_position(current: &Current, items: &[Item], failure: Failure, limits: &Limits) -> Option<u32> {
    if current.left_out.is_empty() {
        return None;
    }
    let preview = super::preview::Preview::new(current);
    if let Some(at) = super::returns::stock_position(preview, items, failure.setting) {
        return Some(at);
    }
    let Setting::Charter(number) = failure.setting else { return None };
    let charter = current.made_charter(number, false, items)?;
    let catalogue = super::catalogue::overlay(current, false, items);
    let models = super::catalogue::rows(&catalogue);
    if charter_catalogue_fault(failure.setting, &charter, &catalogue, &models, limits) != Some(failure) {
        return None;
    }
    for (at, item) in items.iter().enumerate() {
        if let Some(ret) = super::returns::for_holder(preview, items, item.setting) {
            let without = super::returns::without(items, ret);
            let catalogue = super::catalogue::overlay(current, false, &without);
            let models = super::catalogue::rows(&catalogue);
            if charter_catalogue_fault(failure.setting, &charter, &catalogue, &models, limits) != Some(failure) {
                return u32::try_from(at).ok();
            }
        }
    }
    None
}

fn named_fault(charter: &crate::Charter, models: &[crate::Model], limits: &Limits) -> Option<Fault> {
    let policy = &charter.policy;
    if !charter_lists_fit(policy, limits) {
        return Some(Fault::Count);
    }
    if let Some(fault) = list_fault(Some(&policy.model), &policy.alternatives, models) {
        return Some(fault);
    }
    if let Some(list) = &policy.subagents
        && let Some(fault) = list_fault(None, list, models)
    {
        return Some(fault);
    }
    if let Some(later) = &policy.later {
        if let Some(fault) = list_fault(Some(&later.model), &later.alternatives, models) {
            return Some(fault);
        }
        if let Some(list) = &later.subagents {
            return list_fault(None, list, models);
        }
    }
    None
}

fn charter_lists_fit(policy: &crate::RunPolicy, limits: &Limits) -> bool {
    lists_fit(&policy.alternatives, policy.subagents.as_deref(), policy.later.as_deref(), limits)
}

fn lists_fit(
    alternatives: &[crate::Model],
    subagents: Option<&[crate::Model]>,
    later: Option<&super::charters::CharterLater>,
    limits: &Limits,
) -> bool {
    let bound = skein_lib::usize_of(limits.settings.alternatives.min(tasks::MODELS));
    if alternatives.len() > bound || subagents.unwrap_or(&[]).len() > bound {
        return false;
    }
    if let Some(later) = later {
        return later.alternatives.len() <= bound && later.subagents.as_deref().unwrap_or(&[]).len() <= bound;
    }
    true
}

fn list_fault(main: Option<&crate::Model>, list: &[crate::Model], models: &[crate::Model]) -> Option<Fault> {
    for named in main.into_iter().chain(list) {
        let mut found = false;
        for model in models {
            // The charter selects a speed from the catalogue; its copy does not declare it.
            found |= !model.is_hole() && model.name == named.name && model.takes_speed(named.speed.as_deref());
        }
        if !found {
            return Some(Fault::Reference);
        }
    }
    for (at, model) in list.iter().enumerate() {
        for previous in main.into_iter().chain(list.iter().take(at)) {
            if model.name == previous.name {
                return Some(Fault::Shape);
            }
        }
    }
    None
}
fn charter_fault(setting: Setting, charter: &crate::Charter, limits: &Limits) -> Option<Failure> {
    let policy = &charter.policy;
    if !charter_lists_fit(policy, limits) {
        return Some(Failure { setting, fault: Fault::Count, detail: None });
    }
    if !policy.bounds_hold_reserve() {
        return Some(Failure { setting, fault: Fault::Budget, detail: None });
    }
    if match crate::runs::state::reserve_floor(policy) {
        Some(floor) => charter.spend < floor,
        None => true,
    } {
        return Some(Failure { setting, fault: Fault::Budget, detail: None });
    }
    parts_fault(setting, charter, limits)
}
/// The parts' shape and stored policy bound also hold for restored values
/// (jig/docs/design/protocol/limits.md; jig/docs/design/domain/tasks/messages.md, 6).
fn parts_fault(setting: Setting, charter: &crate::Charter, limits: &Limits) -> Option<Failure> {
    let supplied = match words_fault(&charter.parts, crate::limits::policy_owned_bytes(&charter.policy), limits)? {
        WordsFault::Parts => return Some(Failure { setting, fault: Fault::Count, detail: None }),
        WordsFault::Reasons => return Some(Failure { setting, fault: Fault::Shape, detail: None }),
        WordsFault::Bytes { supplied } => supplied,
    };
    Some(stored_policy_failure(setting, supplied, limits.run_bytes))
}

fn stored_policy_failure(setting: Setting, supplied: u32, bound: u32) -> Failure {
    Failure {
        setting,
        fault: Fault::Shape,
        detail: Some(people::SettingDetail {
            member: people::SettingMember::StoredPolicy,
            document: 0,
            segment: 0,
            rule: people::SettingRule::Maximum,
            supplied,
            bound,
        }),
    }
}
pub(super) enum WordsFault {
    Parts,
    Reasons,
    Bytes { supplied: u32 },
}

pub(super) fn words_fault(parts: &[crate::CharterPart], policy: Option<u64>, limits: &Limits) -> Option<WordsFault> {
    if parts.len() > skein_lib::usize_of(limits.tasks.charter_parts) {
        return Some(WordsFault::Parts);
    }
    for part in parts {
        if part.on.is_empty() || !part.on.is_known() {
            return Some(WordsFault::Reasons);
        }
    }
    let bytes = match (policy, crate::limits::parts_owned_bytes(parts)) {
        (Some(policy), Some(parts)) => policy.checked_add(parts),
        (None, _) | (_, None) => None,
    };
    Some(WordsFault::Bytes { supplied: policy_past(bytes, limits.run_bytes)? })
}

fn policy_past(bytes: Option<u64>, bound: u32) -> Option<u32> {
    match bytes {
        Some(bytes) if bytes <= u64::from(bound) => None,
        Some(bytes) => Some(u32::try_from(bytes).unwrap_or(u32::MAX)),
        None => Some(u32::MAX),
    }
}

fn contract_fault(contract: &tasks::Contract, connectors: &[u16]) -> Option<Fault> {
    match contract {
        tasks::Contract::Job { .. } => return Some(Fault::Reference),
        tasks::Contract::Change { connector, .. } => {
            if !connectors.contains(connector) {
                return Some(Fault::Reference);
            }
        }
        tasks::Contract::Approval { part, .. } => {
            if !connectors.contains(&part.connector) {
                return Some(Fault::Reference);
            }
        }
        tasks::Contract::Report { .. } | tasks::Contract::Verdict { .. } => {}
    }
    None
}
fn template_fault(
    current: &Current,
    defaults: bool,
    items: &[Item],
    template: &crate::Template,
    executor: people::TemplateExecutor,
    (catalogue, models): (&[super::CatalogueModel], &[crate::Model]),
    limits: &Limits,
) -> Option<Fault> {
    if !super::templates::valid_cadence(template) {
        return Some(Fault::Cadence);
    }
    if let Some(grace) = template.grace
        && grace > limits.tasks.grace
    {
        return Some(Fault::Grace);
    }
    if let Some(choice) = &template.llm
        && !choice_valid(models, choice)
    {
        return Some(Fault::Reference);
    }
    if !tasks::shaped(template.flags, super::templates::shape_executor(template.flags, executor)) {
        return Some(Fault::Shape);
    }
    match executor {
        people::TemplateExecutor::Charter(number) => {
            let charter = current.made_charter(number, defaults, items);
            let Some(charter) = charter else { return Some(Fault::Reference) };
            if let Some(choice) = &template.llm {
                let Some(resolved) = super::charters::resolved(&charter, catalogue, limits) else {
                    return Some(Fault::Reference);
                };
                if !crate::runs::llm::takes(models, &resolved.policy, choice) {
                    return Some(Fault::Reference);
                }
            }
        }
        people::TemplateExecutor::Chosen => {}
    }
    None
}
/// The template choice check against the deployment catalogue.
#[must_use]
pub fn choice_valid(models: &[crate::Model], choice: &tasks::LlmChoice) -> bool {
    for group in choice.groups().into_iter().flatten() {
        if !agents_valid(models, group.main, group.subagents.unwrap_or_default()) {
            return false;
        }
    }
    true
}
fn agents_valid(models: &[crate::Model], main: Option<tasks::ModelEffort>, subagents: &[tasks::ModelEffort]) -> bool {
    if subagents.len() > skein_lib::length::usize_of(tasks::MODELS) {
        return false;
    }
    if let Some(main) = main
        && !model_choice_valid(models, main)
    {
        return false;
    }
    for (at, chosen) in subagents.iter().enumerate() {
        for earlier in subagents.iter().take(at) {
            if earlier.model == chosen.model {
                return false;
            }
        }
        if !model_choice_valid(models, *chosen) {
            return false;
        }
    }
    true
}
fn policy_fault(
    current: &Current,
    defaults: bool,
    items: &[Item],
    configured: &crate::ConfiguredPolicy,
    catalogue: (&[super::CatalogueModel], &[crate::Model]),
    connectors: &[u16],
    limits: &Limits,
) -> Option<Fault> {
    let (_, models) = catalogue;
    let policy = &configured.policy;
    let mut owner = false;
    for role in &policy.roles {
        if role.number == people::Role::Owner.number() {
            owner = role.requests.allows(authority::RequestKind::Create);
        }
        if !authority_refs(current, defaults, items, &role.authority, Some(policy), connectors, models) {
            return Some(Fault::Reference);
        }
    }
    if !owner {
        return Some(Fault::Owner);
    }
    if !authority_refs(current, defaults, items, &policy.ceiling, Some(policy), connectors, models)
        || !requirement_refs(&policy.requirements, connectors)
    {
        return Some(Fault::Reference);
    }
    for grant in &policy.projections {
        if !connectors.contains(&grant.connector) {
            return Some(Fault::Reference);
        }
    }
    for (at, permission) in configured.permissions.iter().enumerate() {
        if !connectors.contains(&permission.connector) {
            return Some(Fault::Reference);
        }
        let mut found = false;
        for role in &policy.roles {
            found |= role.number == permission.role;
        }
        if !found {
            return Some(Fault::Reference);
        }
        for earlier in configured.permissions.iter().take(at) {
            if earlier.connector == permission.connector && earlier.permission == permission.permission {
                return Some(Fault::Shape);
            }
        }
    }
    for (at, entry) in configured.templates.iter().enumerate() {
        for earlier in configured.templates.iter().take(at) {
            if earlier.template == entry.template {
                return Some(Fault::Shape);
            }
        }
        let template = match overlay_value(current, defaults, items, Setting::Template(entry.template)) {
            Some(value) => value.as_template(),
            None => None,
        };
        let Some(template) = template else { return Some(Fault::Reference) };
        let executor = entry.executor.unwrap_or(template.executor);
        if let Some(fault) = contract_fault(&template.contract, connectors) {
            return Some(fault);
        }
        if let Some(fault) = template_fault(current, defaults, items, template, executor, catalogue, limits) {
            return Some(fault);
        }
    }
    None
}
fn authority_refs(
    current: &Current,
    defaults: bool,
    items: &[Item],
    value: &authority::Authority,
    policy: Option<&authority::Policy>,
    connectors: &[u16],
    models: &[crate::Model],
) -> bool {
    if !value.models.is_all() {
        let mut bits = value.models.bits();
        for model in models {
            if bits == 0 {
                break;
            }
            if bits & 1 != 0 && model.is_hole() {
                return false;
            }
            bits >>= 1_u32;
        }
        if bits != 0 {
            return false;
        }
    }
    for grant in &value.grants {
        if !connectors.contains(&grant.connector) {
            return false;
        }
    }
    for scope in &value.note_resources {
        if !connectors.contains(&scope.connector) {
            return false;
        }
    }
    for executor in &value.delegation.kinds {
        match executor {
            authority::Executor::Charter(number) => {
                if overlay_value(current, defaults, items, Setting::Charter(*number)).is_none() {
                    return false;
                }
            }
            authority::Executor::Role(number) => {
                if let Some(policy) = policy {
                    let mut found = false;
                    for role in &policy.roles {
                        found |= role.number == *number;
                    }
                    if !found {
                        return false;
                    }
                }
            }
            authority::Executor::Procedure(_) | authority::Executor::Job(_) => {}
        }
    }
    true
}
fn requirement_refs(requirements: &[authority::Requirement], connectors: &[u16]) -> bool {
    for requirement in requirements {
        if !connectors.contains(&requirement.connector) || !connectors.contains(&requirement.judge.connector) {
            return false;
        }
    }
    true
}
pub fn count(setting: Setting, counts: &mut [u32; 3], limits: &Limits) -> Result<(), Failure> {
    let (slot, bound) = match setting {
        Setting::Provider(number) => {
            return if number > super::PROVIDERS {
                Err(Failure { setting, fault: Fault::Count, detail: None })
            } else {
                Ok(())
            };
        }
        Setting::Worker(number) => {
            return if number > limits.fleet.configured_workers {
                Err(Failure { setting, fault: Fault::Count, detail: None })
            } else {
                Ok(())
            };
        }
        Setting::Charter(_) => (0, limits.tasks.charters),
        Setting::Template(_) => (1, limits.templates),
        Setting::Policy(_) => (2, limits.authority.projects),
        Setting::Limits
        | Setting::Model(_)
        | Setting::Rules
        | Setting::Application { .. }
        | Setting::ProjectPolicy { .. } => {
            return Ok(());
        }
    };
    let count = counts.get_mut(slot).expect("three numbered kinds");
    *count = count.saturating_add(1);
    if *count > bound { Err(Failure { setting, fault: Fault::Count, detail: None }) } else { Ok(()) }
}
fn model_choice_valid(models: &[crate::Model], chosen: tasks::ModelEffort) -> bool {
    let Some(model) = models.get(usize::from(chosen.model)) else { return false };
    !model.is_hole() && crate::runs::llm::takes_effort_and_speed(model, chosen)
}
