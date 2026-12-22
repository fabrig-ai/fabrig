//! An engine assignment as Smith's typed charter and the host's starting inbox.

use alloc::boxed::Box;
use jig_domain_core::{CarriedModels, brief, tasks};
use jig_domain_host as host;
use skein_lib::{List, Token, Writer, bytes};
use smith_domain_run as run;
use temper_engine_domain_boundary::{Assignment, BriefBody, BriefKind, BriefSection, ForgeBriefKind};

#[doc(hidden)]
pub mod start_schema;
pub mod tools;
use tools::WorkTools;

#[cfg(test)]
mod tests;

/// The host-tool contract offered by a new charter.
pub const HOST_TOOL_CONTRACT_VERSION: u16 = 32;

/// The requester's preferences section title.
pub const PREFERENCES_TITLE: &[u8] = b"Kept about this person";

/// The finish field read directly by a task requester.
pub const RAISED: &[u8] = b"raised";

/// The fixed sub-agent offer for models beyond the named.
pub const MORE_LINE: &[u8] = b"It may also run on any other model the deployment offers; read_models lists them.";

/// Build the charter for a worker start, with text ready to fit. Endpoint
/// numbers and `assignment.model_routes` are unresolved, in the same model
/// order selected by the run's carried-model policy.
#[must_use]
pub fn build(assignment: &Assignment) -> run::Charter {
    let mut charter = with_history(assignment, !assignment.transcript.is_empty());
    for (section, from) in charter.brief.sections.iter_mut().zip(&assignment.sections) {
        if from.kind == BriefKind::Core(brief::Core::TranscriptTail) {
            section.text = text_tail(&section.text);
        }
        make_text(&mut section.title);
        make_text(&mut section.text);
    }
    charter
}

/// Render the starting inbox in order. The bound includes the sender, before
/// Smith adds its separator.
#[must_use]
pub fn messages(task: u64, words: &[tasks::Word], bound: usize) -> Box<[host::StartMessage]> {
    let mut messages = List::with_capacity(u32::try_from(words.len()).expect("bounded messages"));
    for word in words {
        let mut message = start_message(task, word, bound);
        make_text(&mut message.words);
        messages.push(message).expect("bounded messages");
    }
    messages.into_boxed()
}

/// Render one starting word without normalizing its text.
#[must_use]
pub fn start_message(task: u64, word: &tasks::Word, bound: usize) -> host::StartMessage {
    host::StartMessage {
        name: Token::new(word.number),
        sender: crate::inbox_sender(word),
        words: crate::inbox_words_bounded(task, word, bound),
        finish_requested: tasks::finish_requested(word),
    }
}

/// Render one already bounded root brief section with its kind as a title.
#[must_use]
pub fn section(section: &BriefSection) -> run::Section {
    let title: &[u8] = match &section.kind {
        BriefKind::Core(brief::Core::Task) => b"Task",
        BriefKind::Core(brief::Core::Now) => {
            let text = section_text(&section.body);
            return run::Section { title: jig_protocol_charter::now_title(&text), text };
        }
        BriefKind::Core(brief::Core::Holdings) => b"Holdings",
        BriefKind::Core(brief::Core::Lineage) => b"Lineage",
        BriefKind::Core(brief::Core::Results) => b"Dependencies",
        BriefKind::Core(brief::Core::Plan) => b"Plan",
        BriefKind::Core(brief::Core::Attempts) => b"Earlier attempts",
        BriefKind::Core(brief::Core::Calls) => b"Calls",
        BriefKind::Core(brief::Core::Waiting) => b"Waiting",
        BriefKind::Core(brief::Core::NotesIndex) => b"Notes",
        BriefKind::Core(brief::Core::Preferences) => PREFERENCES_TITLE,
        BriefKind::Core(brief::Core::TranscriptTail) => b"Transcript tail",
        BriefKind::Forge(ForgeBriefKind::Document(words)) => {
            let mut title = Writer::new(b"Document ".len().checked_add(words.len()).expect("bounded document title"));
            title.put(b"Document ").expect("title prefix");
            title.put(words).expect("title words");
            return run::Section { title: title.finish(), text: section_text(&section.body) };
        }
        BriefKind::Forge(ForgeBriefKind::Home) => b"Home",
        BriefKind::Forge(ForgeBriefKind::Exits) => b"Exits",
        BriefKind::Forge(ForgeBriefKind::Ways) => b"Ways",
        BriefKind::Forge(ForgeBriefKind::Recipes) => b"Recipes",
        BriefKind::Forge(ForgeBriefKind::Documents) => b"Documents",
        BriefKind::Forge(ForgeBriefKind::Ci) => b"CI",
        BriefKind::Forge(ForgeBriefKind::Reviews) => b"Reviews",
        BriefKind::Forge(ForgeBriefKind::Pull) => b"Pull request",
        BriefKind::Forge(ForgeBriefKind::Change) => b"Change",
        BriefKind::Forge(ForgeBriefKind::Findings) => b"Findings you fix",
        BriefKind::Forge(ForgeBriefKind::DecidedItems) => b"What may be decided for your person",
    };
    run::Section { title: bytes::copy_of(title), text: section_text(&section.body) }
}

