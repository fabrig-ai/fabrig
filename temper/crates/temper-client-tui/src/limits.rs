//! The screens' bound (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md).
//! Delegate lines and the waiting band: temper/docs/design/client/tui/pages/chat.md, 1,
//! and temper/docs/design/client/tui/pages/waiting.md, 1–3.
use crate::words::Word;
use temper_client_domain::{Limits as Domain, pages::chat::ACCEPTS};

pub const BOX_LOG: u32 = 50;
pub const LOG_LINE: u32 = 512;
// Up to twenty-three commands and ten keys (including /send and Alt-/).
pub(crate) const HELP_LINES: u32 = 33;
/// One literal path in the terminal's attachment field.
pub const FILE_PATH_BYTES: u32 = 4096;
pub(crate) const FILE_NAME_DISPLAY: u32 = 255;
// One heading, the screenplay's words, and a direction where needed.
pub const STEP: u32 = 64;
pub const STARTING: u32 = 4;
pub const WALK: u32 = 64;
pub const CLOSED_CHATS: u32 = 16;
pub const KEPT: u32 = 32;
pub const PASTES: u32 = 16;
// The jig client wire's document_text_bytes ceiling, including titles and results.
const DELEGATE_DOCUMENT_TEXT: u32 = 65_536;
/// The wall-clock period of one phase of a live call's mark.
pub const BLINK: skein_lib::Duration = skein_lib::Duration::from_millis(600);
/// The wall-clock period of one frame of the working row's mark.
pub const TWINKLE: skein_lib::Duration = skein_lib::Duration::from_millis(150);
pub const ATTEND: skein_lib::Duration = skein_lib::Duration::from_secs(30);
pub const NOTICE: skein_lib::Duration = skein_lib::Duration::from_secs(6);

#[must_use]
pub fn limits(domain: &Domain, view: &skein_ui::Limits, field: u32) -> Option<skein_ui::Limits> {
    for_columns(domain, view, field, u16::MAX)
}

