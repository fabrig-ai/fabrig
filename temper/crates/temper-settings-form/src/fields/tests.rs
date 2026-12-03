use super::{Bound, Choice, FIELDS, FORMS, Field, Form, Limit, Shape, Value, Width, Word, form, members, resolve};
use crate::Limits;
use alloc::boxed::Box;
use skein_json::writer::{Encoder, Limits as JsonLimits};
use skein_lib::List;

// T1 names every decoder shape, including the alternative-only objects.
const SHAPES: [Shape; 102] = [
    Shape::File,
    Shape::Item,
    Shape::Setting,
    Shape::Charter,
    Shape::Overlay,
    Shape::CharterPart,
    Shape::Document,
    Shape::Model,
    Shape::SettingSpeed,
    Shape::Catalogue,
    Shape::Provider,
    Shape::ProviderSources,
    Shape::ProviderRegistration,
    Shape::ProviderEndpoint,
    Shape::ProviderAddress,
    Shape::ProviderHeader,
    Shape::Worker,
    Shape::Wake,
    Shape::WakeRule,
    Shape::WakeBatch,
    Shape::Template,
    Shape::Symbol,
    Shape::Text,
    Shape::Executor,
    Shape::Contract,
    Shape::Approval,
    Shape::Part,
    Shape::Key,
    Shape::Report,
    Shape::Verdict,
    Shape::Choice,
    Shape::ChoiceField,
    Shape::Change,
    Shape::Budget,
    Shape::AsAllowed,
    Shape::Deadline,
    Shape::Flags,
    Shape::EndedBy,
    Shape::Closer,
    Shape::Llm,
    Shape::LlmLater,
    Shape::ModelEffort,
    Shape::Policy,
    Shape::Role,
    Shape::TemplateOverride,
    Shape::Permission,
    Shape::Rules,
    Shape::Implication,
    Shape::Authority,
    Shape::Models,
    Shape::Grant,
    Shape::Pattern,
    Shape::Last,
    Shape::Delegation,
    Shape::Delegate,
    Shape::Resource,
    Shape::Requirement,
    Shape::Judge,
    Shape::Guard,
    Shape::Observed,
    Shape::LandingRule,
    Shape::LandingGate,
    Shape::LandingApproval,
    Shape::LandingPattern,
    Shape::LandingLast,
    Shape::ForgeCharter,
    Shape::TemplateGoal,
    Shape::Dependency,
    Shape::Follow,
    Shape::FollowSource,
    Shape::FollowTarget,
    Shape::FollowOwner,
    Shape::FollowCheck,
    Shape::ProjectWays,
    Shape::ProjectQuestions,
    Shape::ProjectClasses,
    Shape::ClassItem,
    Shape::PathSet,
    Shape::CharterWords,
    Shape::ProjectWords,
    Shape::ProjectLanding,
    Shape::LandingFlakes,
    Shape::RepairSettings,
    Shape::RepairGoalSettings,
    Shape::ProjectGates,
    Shape::LandingCombineSettings,
    Shape::RepositoryGatesSettings,
    Shape::GateCheckSettings,
    Shape::GateReportSettings,
    Shape::TierCheckSettings,
    Shape::Welcome,
    Shape::ProjectAreas,
    Shape::ProjectTriager,
    Shape::Area,
    Shape::AreaOwner,
    Shape::Agents,
    Shape::AgentProfile,
    Shape::AgentEndpoints,
    Shape::AgentLimits,
    Shape::Limits,
    Shape::TemperLimits,
    Shape::LimitOverride,
];
fn kinds() -> &'static [Word] {
    for field in members(Shape::Setting) {
        if field.name == b"kind" {
            let Value::Words(words) = field.value else {
                unreachable!("kind words");
            };
            return words;
        }
    }
    unreachable!("setting has kind")
}

