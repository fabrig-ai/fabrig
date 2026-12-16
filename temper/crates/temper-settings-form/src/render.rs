//! Deployment settings and retained revision documents (client/ctl/tools-reads.md, 1).
use crate::Limits;
use crate::view as c;
use crate::{Text, values};
use skein_json::writer::Encoder;

/// These project kinds have historical identities but no readable value.
#[must_use]
pub const fn retired_project_kind(kind: u32) -> bool {
    kind == 2 || kind == 4 || kind == 5 || kind == 6
}

pub fn setting_text(setting: c::Setting, out: &mut Text) {
    let (kind, number) = match setting {
        c::Setting::Charter(n) => (b"charter".as_slice(), Some(n.number)),
        c::Setting::Template(n) => (b"template".as_slice(), Some(n.number)),
        c::Setting::Policy(n) => (b"policy".as_slice(), Some(n.number)),
        c::Setting::Model(n) => (b"model".as_slice(), Some(n.number)),
        c::Setting::Worker(n) => (b"worker".as_slice(), Some(n.number)),
        c::Setting::Provider(n) => (b"provider".as_slice(), Some(n.number)),
        c::Setting::Application { kind: 1 | 2, scope, number } => {
            out.put(b"landing-rule ");
            out.number(u64::from(number));
            if let c::Setting::Application { kind: 2, .. } = setting {
                out.put(b" --project ");
                out.number(u64::from(scope));
            }
            return;
        }
        c::Setting::Application { kind: kind @ (3 | 9), number, .. } => {
            out.put(match kind {
                3 => b"forge-charter ",
                9 => b"charter-words ",
                _ => unreachable!("numbered deployment setting"),
            });
            out.number(u64::from(number));
            return;
        }
        c::Setting::Application { kind: kind @ (12 | 13), scope, number } => {
            out.put(if kind == 12 { b"follow " } else { b"dependency " });
            out.number(u64::from(number));
            out.put(b" --project ");
            out.number(u64::from(scope));
            return;
        }
        c::Setting::Application { kind: 22, .. } => {
            out.put(b"temper-limits");
            return;
        }
        c::Setting::Application { kind: 24, .. } => (b"run-confinement".as_slice(), None),
        c::Setting::Application { kind: 21, .. } => {
            out.put(b"agents");
            return;
        }
        c::Setting::Application { kind: 20, .. } => {
            out.put(b"welcome");
            return;
        }
        c::Setting::Application { kind: 11, number, .. } => {
            out.put(b"template-goal ");
            out.number(u64::from(number));
            return;
        }
        c::Setting::Application { kind: kind @ (4 | 5 | 6 | 7 | 8 | 10 | 14 | 15 | 23), scope, .. } => {
            out.put(match kind {
                4 => b"project-landing ",
                5 => b"project-gates ",
                6 => b"project-questions ",
                7 => b"project-ways ",
                8 => b"project-classes ",
                10 => b"project-words ",
                14 => b"project-areas ",
                15 => b"project-triager ",
                23 => b"project-status-agent ",
                _ => unreachable!("project setting without a number"),
            });
            out.number(u64::from(scope));
            return;
        }
        c::Setting::Application { kind, scope, number } => {
            out.put(b"application kind ");
            out.number(u64::from(kind));
            out.put(b", ");
            out.number(u64::from(scope));
            out.put(b", ");
            out.number(u64::from(number));
            return;
        }
        c::Setting::ProjectPolicy { project } => (b"project-policy".as_slice(), Some(project)),
        c::Setting::Limits => (b"limits".as_slice(), None),
        c::Setting::Rules => (b"rules".as_slice(), None),
    };
    out.put(kind);
    if let Some(number) = number {
        out.put(b" ");
        out.number(u64::from(number));
    }
}
/// Mark a project's fallback value when its inventory has no explicit change.
pub fn stock_text(value: &c::ReadValue, out: &mut Text) {
    if let c::ReadValue::Setting(document) = value
        && let c::Setting::Application { kind: 7 | 8 | 20 | 21 | 22 | 24, .. } = document.setting
    {
        let stock = match &document.application {
            None => true,
            Some(state) => match state.follows {
                c::ApplicationFollows::Default | c::ApplicationFollows::Removed { .. } => true,
                c::ApplicationFollows::Changed { .. } => false,
            },
        };
        if stock {
            out.put(b"the stock\n");
        }
    }
}
pub fn encode_setting(setting: c::Setting, out: &mut Encoder) {
    let (kind, number) = match setting {
        c::Setting::Charter(n) => (b"charter".as_slice(), Some(n.number)),
        c::Setting::Template(n) => (b"template".as_slice(), Some(n.number)),
        c::Setting::Policy(n) => (b"policy".as_slice(), Some(n.number)),
        c::Setting::Model(n) => (b"model".as_slice(), Some(n.number)),
        c::Setting::Worker(n) => (b"worker".as_slice(), Some(n.number)),
        c::Setting::Provider(n) => (b"provider".as_slice(), Some(n.number)),
        c::Setting::Application { kind, scope, number } => {
            out.object_start();
            out.key(b"kind");
            match kind {
                1 | 2 => out.string(b"landing-rule"),
                3 => out.string(b"forge-charter"),
                11 => out.string(b"template-goal"),
                12 => out.string(b"follow"),
                13 => out.string(b"dependency"),
                4 => out.string(b"project-landing"),
                5 => out.string(b"project-gates"),
                6 => out.string(b"project-questions"),
                7 => out.string(b"project-ways"),
                8 => out.string(b"project-classes"),
                9 => out.string(b"charter-words"),
                10 => out.string(b"project-words"),
                14 => out.string(b"project-areas"),
                15 => out.string(b"project-triager"),
                23 => out.string(b"project-status-agent"),
                20 => out.string(b"welcome"),
                21 => out.string(b"agents"),
                22 => out.string(b"temper-limits"),
                24 => out.string(b"run-confinement"),
                _ => out.unsigned(u64::from(kind)),
            }
            if kind == 4
                || kind == 5
                || kind == 2
                || kind == 6
                || kind == 7
                || kind == 8
                || kind == 10
                || kind == 12
                || kind == 13
                || kind == 14
                || kind == 15
                || kind == 23
            {
                out.key(b"project");
                out.unsigned(u64::from(scope));
            } else if kind != 1
                && kind != 3
                && kind != 9
                && kind != 11
                && kind != 20
                && kind != 21
                && kind != 22
                && kind != 24
            {
                out.key(b"scope");
                out.unsigned(u64::from(scope));
            }
            if kind != 4
                && kind != 5
                && kind != 6
                && kind != 7
                && kind != 8
                && kind != 10
                && kind != 14
                && kind != 15
                && kind != 20
                && kind != 21
                && kind != 22
                && kind != 23
                && kind != 24
            {
                out.key(b"number");
                out.unsigned(u64::from(number));
            }
            out.object_end();
            return;
        }
        c::Setting::ProjectPolicy { project } => (b"project-policy".as_slice(), Some(project)),
        c::Setting::Limits => (b"limits".as_slice(), None),
        c::Setting::Rules => (b"rules".as_slice(), None),
    };
    out.object_start();
    out.key(b"kind");
    out.string(kind);
    if let Some(n) = number {
        if let c::Setting::ProjectPolicy { .. } = setting {
            out.key(b"project");
        } else {
            out.key(b"number");
        }
        out.unsigned(u64::from(n));
    }
    out.object_end();
}
pub(crate) fn encode_named_value(setting: c::Setting, value: &c::SettingValue, out: &mut Encoder) {
    let c::Setting::Application { kind, .. } = setting else {
        encode_value(value, out);
        return;
    };
    let c::SettingValue::Application(bytes) = value else {
        encode_value(value, out);
        return;
    };
    if application_value(kind, bytes, out) {
        return;
    }
    encode_value(value, out);
}
/// Render a setting's value without its document heading or revision.
pub fn named_value_text(
    setting: c::Setting,
    value: &c::SettingValue,
    overlay: Option<&c::Overlay>,
    limits: &Limits,
    out: &mut Text,
) {
    if let c::Setting::Application { kind, .. } = setting
        && let c::SettingValue::Application(bytes) = value
        && application_value_text(kind, bytes, out)
    {
        out.put(b"\n");
        return;
    }
    if let c::SettingValue::Limits(values) = value {
        for value in values {
            limit_line(value, out);
            out.put(b"\n");
        }
        return;
    }
    let bounds =
        skein_json::writer::Limits { depth: 32, length: u32::try_from(limits.result_bytes).expect("result bound") };
    let mut measured = Encoder::measure(&bounds);
    encode_named_value(setting, value, &mut measured);
    let mut write = Encoder::write(measured.measured().expect("received value fits"), &bounds);
    encode_named_value(setting, value, &mut write);
    out.put(&write.finish());
    out.put(b"\n");
    value_details_text(value, overlay, out);
}
pub fn encode_value(value: &c::SettingValue, out: &mut Encoder) {
    match value {
        c::SettingValue::Provider(value) => crate::providers::encode(value, out),
        c::SettingValue::Overlay(v) => values::encode_overlay(v, out),
        c::SettingValue::Worker(v) => values::encode_worker(v, out),
        c::SettingValue::Model(v) => values::encode_catalogue(v, out),
        c::SettingValue::Charter(v) => values::encode_charter(v, out),
        c::SettingValue::Template(v) => values::encode_template(v, out),
        c::SettingValue::Policy(v) => values::encode_setting_policy(v, out),
        c::SettingValue::Application(v) => {
            out.array_start();
            for &byte in v {
                out.unsigned(u64::from(byte));
            }
            out.array_end();
        }
        c::SettingValue::Limits(v) => crate::kinds::limits::encode(v, out),
        c::SettingValue::Rules(v) => values::encode_rules(v, out),
    }
}
pub fn value_inline(value: &c::SettingValue, limits: &Limits, out: &mut Text) {
    if let c::SettingValue::Limits(values) = value {
        for (at, value) in values.iter().enumerate() {
            if at != 0 {
                out.put(b"\n");
            }
            limit_line(value, out);
        }
        return;
    }
    let bounds =
        skein_json::writer::Limits { depth: 32, length: u32::try_from(limits.result_bytes).expect("result bound") };
    let mut measured = Encoder::measure(&bounds);
    encode_value(value, &mut measured);
    // The document entrance has already measured the same bounded value.
    let length = measured.measured().expect("received settings value fits result envelope");
    let mut write = Encoder::write(length, &bounds);
    encode_value(value, &mut write);
    out.put(&write.finish());
}
/// Text details after a setting's JSON (temper/docs/design/client/ctl/tools-acts.md, 1).
fn value_details_text(value: &c::SettingValue, overlay: Option<&c::Overlay>, out: &mut Text) {
    match value {
        c::SettingValue::Charter(charter) => {
            if charter.resume() && charter.later.is_some() {
                out.put(b"later: not taken: its runs resume\n");
            }
            if charter.turns == 0 {
                out.put(b"turns: none\n");
            }
            if charter.time == skein_lib::Duration::ZERO {
                out.put(b"time: none\n");
            }
            if let Some(overlay) = overlay {
                overlay_marks(overlay, out);
            }
            let first_overlay = match overlay {
                Some(overlay) => charter.parts.len().saturating_sub(overlay.parts.len()),
                None => charter.parts.len(),
            };
            for (index, part) in charter.parts.iter().enumerate() {
                out.put(b"parts[");
                out.number(u64::try_from(index).expect("part index fits"));
                out.put(b"]: on");
                for (index, name) in c::REASON_NAMES.iter().enumerate() {
                    let bit = 1_u32.checked_shl(u32::try_from(index).expect("reason index")).expect("reason bit");
                    if part.on & bit != 0 {
                        out.put(b" ");
                        out.put(name);
                    }
                }
                out.put(b"; ");
                out.number(u64::try_from(part.instructions.bytes().len()).expect("instruction bytes fit"));
                out.put(b" bytes");
                if index >= usize::try_from(first_overlay).expect("part count") {
                    out.put(b"; overlay");
                }
                out.put(b"\n");
            }
        }
        c::SettingValue::Template(template) => {
            cadence_text(template.cadence, out);
            if let Some(choice) = &template.llm
                && let Some(later) = &choice.later
            {
                out.put(b"later: ");
                out.put(later.main.model.bytes());
                if let Some(effort) = &later.main.effort {
                    out.put(b" ");
                    out.put(effort.bytes());
                }
                out.put(b"\n");
            }
            for resource in &template.resources {
                out.put(b"connector ");
                out.number(u64::from(resource.connector));
                out.put(b" symbol ");
                out.number(u64::from(resource.symbol));
                out.put(b"\n");
            }
        }
        c::SettingValue::Overlay(_)
        | c::SettingValue::Provider(_)
        | c::SettingValue::Worker(_)
        | c::SettingValue::Model(_)
        | c::SettingValue::Policy(_)
        | c::SettingValue::Application(_)
        | c::SettingValue::Rules(_)
        | c::SettingValue::Limits(_) => {}
    }
}
fn cadence_text(cadence: Option<c::Cadence>, out: &mut Text) {
    out.put(b"cadence: ");
    let Some(cadence) = cadence else {
        out.put(b"none\n");
        return;
    };
    out.put(b"every ");
    let nanos = cadence.period.as_nanos();
    for (unit, words) in [
        (86_400_000_000_000, b"d".as_slice()),
        (3_600_000_000_000, b"h"),
        (60_000_000_000, b"m"),
        (1_000_000_000, b"s"),
        (1_000_000, b"ms"),
        (1, b"ns"),
    ] {
        if nanos.is_multiple_of(unit) {
            out.number(nanos.checked_div(unit).expect("nonzero period unit"));
            out.put(words);
            break;
        }
    }
    out.put(b" from ");
    let utc = cadence.anchor.utc_second();
    let fraction = cadence.anchor.as_nanos() % 1_000_000_000;
    if fraction == 0 && cadence.anchor.as_secs().is_multiple_of(60) {
        out.put(utc.get(..16).expect("UTC minute"));
    } else {
        out.put(utc.get(..19).expect("UTC second"));
        if fraction != 0 {
            out.put(b".");
            let digits = skein_lib::Decimal::of(fraction);
            for _ in digits.as_bytes().len()..9 {
                out.put(b"0");
            }
            out.put(digits.as_bytes());
        }
    }
    out.put(b"Z\n");
}