fn section_text(body: &BriefBody) -> Box<[u8]> {
    match body {
        BriefBody::Text(text) => text.clone(),
        BriefBody::Missing(reason) => match reason {
            brief::GatherMissing::Failed => bytes::copy_of(b"[read failed]"),
            brief::GatherMissing::Late => bytes::copy_of(b"[read timed out]"),
            brief::GatherMissing::Budget => bytes::copy_of(b"[read exceeded limit]"),
        },
    }
}

fn stock_copy_chat(assignment: &Assignment) -> bool {
    if assignment.charter != crate::room::COPY_CHAT_CHARTER {
        return false;
    }
    for repository in &assignment.workspace.repositories {
        if repository.copy.is_some() {
            return true;
        }
    }
    false
}

/// Build with an explicit history decision, leaving brief text untouched.
#[must_use]
pub fn with_history(assignment: &Assignment, resumed: bool) -> run::Charter {
    let mut sections = List::with_capacity(assignment.sections.len().try_into().expect("bounded brief sections"));
    for item in &assignment.sections {
        let item = section(item);
        sections
            .push(jig_protocol_charter::Section { title: item.title, text: item.text })
            .expect("bounded brief sections");
    }
    let more = match assignment.run.carried_models {
        CarriedModels::Named { more, .. } => more,
        CarriedModels::All => false,
    };
    let policy = &assignment.run.policy;
    let work = if assignment.run.ended_by == tasks::EndedBy::Standing {
        WorkTools::Standing
    } else if assignment.in_work {
        WorkTools::Recipe
    } else {
        WorkTools::None
    };
    let declarations = if stock_copy_chat(assignment) {
        tools::copy_chat_tools(policy.call_timeout, policy.tools, assignment.run.authority.tools, work, more)
    } else {
        tools::tools_for_charter(
            assignment.charter,
            policy.call_timeout,
            policy.tools,
            assignment.run.authority.tools,
            work,
            more,
        )
    };
    let mut tools = List::with_capacity(u32::try_from(declarations.len()).expect("bounded host tools"));
    for tool in declarations {
        tools
            .push(jig_protocol_charter::Tool {
                name: tool.name,
                description: tool.description,
                schema: tool.schema,
                timeout: tool.timeout,
                effect: match tool.effect {
                    run::HostEffect::Read => jig_protocol_charter::ToolEffect::Read,
                    run::HostEffect::Write => jig_protocol_charter::ToolEffect::Write,
                },
            })
            .expect("bounded host tools");
    }
    let mut charter =
        jig_protocol_charter::assignment(*assignment.run.clone(), sections.into_boxed(), tools.into_boxed(), resumed)
            .expect("agent contract and retained source bindings");
    for repository in &assignment.workspace.repositories {
        if repository.delivers {
            charter.delivers = true;
        }
    }
    charter.conventions = Some(jig_protocol_charter::Conventions {
        guide: bytes::copy_of(b"AGENTS.md"),
        hooks: Some(bytes::copy_of(b".temper/hooks")),
    });
    let mut charter = jig_protocol_charter::charter(charter).expect("bounded charter");
    if offers_raised(assignment) {
        jig_protocol_charter::add_optional_finish_field(
            &mut charter,
            RAISED,
            4_096,
            b"What you built or found that your requester must judge before your work goes on: one line each, \
              naming the document and section or the place. Leave it out when there is nothing, or when your \
              instructions don't ask for it.",
        )
        .expect("bounded finish fields");
    }
    charter.more = if more { Some(bytes::copy_of(MORE_LINE)) } else { None };
    for repository in &assignment.workspace.repositories {
        if repository.copy.is_some() {
            offer_fields(&mut charter);
            break;
        }
    }
    charter.grants.contract = HOST_TOOL_CONTRACT_VERSION;
    charter
}