fn index(shape: Shape) -> usize {
    for (index, candidate) in SHAPES.iter().enumerate() {
        if *candidate == shape {
            return index;
        }
    }
    unreachable!("all shapes named")
}
fn reaches(value: &Value, seen: &[bool; SHAPES.len()]) -> bool {
    match value {
        Value::Shape(shape) => seen[index(*shape)],
        Value::Setting => {
            for kind in kinds() {
                if seen[index(super::shape_of_kind(kind.word).expect("kind"))] {
                    return true;
                }
            }
            false
        }
        Value::Integer(_)
        | Value::CharterOwner
        | Value::Nanoseconds
        | Value::Time
        | Value::Boolean
        | Value::Text(_)
        | Value::Hex(_)
        | Value::Words(_) => false,
    }
}
fn routes(target: Shape) -> [bool; SHAPES.len()] {
    let mut seen = [false; SHAPES.len()];
    seen[index(target)] = true;
    for _ in &SHAPES {
        let mut changed = false;
        for field in &FIELDS {
            if !seen[index(field.shape)] && reaches(&field.value, &seen) {
                seen[index(field.shape)] = true;
                changed = true;
            }
        }
        for form in &FORMS {
            if let Choice::List { item, .. } = form.choice
                && seen[index(item)]
                && !seen[index(form.shape)]
            {
                seen[index(form.shape)] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    seen
}

#[test]
fn ending_fields_describe_the_words_and_the_closers_procedure() {
    let ending = resolve(b"flags.ended_by").expect("ending field");
    let Value::Shape(ending) = ending.value else { panic!("ending has a word-or-object shape") };
    let Choice::One { words } = form(ending).choice else { panic!("one ending choice") };
    assert_eq!(words.len(), 3);
    for (word, expected) in words.iter().zip([b"result".as_slice(), b"requester", b"standing"]) {
        assert_eq!(word.word, expected);
    }
    let variants = members(ending);
    assert_eq!(variants.len(), 1);
    let variant = variants.first().expect("closer variant");
    assert_eq!(variant.name, b"closer");
    let Value::Shape(closer) = variant.value else { panic!("closer has procedure fields") };
    assert_eq!(members(closer).len(), 2);
    for (field, (name, width)) in
        members(closer).iter().zip([(b"connector".as_slice(), Width::U16), (b"code".as_slice(), Width::U32)])
    {
        assert_eq!(field.name, name);
        let Value::Integer(found) = field.value else { panic!("procedure number") };
        assert_eq!(found, width);
        assert!(field.list.is_none());
        assert!(!field.null);
    }
}

#[test]
fn every_shape_has_one_form_and_is_reached_from_the_file() {
    let mut counts = [0_u32; SHAPES.len()];
    let mut next = 0;
    for form in &FORMS {
        counts[index(form.shape)] += 1;
        let fields = members(form.shape);
        for (at, field) in fields.iter().enumerate() {
            assert!(same(field, FIELDS.get(next).expect("field in table")), "FIELDS follows FORMS");
            next += 1;
            for earlier in &fields[..at] {
                assert_ne!(earlier.name, field.name, "unique member");
            }
        }
        if let Choice::One { words } = form.choice {
            assert!(words.len() + fields.len() >= 2, "a choice has alternatives");
        }
        assert!(routes(form.shape)[index(Shape::File)], "{:?} is reachable", form.shape);
    }
    assert_eq!(counts, [1; SHAPES.len()], "exactly one form per shape");
    assert_eq!(next, FIELDS.len(), "every field grouped under its form");
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Edit {
    Base,
    Alternative(Shape, usize),
    Word(&'static Field, usize),
    Null(&'static Field),
    Omit(&'static Field),
}
fn target(edit: Edit) -> Shape {
    match edit {
        Edit::Base => Shape::File,
        Edit::Alternative(shape, _) => shape,
        Edit::Word(field, _) | Edit::Null(field) | Edit::Omit(field) => field.shape,
    }
}
fn same(a: &Field, b: &Field) -> bool {
    core::ptr::eq(a, b)
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Shape(Shape),
    Field(&'static Field),
    Value(&'static Value),
    EndObject,
    EndArray,
}

fn alternative(shape: Shape, edit: Edit, route: &[bool; SHAPES.len()]) -> usize {
    if let Edit::Alternative(chosen, index) = edit
        && chosen == shape
    {
        return index;
    }
    for (index, field) in members(shape).iter().enumerate() {
        if reaches(&field.value, route) {
            return index;
        }
    }
    0
}
fn omitted(field: &Field, edit: Edit, changed: &mut bool) -> bool {
    if let Edit::Omit(chosen) = edit
        && same(field, chosen)
        && !*changed
    {
        *changed = true;
        return true;
    }
    false
}
#[expect(clippy::too_many_lines, reason = "one schema walk writes the field-specific fixtures")]
fn emit(kind: &[u8], edit: Edit, route: &[bool; SHAPES.len()], changed: &mut bool, out: &mut Encoder) {
    // Each pending object contributes at most its members and two closing
    // markers. The decoder's JSON depth bound is 32.
    const STACK: usize = FIELDS.len() + 2 * 32;
    // A shape can recur through Every objects, but no path is recursive.
    // At most a full member expansion at each of the decoder's 32 levels.
    const STEPS: usize = FIELDS.len() * FIELDS.len() * 32;
    let mut stack = List::with_capacity(u32::try_from(STACK).expect("schema bound"));
    stack.push(Action::Shape(Shape::Item)).expect("stack room");
    for _ in 0..STEPS {
        let Some(action) = stack.last().copied() else {
            return;
        };
        stack.truncate(stack.len().checked_sub(1).expect("stack not empty"));
        match action {
            Action::EndObject => out.object_end(),
            Action::EndArray => out.array_end(),
            Action::Shape(shape) => {
                let fields = members(shape);
                let selected = match form(shape).choice {
                    Choice::Every => None,
                    Choice::List { item, .. } => {
                        out.array_start();
                        stack.push(Action::EndArray).expect("schema stack bound");
                        stack.push(Action::Shape(item)).expect("schema stack bound");
                        continue;
                    }
                    Choice::Text => {
                        out.string(b"words");
                        continue;
                    }
                    Choice::Number => {
                        out.unsigned(1);
                        continue;
                    }
                    Choice::One { words } => {
                        let at = alternative(shape, edit, route);
                        if shape == target(edit) {
                            *changed = true;
                        }
                        if at >= fields.len()
                            && let Some(word) = words.get(at.saturating_sub(fields.len()))
                        {
                            out.string(word.word);
                            continue;
                        }
                        Some(at)
                    }
                };
                out.object_start();
                stack.push(Action::EndObject).expect("schema stack bound");
                for (at, field) in fields.iter().enumerate().rev() {
                    if let Some(selected) = selected
                        && at != selected
                    {
                        continue;
                    }
                    if shape == Shape::Item {
                        let overlay = kind == b"charter" && target(edit) == Shape::Overlay;
                        let edit_only = match edit {
                            Edit::Word(chosen, _) => chosen.shape == Shape::Item && chosen.name == b"edit",
                            Edit::Base | Edit::Alternative(..) | Edit::Null(_) | Edit::Omit(_) => false,
                        };
                        let selected = if overlay {
                            b"overlay".as_slice()
                        } else if edit_only && kind != b"project-policy" {
                            b"edit".as_slice()
                        } else {
                            b"set".as_slice()
                        };
                        if field.name != b"setting" && field.name != selected {
                            continue;
                        }
                    }
                    // The earlier template form takes `name` as display text without `shown`.
                    if shape == Shape::Template
                        && field.name == b"name"
                        && let Edit::Omit(chosen) = edit
                        && chosen.shape == Shape::Template
                        && chosen.name == b"shown"
                    {
                        continue;
                    }
                    if shape == Shape::Overlay && field.name == b"charters" {
                        continue;
                    }
                    if shape == Shape::Setting
                        && field.name == b"project"
                        && kind != b"landing-rule"
                        && kind != b"project-policy"
                        && kind != b"project-ways"
                        && kind != b"project-questions"
                        && kind != b"project-classes"
                        && kind != b"project-words"
                        && kind != b"project-landing"
                        && kind != b"project-gates"
                        && kind != b"project-areas"
                        && kind != b"project-triager"
                        && kind != b"follow"
                        && kind != b"dependency"
                    {
                        continue;
                    }
                    if shape == Shape::Setting
                        && field.name == b"number"
                        && [
                            b"rules".as_slice(),
                            b"agents",
                            b"welcome",
                            b"limits",
                            b"temper-limits",
                            b"project-policy",
                            b"project-ways",
                            b"project-questions",
                            b"project-classes",
                            b"project-words",
                            b"project-landing",
                            b"project-gates",
                            b"project-areas",
                            b"project-triager",
                        ]
                        .contains(&kind)
                    {
                        continue;
                    }
                    if shape == Shape::ProviderAddress && field.name == b"socket" {
                        continue;
                    }
                    if (shape == Shape::ProviderEndpoint || shape == Shape::ProviderRegistration)
                        && [b"server_name".as_slice(), b"trust"].contains(&field.name)
                        && let Edit::Word(chosen, at) = edit
                        && chosen.shape == shape
                        && chosen.name == b"transport"
                        && at == 1
                    {
                        continue;
                    }
                    if shape == Shape::ClassItem {
                        if field.name == b"set" {
                            continue;
                        }
                        // Other kinds are valid only without the repair marker.
                        if field.name == b"act"
                            && let Edit::Word(chosen, at) = edit
                            && chosen.shape == shape
                            && chosen.name == b"kind"
                            && let Value::Words(words) = chosen.value
                            && words[at].word != b"findings"
                        {
                            continue;
                        }
                    }
                    stack.push(Action::Field(field)).expect("schema stack bound");
                }
            }
            Action::Field(field) => {
                if omitted(field, edit, changed) {
                    continue;
                }
                out.key(field.name);
                if field.shape == Shape::Setting && field.name == b"kind" {
                    out.string(kind);
                    continue;
                }
                match edit {
                    Edit::Null(chosen) if same(field, chosen) => {
                        *changed = true;
                        out.null();
                        continue;
                    }
                    Edit::Word(chosen, at) if same(field, chosen) => {
                        let Value::Words(words) = field.value else {
                            unreachable!("word field");
                        };
                        *changed = true;
                        if field.list.is_some() {
                            out.array_start();
                        }
                        out.string(words[at].word);
                        if field.list.is_some() {
                            out.array_end();
                        }
                        continue;
                    }
                    Edit::Base | Edit::Alternative(..) | Edit::Null(_) | Edit::Word(..) | Edit::Omit(_) => {}
                }
                if field.list.is_some() {
                    out.array_start();
                    stack.push(Action::EndArray).expect("schema stack bound");
                }
                if field.shape == Shape::Worker && field.name == b"digest" {
                    out.string(b"0000000000000000000000000000000000000000000000000000000000000000");
                } else if field.shape == Shape::Document && field.name == b"repository" {
                    out.string(b"owner/name");
                } else if field.shape == Shape::ClassItem && field.name == b"kind" {
                    out.string(b"findings");
                } else if field.shape == Shape::ProjectLanding && field.name == b"copy_idle_ask_seconds" {
                    out.unsigned(3_600);
                } else {
                    stack.push(Action::Value(&field.value)).expect("schema stack bound");
                }
            }
            Action::Value(value) => match value {
                Value::Integer(_) | Value::CharterOwner | Value::Nanoseconds | Value::Time => out.unsigned(1),
                Value::Boolean => out.boolean(false),
                Value::Text(_) => out.string(b"x"),
                Value::Hex(_) => out.string(b"00"),
                Value::Words(words) => out.string(words[0].word),
                Value::Shape(shape) => stack.push(Action::Shape(*shape)).expect("schema stack bound"),
                Value::Setting => {
                    stack.push(Action::Shape(super::shape_of_kind(kind).expect("kind"))).expect("schema stack bound");
                }
            },
        }
    }
    unreachable!("schema expansion finishes within its bound")
}
fn file(edit: Edit, out: &mut Encoder) -> bool {
    let mut changed = false;
    out.object_start();
    let items = &members(Shape::File)[0];
    if !omitted(items, edit, &mut changed) {
        out.key(items.name);
        out.array_start();
        let route = routes(target(edit));
        for kind in kinds() {
            emit(kind.word, edit, &route, &mut changed, out);
        }
        out.array_end();
    }
    out.object_end();
    changed
}
pub(crate) fn generated(edit: Edit) -> (Box<[u8]>, bool) {
    let limits = JsonLimits { depth: 32, length: u32::try_from(Limits::standard().ask_bytes).expect("file bound") };
    let mut measure = Encoder::measure(&limits);
    file(edit, &mut measure);
    let mut out = Encoder::write(measure.measured().expect("generated file fits"), &limits);
    let changed = file(edit, &mut out);
    (out.finish(), changed)
}
fn decodes(edit: Edit) {
    let (bytes, changed) = generated(edit);
    if !matches_base(edit) {
        assert!(changed, "generated file reaches {edit:?}");
    }
    let result = crate::file::decode(&bytes, &Limits::standard());
    assert!(result.is_ok(), "{edit:?}: {result:?}");
}
fn matches_base(edit: Edit) -> bool {
    match edit {
        Edit::Base => true,
        Edit::Alternative(..) | Edit::Word(..) | Edit::Null(_) | Edit::Omit(_) => false,
    }
}

fn optional_provider(field: &Field) -> bool {
    (field.shape == Shape::Provider
        && [b"endpoint".as_slice(), b"direct", b"manage_usage", b"keep", b"drop", b"withdrawn"].contains(&field.name))
        || field.shape == Shape::ProviderSources
        || (field.shape == Shape::ProviderRegistration
            && [b"name_hint".as_slice(), b"revocation", b"resource", b"redirect_port", b"trust"].contains(&field.name))
        || (field.shape == Shape::ProviderEndpoint && [b"program".as_slice(), b"trust"].contains(&field.name))
        || field.shape == Shape::ProviderAddress
}
fn optional_setting_name(field: &Field) -> bool {
    field.name == b"name" && [Shape::Charter, Shape::Template, Shape::Policy].contains(&field.shape)
}

fn optional_model_speed(field: &Field) -> bool {
    (field.shape == Shape::Model && [b"speeds".as_slice(), b"speed"].contains(&field.name))
        || (field.shape == Shape::ModelEffort && field.name == b"speed")
        || (field.shape == Shape::SettingSpeed && [b"also".as_slice(), b"cache_write_price"].contains(&field.name))
}

fn optional_worker(field: &Field) -> bool {
    field.shape == Shape::Worker && [b"number".as_slice(), b"digest", b"withdrawn"].contains(&field.name)
}

fn optional_landing(field: &Field) -> bool {
    field.shape == Shape::ProjectLanding
        || (field.shape == Shape::RepairSettings && field.name != b"goal")
        || (field.shape == Shape::RepairGoalSettings && field.name == b"llm")
        || field.shape == Shape::LandingCombineSettings
        || (field.shape == Shape::RepositoryGatesSettings && [b"gates".as_slice(), b"tiers"].contains(&field.name))
        || (field.shape == Shape::GateCheckSettings
            && [b"ignored".as_slice(), b"base", b"report"].contains(&field.name))
        || (field.shape == Shape::GateReportSettings
            && [b"fuzzy".as_slice(), b"matched", b"rest"].contains(&field.name))
        || (field.shape == Shape::TierCheckSettings
            && [b"ignored".as_slice(), b"branch", b"span_ms", b"description"].contains(&field.name))
}

fn optional_follow(field: &Field) -> bool {
    (field.shape == Shape::Follow && [b"start".as_slice(), b"producer"].contains(&field.name))
        || (field.shape == Shape::FollowSource && [b"branch".as_slice(), b"paths"].contains(&field.name))
        || (field.shape == Shape::FollowTarget && field.name == b"branch")
}

#[test]
fn every_generated_file_decodes() {
    decodes(Edit::Base);
    for form in &FORMS {
        if let Choice::One { words } = form.choice {
            for at in 0..members(form.shape).len() + words.len() {
                decodes(Edit::Alternative(form.shape, at));
            }
        }
    }
    for field in &FIELDS {
        if field.null {
            decodes(Edit::Null(field));
        }
        if (field.shape == Shape::Overlay && field.name != b"charters")
            || (field.shape == Shape::Charter && field.name == b"parts")
            || (field.shape == Shape::Llm && field.name == b"later")
            || (field.shape == Shape::LlmLater && field.name == b"subagents")
            || (field.shape == Shape::ClassItem && [b"words".as_slice(), b"act"].contains(&field.name))
            || optional_setting_name(field)
            || optional_model_speed(field)
            || optional_worker(field)
            || optional_follow(field)
            || optional_landing(field)
        {
            decodes(Edit::Omit(field));
        }
        if let Value::Words(words) = field.value {
            // The kinds are already generated together; each set's shape
            // must agree with its selector. Edits select the edit-only form.
            if field.shape != Shape::Setting {
                for at in 0..words.len() {
                    decodes(Edit::Word(field, at));
                }
            }
        }
    }
}

#[test]
fn a_member_left_out_is_refused_naming_it() {
    for field in &FIELDS {
        if field.shape == Shape::Overlay
            || (field.shape == Shape::File && field.name == b"format")
            || field.shape == Shape::Item
            || (field.shape == Shape::Setting && field.name == b"project")
            || (field.shape == Shape::Template && field.name == b"resources")
            || (field.shape == Shape::LandingRule && field.name == b"sets")
            || (field.shape == Shape::Charter
                && [b"wake".as_slice(), b"tools", b"rest", b"parts"].contains(&field.name))
            || (field.shape == Shape::Llm && field.name == b"later")
            || (field.shape == Shape::LlmLater && field.name == b"subagents")
            || (field.shape == Shape::Model && field.name == b"provider")
            || (field.shape == Shape::Document && field.name == b"heading")
            || (field.shape == Shape::ClassItem && [b"set".as_slice(), b"words", b"act"].contains(&field.name))
            || optional_setting_name(field)
            || optional_model_speed(field)
            || optional_worker(field)
            || optional_provider(field)
            || optional_follow(field)
            || optional_landing(field)
        {
            continue;
        }
        if let Choice::One { .. } = form(field.shape).choice {
            continue;
        }
        let (bytes, changed) = generated(Edit::Omit(field));
        assert!(changed, "generated file reaches {field:?}");
        let why = crate::file::decode(&bytes, &Limits::standard()).expect_err("required member absent");
        let mut named = false;
        for word in why.windows(field.name.len()) {
            if word == field.name {
                named = true;
                break;
            }
        }
        assert!(named, "{field:?}: {why:?}");
    }
}

#[test]
fn a_path_resolves_through_its_shapes() {
    for (path, shape, name) in [
        (b"charter.model.name".as_slice(), Shape::Model, b"name".as_slice()),
        (b"charter.parts[].on", Shape::CharterPart, b"on"),
        (b"charter.parts[].instructions", Shape::CharterPart, b"instructions"),
        (b"template.llm.later.main.model", Shape::ModelEffort, b"model"),
        (b"template.llm.later.subagents[].effort", Shape::ModelEffort, b"effort"),
        (b"template.llm.later.subagents[].speed", Shape::ModelEffort, b"speed"),
        (b"model.name", Shape::Model, b"name"),
        (b"model.speeds[].cache_write_price", Shape::SettingSpeed, b"cache_write_price"),
        (b"template.resources[].connector", Shape::Symbol, b"connector"),
        (b"template.resources[].symbol", Shape::Symbol, b"symbol"),
        (b"landing-rule.pattern.last.exact", Shape::LandingLast, b"exact"),
        (b"landing-rule.gates[].freshness", Shape::LandingGate, b"freshness"),
        (b"landing-rule.approvals[].people", Shape::LandingApproval, b"people"),
        (b"policy.roles.authority.spend", Shape::Authority, b"spend"),
        (b"policy.roles[].authority.spend", Shape::Authority, b"spend"),
    ] {
        let field = resolve(path).expect("path resolves");
        assert_eq!((field.shape, field.name), (shape, name));
    }
    for path in [
        b"charter.nothing".as_slice(),
        b"nothing.name",
        b"charter.number.more",
        b"charter.model[].name",
        b"model",
        b"model.name.",
    ] {
        assert!(resolve(path).is_none(), "invalid path {path:?}");
    }
}

const PAGE_FORMS: [Form; 2] = [
    Form { shape: Shape::File, name: b"file", choice: Choice::Every, line: b"LINE" },
    Form {
        shape: Shape::Model,
        name: b"model",
        choice: Choice::One { words: &[Word { word: b"chosen", line: b"LINE" }] },
        line: b"",
    },
];
const PAGE_FIELDS: [Field; 14] = [
    Field { shape: Shape::File, name: b"number", value: Value::Integer(Width::U8), list: None, null: false, line: b"" },
    Field {
        shape: Shape::File,
        name: b"connector",
        value: Value::Integer(Width::U16),
        list: None,
        null: false,
        line: b"",
    },
    Field { shape: Shape::File, name: b"turns", value: Value::Integer(Width::U32), list: None, null: false, line: b"" },
    Field {
        shape: Shape::File,
        name: b"spend",
        value: Value::Integer(Width::U64),
        list: None,
        null: false,
        line: b"LINE",
    },
    Field { shape: Shape::File, name: b"waiting", value: Value::Nanoseconds, list: None, null: false, line: b"" },
    Field { shape: Shape::File, name: b"deadline", value: Value::Time, list: None, null: true, line: b"" },
    Field { shape: Shape::File, name: b"cut", value: Value::Boolean, list: None, null: false, line: b"" },
    Field {
        shape: Shape::File,
        name: b"instructions",
        value: Value::Text(Bound::Limit(Limit::DocumentTextBytes)),
        list: None,
        null: false,
        line: b"",
    },
    Field {
        shape: Shape::File,
        name: b"state",
        value: Value::Hex(Bound::Most(1_000_000)),
        list: None,
        null: false,
        line: b"",
    },
    Field {
        shape: Shape::File,
        name: b"kind",
        value: Value::Words(&[
            Word { word: b"a", line: b"LINE" },
            Word { word: b"b", line: b"" },
            Word { word: b"c", line: b"LINE" },
        ]),
        list: None,
        null: false,
        line: b"LINE",
    },
    Field {
        shape: Shape::File,
        name: b"edit",
        value: Value::Words(&[Word { word: b"removed", line: b"" }, Word { word: b"reset", line: b"" }]),
        list: None,
        null: false,
        line: b"",
    },
    Field {
        shape: Shape::File,
        name: b"hosts",
        value: Value::Words(&[Word { word: b"workers", line: b"" }]),
        list: None,
        null: false,
        line: b"",
    },
    Field {
        shape: Shape::File,
        name: b"alternatives",
        value: Value::Shape(Shape::Model),
        list: Some(Bound::Most(32)),
        null: false,
        line: b"",
    },
    Field {
        shape: Shape::Model,
        name: b"set",
        value: Value::Setting,
        list: Some(Bound::Limit(Limit::CharterAlternatives)),
        null: true,
        line: b"",
    },
];

#[test]
fn the_page_writes_each_type_as_the_table_says() {
    let page = super::render::page_of(&PAGE_FORMS, &PAGE_FIELDS, &Limits::standard(), super::formats::FORMATS);
    for expected in [
        b"# Settings fields\n\nKind: reference".as_slice(),
        b"- number:u8",
        b"- connector:u16",
        b"- turns:u32",
        b"- spend:u64;LINE",
        b"- waiting:ns",
        b"- deadline:ns since 1970 UTC|null",
        b"- cut:bool",
        b"- instructions:t[32768]",
        b"- state:h[1000000]",
        b"- kind:`a|b|c`;LINE `a`: LINE `c`: LINE",
        b"- edit:`removed|reset`",
        b"- hosts:`workers`",
        b"- alternatives:[32] model",
        b"- `chosen`:LINE",
        b"- set:[63] the value for `setting.kind`|null",
    ] {
        assert!(skein_lib::bytes::find(&page, expected).is_some(), "missing {expected:?}");
    }
}

// T2, section 3: row descriptions are at most 320 bytes; INTRO, 1,024.
const LINE_BYTES: usize = 320;
const INTRO_BYTES: usize = 1024;

#[derive(Debug)]
struct Line {
    bytes: &'static [u8],
    required: bool,
    most: usize,
}

fn lines() -> List<Line> {
    let mut count = FORMS.len().checked_add(FIELDS.len()).expect("table count").checked_add(1).expect("INTRO");
    for form in &FORMS {
        if let Choice::One { words } = form.choice {
            count = count.checked_add(words.len()).expect("choice words");
        }
    }
    for field in &FIELDS {
        if let Value::Words(words) = field.value {
            count = count.checked_add(words.len()).expect("member words");
        }
    }
    let mut lines = List::with_capacity(u32::try_from(count).expect("line count fits"));
    lines.push(Line { bytes: super::render::INTRO, required: true, most: INTRO_BYTES }).expect("counted lines");
    for form in &FORMS {
        lines.push(Line { bytes: form.line, required: true, most: LINE_BYTES }).expect("counted lines");
        if let Choice::One { words } = form.choice {
            for word in words {
                lines.push(Line { bytes: word.line, required: true, most: LINE_BYTES }).expect("counted lines");
            }
        }
    }
    for field in &FIELDS {
        lines.push(Line { bytes: field.line, required: true, most: LINE_BYTES }).expect("counted lines");
        if let Value::Words(words) = field.value {
            for word in words {
                lines.push(Line { bytes: word.line, required: false, most: LINE_BYTES }).expect("counted lines");
            }
        }
    }
    lines
}

#[test]
fn every_line_is_written_and_within_its_bounds() {
    for line in &lines() {
        if line.required {
            assert!(!line.bytes.is_empty(), "required line {line:?}");
        }
        assert!(line.bytes.len() <= line.most, "line within its bound: {line:?}");
        for byte in line.bytes {
            assert!((b' '..=b'~').contains(byte), "printable ASCII in one paragraph: {line:?}");
        }
        for forbidden in [b"jig".as_slice(), b"smith", b"skein", b".md", b"temper-"] {
            // The charter's default names jig in settings-wake-clients' required wording.
            if forbidden == b"jig" && line.bytes == resolve(b"charter.wake").expect("wake field").line {
                continue;
            }
            for word in line.bytes.windows(forbidden.len()) {
                assert!(!word.eq_ignore_ascii_case(forbidden), "forbidden word {forbidden:?}: {line:?}");
            }
        }
    }
}

fn line_paths_resolve(line: &[u8]) {
    let mut start = None;
    for (at, byte) in line.iter().enumerate() {
        if *byte != b'`' {
            continue;
        }
        match start.take() {
            None => start = Some(at.checked_add(1).expect("span start")),
            Some(start) => {
                let path = line.get(start..at).expect("code span");
                if !path.contains(&b'.') || path.contains(&b' ') {
                    continue;
                }
                for form in &FORMS {
                    if path.starts_with(form.name) && path.get(form.name.len()) == Some(&b'.') {
                        assert!(resolve(path).is_some(), "line names an unknown field {path:?}: {line:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn every_path_a_line_names_resolves() {
    for line in &lines() {
        line_paths_resolve(line.bytes);
    }
}

#[test]
fn template_resource_fields_use_the_wire_bound_and_describe_the_goal_branch() {
    let mut limits = Limits::standard();
    limits.settings.template_resources = 2;
    let resources = resolve(b"template.resources").expect("resource field");
    assert_eq!(resources.list, Some(Bound::Limit(Limit::TemplateResources)));
    assert_eq!(super::most(resources.list.expect("list"), &limits), 2);
    let page = super::page(&limits);
    for needle in [
        b"resources:[2] symbol".as_slice(),
        b"Optional, default []",
        b"Forge connector 1, symbol 1: its own goal branch",
    ] {
        let mut found = false;
        for word in page.windows(needle.len()) {
            found |= word == needle;
        }
        assert!(found, "field catalogue describes the resource contract");
    }
}

#[test]
fn overlay_members_resolve_and_optional_literals_and_directories_decode() {
    for field in members(Shape::Overlay) {
        let mut path = skein_lib::Writer::new(8 + field.name.len());
        path.put(b"overlay.").expect("prefix");
        path.put(field.name).expect("member");
        assert!(same(resolve(&path.finish()).expect("overlay member resolves"), field));
        if field.name != b"charters" {
            decodes(Edit::Omit(field));
        }
    }
    for (overlay, charter) in
        [(b"overlay.turns".as_slice(), b"charter.turns".as_slice()), (b"overlay.model", b"charter.model")]
    {
        let field = resolve(overlay).expect("replacement resolves");
        assert!(same(field, resolve(charter).expect("charter row")), "replacement shares the charter row");
    }
    for path in [b"overlay.number".as_slice(), b"overlay.wake", b"overlay.model[]"] {
        assert!(resolve(path).is_none(), "not an overlay member: {path:?}");
    }
    assert_eq!(resolve(b"overlay.model.name").expect("model row").shape, Shape::Model);
    assert_eq!(resolve(b"overlay.parts[].on").expect("parts row").shape, Shape::CharterPart);
    let directories = br#"{"items":[{"setting":{"kind":"charter","number":5},"overlay":{"charters":["."]}}]}"#;
    let items = crate::file::decode(directories, &Limits::standard()).expect("directory form");
    assert_eq!(crate::overlay::directories(&items).len(), 1);
}