pub fn proposal_text(proposal: c::ProposalKey, out: &mut Text) {
    let (tag, owner) = match proposal.proposer {
        c::Proposer::Task(n) => (b"t".as_slice(), n),
        c::Proposer::Party(n) => (b"p".as_slice(), n),
    };
    out.put(tag);
    out.number(owner);
    out.put(b"/");
    out.number(proposal.number);
}
fn head_text(head: &c::RevisionHead, out: &mut Text) {
    out.put(b"revision ");
    out.number(u64::from(head.number));
    out.put(b", against revision ");
    out.number(u64::from(head.against));
    out.put(b", at ");
    crate::utc(head.at, out);
    out.put(b" UTC");
    out.put(b", by ");
    match &head.by {
        c::RevisionDecider::FirstStart => out.put(b"the first start"),
        c::RevisionDecider::Release => out.put(b"the release"),
        c::RevisionDecider::List { .. } => out.put(b"the provider's list"),
        c::RevisionDecider::Party(p) => {
            out.put(b"party ");
            out.number(p.number);
        }
    }
    if let Some(p) = head.proposal {
        out.put(b", from ");
        proposal_text(p, out);
    }
    out.put(if head.moved { b", running work moves\n" } else { b", running work stays\n" });
}
fn encode_head(head: &c::RevisionHead, out: &mut Encoder) {
    out.object_start();
    out.key(b"number");
    out.unsigned(u64::from(head.number));
    out.key(b"against");
    out.unsigned(u64::from(head.against));
    out.key(b"at");
    out.unsigned(head.at.as_nanos());
    out.key(b"by");
    match &head.by {
        c::RevisionDecider::FirstStart => out.string(b"first_start"),
        c::RevisionDecider::Release => out.string(b"release"),
        c::RevisionDecider::List { provider } => {
            out.object_start();
            out.key(b"list");
            out.unsigned(u64::from(*provider));
            out.object_end();
        }
        c::RevisionDecider::Party(p) => {
            out.object_start();
            out.key(b"party");
            out.unsigned(p.number);
            out.object_end();
        }
    }
    out.key(b"proposal");
    match head.proposal {
        Some(p) => {
            let mut measured = Text::measure();
            proposal_text(p, &mut measured);
            let mut text = Text::writing_exact(measured);
            proposal_text(p, &mut text);
            out.string(&text.finish());
        }
        None => out.null(),
    }
    out.key(b"moved");
    out.boolean(head.moved);
    out.object_end();
}
pub fn text(value: &c::ReadValue, requested: Option<u64>, limits: &Limits, out: &mut Text) {
    match value {
        c::ReadValue::Settings(document) => inventory_text(document, out),
        c::ReadValue::Setting(document) => {
            setting_text(document.setting, out);
            if let c::Setting::Application { kind: 11, .. } = document.setting
                && document.value.is_none()
            {
                out.put(b": none kept; its coordinator plans and makes no close-out.\n");
                return;
            }
            out.put(b", revision ");
            out.number(u64::from(document.revision));
            out.put(b"\n");
            if let Some(value) = &document.value {
                named_value_text(document.setting, value, document.overlay.as_deref(), limits, out);
            }
            if document.value.is_none() {
                match document.setting {
                    c::Setting::Application { kind: 9, number, .. } => {
                        out.put(b"charter-words ");
                        out.number(u64::from(number));
                        out.put(b": none kept; Roles says the charter by its instructions' first sentence.\n");
                    }
                    c::Setting::Charter(_)
                    | c::Setting::Template(_)
                    | c::Setting::Policy(_)
                    | c::Setting::Provider(_)
                    | c::Setting::Worker(_)
                    | c::Setting::Model(_)
                    | c::Setting::ProjectPolicy { .. }
                    | c::Setting::Rules
                    | c::Setting::Limits
                    | c::Setting::Application { .. } => {}
                }
            }
            stock_text(value, out);
            if let Some(state) = &document.application {
                application_text(state, out);
            }
            if let Some(edit) = &document.proposed {
                sized_edit_text(edit, out);
            }
        }
        c::ReadValue::Revision(answer) => revision_text(answer, requested.expect("revision call"), limits, out),
        c::ReadValue::Revisions(page) => {
            for row in &page.rows {
                head_text(&row.head, out);
                for item in &row.items {
                    out.put(b"  ");
                    setting_text(item.setting, out);
                    out.put(b": ");
                    out.put(edit_word(&item.edit));
                    out.put(b"\n");
                }
                if row.more != 0 {
                    out.put(b"  ");
                    out.number(u64::from(row.more));
                    out.put(b" more items\n");
                }
            }
            match page.next {
                Some(next) => {
                    out.put(b"read on: revision list --before ");
                    out.number(u64::from(next));
                    out.put(b"\n");
                }
                None => {
                    out.put(if page.forgotten { b"older revisions were forgotten\n" } else { b"no older revisions\n" });
                }
            }
        }
    }
}
#[must_use]
pub fn edit_word(edit: &c::RevisionItemEdit) -> &'static [u8] {
    match edit {
        c::RevisionItemEdit::Set => b"set",
        c::RevisionItemEdit::Removed => b"removed",
        c::RevisionItemEdit::Reset => b"reset",
    }
}
pub fn encode(value: &c::ReadValue, out: &mut Encoder) {
    out.object_start();
    encode_fields(value, out);
    out.object_end();
}