// Only a task requester reads a run's raised lines directly.
fn offers_raised(assignment: &Assignment) -> bool {
    match assignment.requester {
        tasks::Party::Task(_) => match assignment.run.ended_by {
            tasks::EndedBy::Result | tasks::EndedBy::Requester | tasks::EndedBy::Standing => true,
            tasks::EndedBy::Closer(_) => false,
        },
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
    }
}

/// Add a copy's exit selector and wake request to its delivery grant, not its result contract.
pub fn offer_fields(charter: &mut run::Charter) {
    if let Some(deliver) = &mut charter.grants.deliver {
        let fields = core::mem::replace(&mut deliver.fields, Box::new([]));
        let capacity = u32::try_from(fields.len()).expect("bounded delivery fields");
        let mut rules = List::with_capacity(capacity.checked_add(2).expect("room for the offer rules"));
        for field in fields {
            rules.push(field).expect("bounded delivery fields");
        }
        rules
            .push(run::outcome::FieldRule { name: bytes::copy_of(b"way"), max: 32, optional: true, line: None })
            .expect("room for the way rule");
        rules
            .push(run::outcome::FieldRule {
                name: bytes::copy_of(b"wake"),
                max: 3,
                optional: true,
                line: Some(bytes::copy_of(
                    b"yes wakes you once this offer's change lands, or ends without landing. \
                      Give it when your turn ends with a next step that needs the landing, \
                      and say in your closing words that you will carry on once it lands.",
                )),
            })
            .expect("room for the wake rule");
        deliver.fields = rules.into_boxed();
    }
}

/// Keep the text after the last non-text byte in jig's retained turn tail.
/// The result includes a cut marker when there is room and never grows the tail.
#[expect(clippy::disallowed_methods, reason = "the tail distinguishes non-text controls from invalid UTF-8")]
#[must_use]
pub fn text_tail(tail: &[u8]) -> Box<[u8]> {
    const MARKER: &[u8] = b"[earlier bytes not text, cut]\n";
    let mut from = 0_usize;
    let mut at = 0_usize;
    while let Some(rest) = tail.get(at..)
        && !rest.is_empty()
    {
        let (valid, bad) = match core::str::from_utf8(rest) {
            Ok(valid) => (valid, 0),
            Err(problem) => {
                let (valid, rest) = rest.split_at_checked(problem.valid_up_to()).expect("valid prefix inside the rest");
                let valid = core::str::from_utf8(valid).expect("valid prefix");
                (valid, problem.error_len().unwrap_or(rest.len()))
            }
        };
        for (offset, char) in valid.char_indices() {
            let text = match char {
                '\n' | '\t' => true,
                other => !other.is_control(),
            };
            if !text {
                from = at.saturating_add(offset).saturating_add(char.len_utf8());
            }
        }
        at = at.saturating_add(valid.len());
        if bad != 0 {
            at = at.saturating_add(bad);
            from = at;
        }
    }
    let kept = tail.get(from..).expect("text tail");
    if from == 0 || tail.len() <= MARKER.len() {
        return kept.into();
    }
    let kept = core::str::from_utf8(kept).expect("text after the last non-text byte");
    let mut skip = kept.len().saturating_sub(tail.len().saturating_sub(MARKER.len()));
    while !kept.is_char_boundary(skip) {
        skip = skip.saturating_add(1);
    }
    let kept = kept.get(skip..).expect("a char boundary");
    let mut text = Writer::new(MARKER.len().saturating_add(kept.len()));
    text.put(MARKER).expect("marker within the tail's room");
    text.put(kept.as_bytes()).expect("tail within its room");
    text.finish()
}

fn make_text(text: &mut Box<[u8]>) {
    if !bytes::is_utf8(text) {
        *text = bytes::utf8_replaced(text);
    }
}