/// The tree's bound when the host never reports more than `columns` to the TUI.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the frame limits account for the signing, launchpad and conversation screens together"
)]
pub fn for_columns(domain: &Domain, view: &skein_ui::Limits, field: u32, columns: u16) -> Option<skein_ui::Limits> {
    // SignInFull is the longest borrowed line: its literals, ten count digits
    // and two thirteen-byte moments fit in 256 bytes. The other borrowed
    // phrases are shorter. Own phrases derive their capacities from the table.
    let borrowed_line = 256_u32;
    let mut line = borrowed_line;
    let mut own = 0_u32;
    for word in crate::words::ALL {
        let capacity = word.capacity(domain)?;
        line = line.max(capacity);
        own = own.checked_add(capacity)?;
    }
    let opened = Word::ApprovalTab
        .capacity(domain)?
        .checked_add(Word::ApprovalCode.capacity(domain)?)?
        .checked_add(Word::ApprovalNoTab.capacity(domain)?)?;
    let no_browser = Word::ApprovalOpen
        .capacity(domain)?
        .checked_add(crate::words::APPROVAL_ADDRESS)?
        .checked_add(Word::ApprovalCheck.capacity(domain)?)?
        .checked_add(Word::ApprovalTunnel.capacity(domain)?)?;
    let approval = opened.max(no_browser).checked_add(Word::ApprovalExpires.capacity(domain)?)?.max(line);
    let field = field.checked_add(Word::Link.capacity(domain)?)?.checked_add(Word::LinkShape.capacity(domain)?)?;
    let signing = Word::Title
        .capacity(domain)?
        .checked_add(11)? // SignedOutMain, with room for the terminal's period.
        .checked_add(Word::SignIn.capacity(domain)?)?
        .checked_add(approval)?
        .checked_add(Word::Paste.capacity(domain)?)?
        .checked_add(field)?
        .checked_add(line)?
        .checked_add(Word::QuitKeys.capacity(domain)?)?
        .checked_add(Word::State.capacity(domain)?)?;
    let forge = temper_client_domain::forge::wire_limits(&domain.forge)?;
    let offers = forge.copy_answer_offers.checked_add(1)?; // Includes the landing offer.
    let choices = offers.checked_add(1)?; // Includes Tell it something else.
    let offer_name = Word::Numbered
        .capacity(domain)?
        .checked_add(forge.chat_exit_headline.max(forge.chat_exit_name).checked_mul(3)?)?
        .checked_add(Word::Separator.capacity(domain)?)?
        .checked_add(forge.standing_offer_title.checked_mul(3)?)?;
    let offer_side = Word::OfferOpens.capacity(domain)?.max(Word::OfferStarts.capacity(domain)?);
    let prompt = forge.standing_offer_prompt_some.checked_mul(3)?;
    let offer_text = offers.checked_mul(offer_name.checked_add(offer_side)?.checked_add(prompt)?)?;
    line = line.max(offer_name);
    let point = forge.status_brief_points_item;
    let brief_header = forge.status_brief_points.checked_mul(point)?.checked_add(borrowed_line)?;
    let other_needs = 2_u32.checked_add(Word::AlsoNeeds.capacity(domain)?)?.checked_add(
        Word::NeedsCutInProject
            .capacity(domain)?
            .checked_add(Word::NamedProjectHint.capacity(domain)?)?
            .max(Word::NeedsCutInProjects.capacity(domain)?.checked_add(Word::ProjectHint.capacity(domain)?)?),
    )?;
    let need = domain
        .client
        .domain
        .text
        .max(domain.forge.field_bytes)
        .checked_add(domain.client.domain.long_text.max(domain.forge.field_bytes))?
        .checked_add(256)?;
    // A role-file notice adds the short commit and the words around the refusal.
    let role_notice = forge.role_file_need_path.checked_add(forge.role_file_need_words)?.checked_add(96)?;
    line = line.max(point).max(need).max(other_needs).max(role_notice);
    let tasks = domain.client.domain.rows;
    let needs = tasks
        .checked_add(forge.approvals_rows)?
        .checked_add(forge.approvals_follows)?
        .checked_add(forge.approvals_stock)?
        .checked_add(forge.approvals_role_files)?;
    let entries = tasks.checked_mul(2)?.max(needs).checked_add(1)?;
    let launchpad = Word::Title
        .capacity(domain)?
        .checked_add(Word::Separator.capacity(domain)?)?
        .checked_add(domain.client.domain.text)?
        .checked_add(64)?
        .checked_add(brief_header)?
        .checked_add(Word::NotKept.capacity(domain)?)?
        .checked_add(Word::YourWorkInFlight.capacity(domain)?)?
        .checked_add(domain.client.domain.text)?
        .checked_add(256)?
        .checked_add(Word::NeedsYou.capacity(domain)?)?
        .checked_add(line.checked_mul(7)?.checked_mul(entries)?)?
        .checked_add(other_needs)?;
    // The TUI owns its form and command menu even with no supplied page bound.
    // The browser page bound covers model, effort, chat and question lists.
    let projects = domain.client.domain.projects;
    let project_name = domain.client.domain.text.checked_add(u32::try_from(crate::PROJECT_INPUT.len()).ok()?)?;
    let project_count = Word::Needing.capacity(domain)?.max(Word::NeedingCut.capacity(domain)?);
    // The longest English dated form on the terminal is "30 September 2024 12:45".
    let project_activity = Word::ProjectNothingYet.capacity(domain)?.max(23);
    let project_item = project_name
        .checked_add(project_count)?
        .checked_add(Word::Separator.capacity(domain)?)?
        .checked_add(project_activity)?;
    let project_text = projects.checked_mul(project_item)?;
    // A question path adds one line to the walk's prompt.
    let path = temper_client_view_words::words::NEED_PATH_BYTES;
    // The attachment band draws one paragraph per file and the send hint; the path
    // prompt adds the directory and its hint instead.
    let attached = temper_client_domain::pages::chat::files::COMPOSER_FILES;
    let foot_nodes = 70_u32
        .checked_add(attached.checked_add(1)?.checked_mul(2)?)?
        .checked_add(choices)?
        .checked_add(offers)?
        .checked_add(projects)?;
    // Up to eight help notes, and the unknown-command note.
    let note_lines = 8_u32.checked_mul(HELP_LINES)?.checked_add(1)?;
    // The shelf of brief points is a region and list, with an item and text for each point.
    let point_nodes = forge.status_brief_points.checked_mul(2)?.checked_add(2)?;
    let nodes = foot_nodes
        .checked_add(64)?
        .checked_add(note_lines.checked_mul(2)?)?
        .checked_add(entries.checked_mul(7)?)?
        .checked_add(point_nodes)?;
    let most = u32::try_from(crate::BoxLine::MOST).ok()?;
    // /log and the stopping note can each draw the retained log.
    let front_text = BOX_LOG.checked_mul(2)?.checked_mul(LOG_LINE)?.checked_add(most)?.checked_add(4096)?;
    let front_nodes = 192_u32.checked_add(BOX_LOG.checked_mul(2)?)?;
    let file_field = FILE_PATH_BYTES.checked_add(Word::FilePath.capacity(domain)?)?;
    let file_lines = attached.checked_add(1)?.max(4);
    let foot_text = field
        .max(file_field)
        .checked_add(line.checked_mul(16_u32.checked_add(file_lines)?)?)?
        .checked_add(offer_text)?
        .checked_add(project_text)?
        .checked_add(path)?;
    let copy = copy_room(domain, &forge, u32::from(columns))?;
    let delegates = delegate_room(domain, u32::from(columns))?;
    let change_rows = 16_u32
        .checked_add(temper_client_protocol_wire::GATES)?
        .checked_add(crate::view::change::APPROVAL_ROWS)?
        .checked_add(crate::view::change::FILE_ROWS)?
        .checked_add(temper_client_protocol_wire::v1::CEILINGS.verifying_tiers)?;
    let change_nodes = change_rows.checked_mul(2)?.checked_add(2)?;
    let change_row = crate::view::change::ROW_BYTES.checked_add(3)?;
    let change_text = change_rows.checked_mul(change_row)?.checked_add(foot_text)?.checked_add(own)?;
    let screens = skein_ui::Limits {
        // Signing in: Page, Main, ten pairs of blocks and text leaves,
        // the field, ContentInfo and its paragraph and status text pairs.
        nodes: nodes.max(change_nodes.checked_add(foot_nodes)?),
        // Welcome's Forge item can contain two refusal paragraphs with text leaves.
        depth: 10,
        text_per_node: field.max(file_field).max(line).max(most).max(project_item).max(path).max(change_row),
        text_bytes: signing
            .max(change_text)
            .max(launchpad.checked_add(own)?.checked_add(foot_text)?.checked_add(line.checked_mul(note_lines)?)?),
        styles_per_node: 2,
        patches: nodes.max(change_nodes.checked_add(foot_nodes)?).checked_mul(4)?,
        // /waiting and /send each add a command binding.
        bindings: 16_u32.max(choices).max(projects),
        ..skein_ui::Limits::EMPTY
    };
    // A picker marks one of its rows as current.
    let current_choice = u32::try_from(crate::view::foot::lists::CURRENT_CHOICE.len()).ok()?;
    let limits = skein_ui::Limits {
        nodes: screens
            .nodes
            .max(view.nodes)
            .checked_add(front_nodes)?
            .checked_add(copy.nodes)?
            .checked_add(delegates.nodes)?,
        depth: screens.depth.max(view.depth),
        text_per_node: screens
            .text_per_node
            .max(view.text_per_node)
            .checked_add(current_choice)?
            .max(copy.text_per_node)
            .max(delegates.text_per_node),
        text_bytes: screens
            .text_bytes
            .max(view.text_bytes)
            .checked_add(current_choice)?
            .checked_add(front_text)?
            .checked_add(copy.text_bytes)?
            .checked_add(delegates.text_bytes)?,
        drawing_bytes: screens.drawing_bytes.max(view.drawing_bytes),
        styles_per_node: screens.styles_per_node.max(view.styles_per_node),
        patches: screens
            .patches
            .max(view.patches)
            .checked_add(front_nodes.checked_mul(4)?)?
            .checked_add(copy.patches)?
            .checked_add(delegates.patches)?,
        bindings: screens.bindings.max(view.bindings).checked_add(1)?,
        slots: screens.slots.max(view.slots),
        markdown_depth: screens.markdown_depth.max(view.markdown_depth),
        scene_marks: screens.scene_marks.max(view.scene_marks),
        scene_bytes: screens.scene_bytes.max(view.scene_bytes),
    };
    if skein_ui::valid(&limits) { Some(limits) } else { None }
}