/// Encode a settings document inside an open object, so a host may append read-only details.
pub fn encode_fields(value: &c::ReadValue, out: &mut Encoder) {
    match value {
        c::ReadValue::Settings(document) => encode_inventory(document, out),
        c::ReadValue::Setting(document) => {
            out.key(b"setting");
            encode_setting(document.setting, out);
            out.key(b"revision");
            out.unsigned(u64::from(document.revision));
            out.key(b"value");
            match &document.value {
                Some(value) => encode_named_value(document.setting, value, out),
                None => out.null(),
            }
            if let Some(overlay) = &document.overlay {
                out.key(b"overlay");
                values::encode_overlay(overlay, out);
            }
            if let Some(state) = &document.application {
                out.key(b"application");
                encode_application(state, out);
            }
            if let Some(edit) = &document.proposed {
                out.key(b"proposed");
                encode_sized_edit(edit, out);
            }
            if let Some(project) = &document.project {
                out.key(b"project");
                values::encode_project_charter(project, out);
            }
        }
        c::ReadValue::Revision(answer) => encode_revision(answer, out),
        c::ReadValue::Revisions(page) => {
            out.key(b"rows");
            out.array_start();
            for row in &page.rows {
                out.object_start();
                out.key(b"head");
                encode_head(&row.head, out);
                out.key(b"items");
                out.array_start();
                for item in &row.items {
                    out.object_start();
                    out.key(b"setting");
                    encode_setting(item.setting, out);
                    out.key(b"edit");
                    out.string(edit_word(&item.edit));
                    out.object_end();
                }
                out.array_end();
                out.key(b"more");
                out.unsigned(u64::from(row.more));
                out.object_end();
            }
            out.array_end();
            out.key(b"next");
            match page.next {
                Some(n) => out.unsigned(u64::from(n)),
                None => out.null(),
            }
            out.key(b"forgotten");
            out.boolean(page.forgotten);
        }
    }
}
/// Word a fault with the setting's kind and number (jig/docs/design/domain/engine/settings.md, 1).
pub fn setting_fault(setting: c::Setting, fault: c::SettingFault, out: &mut Text) {
    if fault == c::SettingFault::Name {
        setting_name_fault(setting, out);
        return;
    }
    if fault != c::SettingFault::Range {
        out.put(fault_word(fault));
        return;
    }
    let (number, kinds) = match setting {
        c::Setting::Charter(n) => (n.number, b"charters".as_slice()),
        c::Setting::Template(n) => (n.number, b"templates".as_slice()),
        c::Setting::Policy(n) => (n.number, b"policies".as_slice()),
        c::Setting::Model(n) => (n.number, b"models".as_slice()),
        c::Setting::Worker(n) | c::Setting::Provider(n) => (n.number, b"items".as_slice()),
        c::Setting::Application { number, .. } => (number, b"items".as_slice()),
        c::Setting::ProjectPolicy { project } => (project, b"items".as_slice()),
        c::Setting::Rules | c::Setting::Limits => (0, b"items".as_slice()),
    };
    if number <= c::STOCK_NUMBERS {
        out.put(b"is among the stock's numbers, 1 to ");
        out.number(u64::from(c::STOCK_NUMBERS));
        out.put(b"; your own ");
        out.put(kinds);
        out.put(b" take ");
    } else {
        out.put(b"is past the ");
        out.put(kinds);
        out.put(b"' numbers: the stock's take 1 to ");
        out.number(u64::from(c::STOCK_NUMBERS));
        out.put(b", your own ");
    }
    out.number(u64::from(c::STOCK_NUMBERS.checked_add(1).expect("deployment range starts after stock")));
    out.put(b" to ");
    out.number(u64::from(c::NUMBERS));
}
fn setting_name_fault(setting: c::Setting, out: &mut Text) {
    setting_text(setting, out);
    let (number, kind): (u32, &[u8]) = match setting {
        c::Setting::Charter(n) => (n.number, b"charter"),
        c::Setting::Template(n) => (n.number, b"template"),
        c::Setting::Policy(n) => (n.number, b"policy"),
        c::Setting::Model(_)
        | c::Setting::Worker(_)
        | c::Setting::Provider(_)
        | c::Setting::Application { .. }
        | c::Setting::ProjectPolicy { .. }
        | c::Setting::Rules
        | c::Setting::Limits => (0, b"item"),
    };
    if number <= c::STOCK_NUMBERS {
        out.put(b" keeps the stock's name");
    } else {
        out.put(b"'s name is taken, by a stock ");
        out.put(kind);
        out.put(b" or another of your own");
    }
}

#[must_use]
pub const fn fault_word(fault: c::SettingFault) -> &'static [u8] {
    match fault {
        c::SettingFault::Shape => b"shape",
        c::SettingFault::Count => b"count",
        c::SettingFault::Reference => b"reference",
        c::SettingFault::Rules => b"rules",
        c::SettingFault::Budget => b"budget",
        c::SettingFault::Grace => b"grace",
        c::SettingFault::Judged => b"refused by its owner",
        c::SettingFault::Owner => b"owner",
        c::SettingFault::Linked => b"linked: stop it first",
        c::SettingFault::Accounts => b"provider still has accounts: remove its accounts first",
        c::SettingFault::Range => b"range",
        c::SettingFault::Cadence => b"cadence",
        c::SettingFault::Name => b"name",
    }
}

/// Render an inventory row's item name separately from its key and shown title.
pub fn inventory_name_text(name: Option<&[u8]>, out: &mut Text) {
    if let Some(name) = name {
        out.put(b", name \"");
        out.words(name);
        out.put(b"\"");
    }
}

fn inventory_text(document: &c::SettingsDocument, out: &mut Text) {
    out.put(b"newest revision ");
    out.number(u64::from(document.newest));
    out.put(b"\nsettings:\n");
    for line in &document.settings {
        out.put(b"  ");
        setting_text(line.setting, out);
        if let Some(shown) = &line.shown {
            out.put(b" \"");
            out.words(shown.bytes());
            out.put(b"\"");
        }
        out.put(b": ");
        match line.follows {
            c::SettingFollows::Overlay => out.put(b"overlay"),
            c::SettingFollows::Default => {
                out.put(b"default");
                if let Some(last) = line.last
                    && last != 0
                {
                    out.put(b", last changed in revision ");
                    out.number(u64::from(last));
                }
            }
            c::SettingFollows::Change => {
                out.put(b"changed in revision ");
                if let Some(last) = line.last {
                    out.number(u64::from(last));
                }
            }
        }
        inventory_name_text(line.name.as_deref(), out);
        out.put(b"\n");
    }
    out.put(b"held revisions:\n");
    for held in &document.held {
        out.put(b"  ");
        head_text(&held.head, out);
        out.put(b"    live tasks: ");
        out.number(u64::from(held.holders));
        out.put(b"\n");
    }
    out.put(b"pending proposals:\n");
    for p in &document.pending {
        out.put(b"  ");
        proposal_text(c::ProposalKey { proposer: p.proposer, number: u64::from(p.number) }, out);
        out.put(b"\n");
    }
}