fn delegate_room(domain: &Domain, columns: u32) -> Option<skein_ui::Limits> {
    // Each watched delegate can draw one start (item, paragraph, two spans)
    // and one end (item, paragraph, four spans), even if it is no longer live.
    let watched = temper_client_domain::pages::delegation::bound(domain);
    let anchors = watched.checked_mul(4 + 6)?;
    // Both lines have a whole title; the tag (32 way bytes, replaced),
    // prefix, state and separator of either line fit in another 192 bytes.
    let record = u32::try_from(domain.client.domain.document_bytes).ok()?;
    let words = record.min(DELEGATE_DOCUMENT_TEXT).checked_add(192)?;
    let anchor_text = watched.checked_mul(2)?.checked_mul(words)?;
    // The waiting band draws either the waiting row or the list. Price one
    // page of ended rows and the chat task's bounded set of live delegates.
    let rows = domain.client.domain.rows.checked_add(domain.client.domain.delegates)?;
    // A row item and up to ten spans with their text, plus the region,
    // two lists, the head and its hint, and the other headings and hints.
    let nodes = anchors.checked_add(18)?.checked_add(rows.checked_mul(21)?)?;
    // The title and any result are two document texts in one record. Columns
    // bound spacing, not the source words. Only the main heading is padded.
    let band_words = record.min(DELEGATE_DOCUMENT_TEXT.checked_mul(2)?).checked_add(192)?;
    let padding = columns.max(80);
    let band_text = padding.checked_add(192)?.checked_add(rows.checked_mul(padding.checked_add(band_words)?)?)?;
    Some(skein_ui::Limits {
        nodes,
        text_per_node: padding.max(words),
        text_bytes: anchor_text.checked_add(band_text)?,
        patches: nodes.checked_mul(4)?,
        ..skein_ui::Limits::EMPTY
    })
}