fn revision_text(answer: &c::RevisionAnswer, requested: u64, limits: &Limits, out: &mut Text) {
    match answer {
        c::RevisionAnswer::Revision(document) => {
            head_text(&document.head, out);
            let mut overrides = skein_lib::List::uncapped();
            for item in &document.items {
                out.put(b"  ");
                setting_text(item.setting, out);
                out.put(b": ");
                match &item.edit {
                    c::RevisionEdit::Set(set) => {
                        out.put(b"set\n");
                        if limit_values(item.setting, &set.value).is_some() {
                            overrides.push((item.setting, set.value.clone())).expect("revision limit kinds");
                        } else {
                            named_value_text(item.setting, &set.value, None, limits, out);
                        }
                    }
                    c::RevisionEdit::TooLarge(size) => {
                        revision_size_text(item.setting, document.head.number, size, out);
                    }
                    c::RevisionEdit::Application(edit) => sized_edit_text(edit, out),
                    c::RevisionEdit::Removed => out.put(b"removed\n"),
                    c::RevisionEdit::Reset => out.put(b"reset\n"),
                }
                replaced_text(item.setting, &item.replaced, limits, out);
            }
            limits_text(overrides.as_slice(), out);
        }
        c::RevisionAnswer::Forgotten(f) => {
            out.put(b"revision ");
            out.number(requested);
            out.put(b" is forgotten; the oldest kept is revision ");
            out.number(u64::from(f.oldest));
            out.put(b"\n");
        }
        c::RevisionAnswer::Unknown => out.put(b"unknown revision\n"),
    }
}

fn historical_setting(setting: c::Setting) -> bool {
    match setting {
        c::Setting::Charter(_) | c::Setting::Application { .. } => true,
        c::Setting::Provider(_)
        | c::Setting::Worker(_)
        | c::Setting::Model(_)
        | c::Setting::Template(_)
        | c::Setting::Policy(_)
        | c::Setting::Rules
        | c::Setting::Limits
        | c::Setting::ProjectPolicy { .. } => false,
    }
}

fn revision_size_text(setting: c::Setting, revision: u32, size: &c::Size, out: &mut Text) {
    out.put(b"too large, ");
    out.number(size.bytes);
    if let c::Setting::ProjectPolicy { .. } | c::Setting::Application { kind: 2 | 4 | 5 | 6, .. } = setting {
        out.put(b" bytes\n");
        return;
    }
    if historical_setting(setting) {
        out.put(b" bytes; read with settings show ");
    } else {
        out.put(b" bytes; read current value with settings show ");
    }
    revision_read_text(setting, revision, out);
    out.put(b"\n");
}

fn revision_read_text(setting: c::Setting, revision: u32, out: &mut Text) {
    setting_text(setting, out);
    if historical_setting(setting) {
        out.put(b" --revision ");
        out.number(u64::from(revision));
    }
}

fn encode_revision_read(setting: c::Setting, revision: u32, out: &mut Encoder) {
    let mut measure = Text::measure();
    measure.put(b"settings show ");
    revision_read_text(setting, revision, &mut measure);
    let mut text = Text::writing_exact(measure);
    text.put(b"settings show ");
    revision_read_text(setting, revision, &mut text);
    out.key(b"read");
    out.string(&text.finish());
}

fn replaced_text(setting: c::Setting, replaced: &c::RevisionReplaced, limits: &Limits, out: &mut Text) {
    out.put(b"    was: ");
    match replaced {
        c::RevisionReplaced::Value(set) => named_value_text(setting, &set.value, None, limits, out),
        c::RevisionReplaced::TooLarge(size) => {
            out.put(b"too large, ");
            out.number(size.bytes);
            out.put(b" bytes\n");
        }
        c::RevisionReplaced::Application { size } => {
            out.number(u64::from(*size));
            out.put(b" bytes\n");
        }
        c::RevisionReplaced::Default => out.put(b"default\n"),
        c::RevisionReplaced::Removed => out.put(b"removed\n"),
        c::RevisionReplaced::NotOffered => out.put(b"not offered\n"),
    }
}

fn encode_inventory(document: &c::SettingsDocument, out: &mut Encoder) {
    out.key(b"newest");
    out.unsigned(u64::from(document.newest));
    out.key(b"settings");
    out.array_start();
    for line in &document.settings {
        out.object_start();
        out.key(b"setting");
        encode_setting(line.setting, out);
        values::encode_setting_name(line.name.as_deref(), out);
        out.key(b"shown");
        match &line.shown {
            Some(shown) => values::encode_document_text(shown, out),
            None => out.null(),
        }
        out.key(b"follows");
        out.string(match line.follows {
            c::SettingFollows::Overlay => b"overlay",
            c::SettingFollows::Default => b"default",
            c::SettingFollows::Change => b"change",
        });
        out.key(b"last");
        match line.last {
            Some(last) => out.unsigned(u64::from(last)),
            None => out.null(),
        }
        out.object_end();
    }
    out.array_end();
    out.key(b"held");
    out.array_start();
    for held in &document.held {
        out.object_start();
        out.key(b"head");
        encode_head(&held.head, out);
        out.key(b"holders");
        out.unsigned(u64::from(held.holders));
        out.object_end();
    }
    out.array_end();
    out.key(b"pending");
    out.array_start();
    for p in &document.pending {
        out.object_start();
        out.key(b"proposal");
        let mut measured = Text::measure();
        proposal_text(c::ProposalKey { proposer: p.proposer, number: u64::from(p.number) }, &mut measured);
        let mut write = Text::writing_exact(measured);
        proposal_text(c::ProposalKey { proposer: p.proposer, number: u64::from(p.number) }, &mut write);
        out.string(&write.finish());
        out.object_end();
    }
    out.array_end();
}