fn copy_room(
    domain: &Domain,
    forge: &temper_client_protocol_wire::v1::Limits,
    columns: u32,
) -> Option<skein_ui::Limits> {
    // The copy's opening paragraph holds each headline and separator in one node.
    let copy_intro = domain
        .client
        .domain
        .text
        .max(forge.adoption_name)
        .max(domain.forge.field_bytes)
        .checked_add(forge.adoption_landing_some)?
        .checked_add(64)?
        .checked_add(forge.copy_answer_exits.checked_mul(forge.chat_exit_headline.checked_add(4)?)?)?;
    // The copy's close confirmation draws one unbound line per live delegate.
    // The opening paragraph and quiet line part take two nodes each.
    let delegates = domain.client.domain.delegates;
    let pane = copy_pane_room(forge, columns)?;
    let copy_nodes = delegates.checked_add(4)?.checked_add(ACCEPTS)?.checked_add(pane.nodes)?;
    // A whole title from the task or a delegate's document, plus its state.
    let close_line =
        u32::try_from(domain.client.domain.document_bytes).ok()?.min(DELEGATE_DOCUMENT_TEXT).checked_add(64)?;
    // The close confirmation's work lines, head and numbered choices, and the change hint.
    let copy_foot = delegates.checked_mul(close_line)?.checked_add(192)?;
    // Each answered accept is one node, with the longer of the two line forms.
    let accepted = temper_client_view_parts::words::copy_accept_bytes(forge)?.checked_add(4)?;
    Some(skein_ui::Limits {
        nodes: copy_nodes,
        text_per_node: copy_intro.max(close_line).max(accepted).max(pane.text_per_node),
        text_bytes: copy_intro
            .checked_add(copy_foot)?
            .checked_add(ACCEPTS.checked_mul(accepted)?)?
            .checked_add(pane.text_bytes)?,
        patches: copy_nodes.checked_mul(4)?,
        ..skein_ui::Limits::EMPTY
    })
}

// Only one span supplies diff text. Count each possible row including its paint runs, and size the
// path notes separately: each can hold a list of paths joined into one run (copy.md, 10).
fn copy_pane_room(forge: &temper_client_protocol_wire::v1::Limits, columns: u32) -> Option<skein_ui::Limits> {
    let wire = temper_client_protocol_wire::v1::CEILINGS;
    let diff = forge.copy_changes_diff;
    let lines = diff.checked_div(2)?; // A mark and line feed is the shortest diff line.
    let hunks = diff.checked_div(16)?; // "@@ -0,0 +0,0 @@\n".
    let path = wire.copy_changed_file_path;
    let former = forge.copy_renamed_from;
    let files = forge.copy_changes_files;
    // Charge the path's source bytes (even zero-width glyphs survive clipping) and the
    // fixed label. Each visible cell adds at most three bytes: a rule or cut glyph,
    // padding, or the extra bytes of a replacement for invalid UTF-8.
    let rule = columns.checked_mul(3)?.checked_add(path)?.checked_add(32)?;
    let diff_text = diff.checked_mul(3)?.checked_add(lines.checked_mul(24)?)?.checked_add(hunks.checked_mul(rule)?)?;
    let file_row = columns.checked_mul(2)?.checked_add(path.checked_add(former)?.checked_mul(3)?)?.checked_add(64)?;
    let omitted = files.checked_mul(path.checked_mul(3)?.checked_add(5)?)?;
    let conflicts =
        forge.copy_answer_conflicts.checked_mul(forge.copy_answer_conflicts_item.checked_mul(3)?.checked_add(5)?)?;
    let pane_head = columns.checked_mul(2)?.checked_add(16_384)?; // Head and last-turn counts, status and cut notes.
    Some(skein_ui::Limits {
        // A clipped diff row has the paragraph, gutter, text, padding and cut mark.
        nodes: 48_u32.checked_add(files.checked_mul(8)?)?.checked_add(lines.checked_mul(5)?)?,
        text_per_node: diff.checked_mul(3)?.checked_add(8)?.max(rule).max(file_row).max(omitted).max(conflicts),
        text_bytes: pane_head
            .checked_add(diff_text)?
            .checked_add(file_row.checked_mul(files)?)?
            .checked_add(omitted)?
            .checked_add(conflicts)?,
        ..skein_ui::Limits::EMPTY
    })
}