fn encode_revision(answer: &c::RevisionAnswer, out: &mut Encoder) {
    match answer {
        c::RevisionAnswer::Revision(document) => {
            out.key(b"head");
            encode_head(&document.head, out);
            out.key(b"items");
            out.array_start();
            for item in &document.items {
                out.object_start();
                out.key(b"setting");
                encode_setting(item.setting, out);
                match &item.edit {
                    c::RevisionEdit::Set(set) => {
                        out.key(if let c::SettingValue::Overlay(_) = &set.value { b"overlay" } else { b"set" });
                        encode_named_value(item.setting, &set.value, out);
                    }
                    c::RevisionEdit::TooLarge(size) => {
                        out.key(b"too_large");
                        out.unsigned(size.bytes);
                        if let c::Setting::Application { kind, .. } = item.setting
                            && !retired_project_kind(kind)
                        {
                            encode_revision_read(item.setting, document.head.number, out);
                        }
                    }
                    c::RevisionEdit::Application(edit) => {
                        out.key(b"application");
                        encode_sized_edit(edit, out);
                    }
                    c::RevisionEdit::Removed => {
                        out.key(b"edit");
                        out.string(b"removed");
                    }
                    c::RevisionEdit::Reset => {
                        out.key(b"edit");
                        out.string(b"reset");
                    }
                }
                out.key(b"replaced");
                encode_replaced(item.setting, &item.replaced, out);
                out.object_end();
            }
            out.array_end();
        }
        c::RevisionAnswer::Forgotten(f) => {
            out.key(b"forgotten");
            out.object_start();
            out.key(b"oldest");
            out.unsigned(u64::from(f.oldest));
            out.object_end();
        }
        c::RevisionAnswer::Unknown => {
            out.key(b"unknown");
            out.boolean(true);
        }
    }
}

fn encode_replaced(setting: c::Setting, replaced: &c::RevisionReplaced, out: &mut Encoder) {
    match replaced {
        c::RevisionReplaced::Value(set) => {
            out.object_start();
            out.key(b"set");
            encode_named_value(setting, &set.value, out);
            out.object_end();
        }
        c::RevisionReplaced::TooLarge(size) => {
            out.object_start();
            out.key(b"too_large");
            out.unsigned(size.bytes);
            out.object_end();
        }
        c::RevisionReplaced::Application { size } => {
            out.object_start();
            out.key(b"application");
            out.unsigned(u64::from(*size));
            out.object_end();
        }
        c::RevisionReplaced::Default => out.string(b"default"),
        c::RevisionReplaced::Removed => out.string(b"removed"),
        c::RevisionReplaced::NotOffered => out.string(b"not_offered"),
    }
}

fn sized_edit_text(edit: &c::SizedEdit, out: &mut Text) {
    match edit {
        c::SizedEdit::Set { size } => {
            out.put(b"set, ");
            out.number(u64::from(*size));
            out.put(b" bytes\n");
        }
        c::SizedEdit::Remove => out.put(b"removed\n"),
        c::SizedEdit::Reset => out.put(b"reset to default\n"),
    }
}
fn application_text(state: &c::ApplicationState, out: &mut Text) {
    match state.follows {
        c::ApplicationFollows::Default => out.put(b"default"),
        c::ApplicationFollows::Changed { revision } => {
            out.put(b"changed at revision ");
            out.number(u64::from(revision));
        }
        c::ApplicationFollows::Removed { revision } => {
            out.put(b"removed at revision ");
            out.number(u64::from(revision));
        }
    }
    out.put(b", ");
    out.number(u64::from(state.size));
    out.put(b" bytes\n");
}
fn encode_sized_edit(edit: &c::SizedEdit, out: &mut Encoder) {
    match edit {
        c::SizedEdit::Set { size } => {
            out.object_start();
            out.key(b"set");
            out.unsigned(u64::from(*size));
            out.object_end();
        }
        c::SizedEdit::Remove => out.string(b"removed"),
        c::SizedEdit::Reset => out.string(b"reset"),
    }
}
fn encode_application(state: &c::ApplicationState, out: &mut Encoder) {
    out.object_start();
    out.key(b"follows");
    match state.follows {
        c::ApplicationFollows::Default => out.string(b"default"),
        c::ApplicationFollows::Changed { revision } => {
            out.string(b"change");
            out.key(b"revision");
            out.unsigned(u64::from(revision));
        }
        c::ApplicationFollows::Removed { revision } => {
            out.string(b"removed");
            out.key(b"revision");
            out.unsigned(u64::from(revision));
        }
    }
    out.key(b"size");
    out.unsigned(u64::from(state.size));
    out.key(b"charters");
    out.array_start();
    for &charter in &state.charters {
        out.unsigned(u64::from(charter));
    }
    out.array_end();
    out.object_end();
}

/// Render the member, supplied scalar and the rule carried by the settings check.
pub fn setting_detail(detail: &c::SettingDetail, out: &mut Text) {
    use c::SettingMember as M;
    if detail.member != M::StoredPolicy {
        out.put(b"; documents");
    }
    match detail.member {
        M::Documents | M::StoredPolicy => {}
        M::NameSegments | M::NameSegmentBytes | M::Path | M::Heading | M::Connector => {
            out.put(b"[");
            out.number(u64::from(detail.document));
            out.put(b"]");
        }
    }
    let (member, limit) = match detail.member {
        M::Documents => (b"".as_slice(), b"tasks.charter_documents".as_slice()),
        M::NameSegments => (b".name".as_slice(), b"authority.segments".as_slice()),
        M::NameSegmentBytes => (b".name".as_slice(), b"authority.segment_bytes".as_slice()),
        M::Path => (b".path".as_slice(), b"bytes".as_slice()),
        M::Heading => (b".heading".as_slice(), b"bytes".as_slice()),
        M::Connector => (b".connector".as_slice(), b"".as_slice()),
        M::StoredPolicy => (b"; stored policy".as_slice(), b"root.journal.run_bytes".as_slice()),
    };
    out.put(member);
    if detail.member == M::NameSegmentBytes {
        out.put(b"[");
        out.number(u64::from(detail.segment));
        out.put(b"]");
    }
    out.put(b": supplied ");
    out.number(u64::from(detail.supplied));
    match detail.rule {
        c::SettingRule::Registered => out.put(b"; connector must be registered"),
        c::SettingRule::Maximum | c::SettingRule::Minimum => {
            out.put(match detail.rule {
                c::SettingRule::Maximum => b"; maximum ",
                c::SettingRule::Minimum => b"; minimum ",
                c::SettingRule::Registered => unreachable!("registration rendered separately"),
            });
            out.put(limit);
            out.put(b" ");
            out.number(u64::from(detail.bound));
        }
    }
}

/// Encode a known application value, or mark a retired one without reading it.
pub fn application_value(kind: u32, bytes: &[u8], out: &mut Encoder) -> bool {
    if retired_project_kind(kind) {
        out.string(b"retired");
        return true;
    }
    crate::kinds::render(kind, bytes, out)
}
/// Render retired values, limit overrides and named owners in words.
pub fn application_value_text(kind: u32, bytes: &[u8], out: &mut Text) -> bool {
    if retired_project_kind(kind) {
        out.put(b"retired");
        return true;
    }
    if kind == 14 || kind == 15 {
        return crate::kinds::named_owners_text(kind, bytes, out);
    }
    if kind == 22 {
        let Some(values) = crate::kinds::limits::decoded(bytes) else { return false };
        for (at, value) in values.iter().enumerate() {
            if at != 0 {
                out.put(b"\n");
            }
            limit_line(value, out);
        }
        return true;
    }
    false
}

fn overlay_marks(overlay: &c::Overlay, out: &mut Text) {
    out.put(b"overlay replaces: ");
    let mut any = false;
    for field in crate::fields::members(crate::fields::Shape::Charter) {
        if overlay.replaces(field.name) {
            if any {
                out.put(b", ");
            }
            any = true;
            out.put(field.name);
        }
    }
    if !any {
        out.put(b"nothing");
    }
    out.put(b"\noverlay adds: ");
    if overlay.instructions.bytes().is_empty() {
        out.put(b"no instructions");
    } else {
        out.number(skein_lib::len_u64(overlay.instructions.bytes().len()));
        out.put(b" bytes of instructions");
    }
    out.put(b"\n");
}

fn limit_line(value: &c::Override, out: &mut Text) {
    crate::kinds::limits::line(value, out);
}

/// The two disjoint kinds read as one list by name, with their origin retained
/// (protocol/configuration/limit-settings.md, 2.4).
#[must_use]
pub fn limit_values(setting: c::Setting, value: &c::SettingValue) -> Option<alloc::boxed::Box<[c::Override]>> {
    match setting {
        c::Setting::Limits => match value {
            c::SettingValue::Limits(values) => Some(values.clone()),
            c::SettingValue::Application(_)
            | c::SettingValue::Charter(_)
            | c::SettingValue::Overlay(_)
            | c::SettingValue::Worker(_)
            | c::SettingValue::Provider(_)
            | c::SettingValue::Model(_)
            | c::SettingValue::Template(_)
            | c::SettingValue::Policy(_)
            | c::SettingValue::Rules(_) => None,
        },
        c::Setting::Application { kind: 22, .. } => match value {
            c::SettingValue::Application(bytes) => crate::kinds::limits::decoded(bytes),
            c::SettingValue::Limits(_)
            | c::SettingValue::Charter(_)
            | c::SettingValue::Overlay(_)
            | c::SettingValue::Worker(_)
            | c::SettingValue::Provider(_)
            | c::SettingValue::Model(_)
            | c::SettingValue::Template(_)
            | c::SettingValue::Policy(_)
            | c::SettingValue::Rules(_) => None,
        },
        c::Setting::Charter(_)
        | c::Setting::Template(_)
        | c::Setting::Worker(_)
        | c::Setting::Provider(_)
        | c::Setting::Model(_)
        | c::Setting::Policy(_)
        | c::Setting::Rules
        | c::Setting::ProjectPolicy { .. }
        | c::Setting::Application { .. } => None,
    }
}

pub fn limits_text(values: &[(c::Setting, c::SettingValue)], out: &mut Text) {
    let mut ordered = skein_lib::Map::uncapped();
    for (setting, value) in values {
        let Some(overrides) = limit_values(*setting, value) else { continue };
        let kind: &[u8] = if *setting == c::Setting::Limits { b"limits" } else { b"temper-limits" };
        for value in overrides {
            ordered.insert((value.name.clone(), kind), value).expect("bounded override lists");
        }
    }
    for ((_, kind), value) in &ordered {
        limit_line(value, out);
        out.put(b" [");
        out.put(kind);
        out.put(b"]\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_fault_words_the_setting_and_its_range() {
        for (number, expected) in [
            (2, "template 2 keeps the stock's name"),
            (33, "template 33's name is taken, by a stock template or another of your own"),
        ] {
            let setting = c::Setting::Template(c::SettingNumber { number });
            let mut measured = Text::measure();
            setting_fault(setting, c::SettingFault::Name, &mut measured);
            let mut line = Text::writing_exact(measured);
            setting_fault(setting, c::SettingFault::Name, &mut line);
            assert_eq!(line.finish().as_ref(), expected.as_bytes());
        }
    }
}
