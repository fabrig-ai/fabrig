//! The screens' and chat page's bound (temper/docs/design/client/tui/pages/README.md and temper/docs/design/client/tui/box.md).
use crate::words::Word;
use temper_client_domain::{Limits as Domain, pages::chat::ACCEPTS};

pub const BOX_LOG: u32 = 50;
pub const LOG_LINE: u32 = 512;
// Twenty commands and eight keys.
pub(crate) const HELP_LINES: u32 = 28;
pub const STEP: u32 = 64;
pub const STARTING: u32 = 4;
pub const WALK: u32 = 64;
pub const CLOSED_CHATS: u32 = 16;
pub const KEPT: u32 = 32;
pub const PASTES: u32 = 16;
/// The wall-clock period of one phase of a live call's mark.
pub const BLINK: skein_lib::Duration = skein_lib::Duration::from_millis(600);
/// The wall-clock period of one frame of the working row's mark.
pub const TWINKLE: skein_lib::Duration = skein_lib::Duration::from_millis(150);
pub const ATTEND: skein_lib::Duration = skein_lib::Duration::from_secs(30);
pub const NOTICE: skein_lib::Duration = skein_lib::Duration::from_secs(6);

#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the frame limits account for the signing, launchpad and conversation screens together"
)]
pub fn limits(domain: &Domain, view: &skein_ui::Limits, field: u32) -> Option<skein_ui::Limits> {
    // SignInFull is the longest borrowed line: its literals, ten count digits
    // and two thirteen-byte moments fit in 256 bytes. The other borrowed
    // phrases are shorter. Own phrases derive their capacities from the table.
    let mut line = 256_u32;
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
    let first_point = forge.status_brief_points_item;
    let rest = forge.status_brief_points.saturating_sub(1);
    // The remaining points share one paragraph with a space between each pair.
    let more = rest.checked_mul(first_point)?.checked_add(rest.saturating_sub(1))?;
    let byline = Word::Byline.capacity(domain)?;
    let brief_header = first_point.checked_add(more)?.checked_add(byline)?;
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
    line = line.max(first_point).max(more).max(byline).max(need).max(other_needs);
    let tasks = domain.client.domain.rows;
    let needs = tasks.checked_add(forge.approvals_rows)?.checked_add(forge.approvals_follows)?;
    let entries = tasks.checked_mul(2)?.max(needs).checked_add(1)?;
    let launchpad = Word::Title
        .capacity(domain)?
        .checked_add(Word::Separator.capacity(domain)?)?
        .checked_add(domain.client.domain.text)?
        .checked_add(64)?
        .checked_add(brief_header)?
        .checked_add(Word::NotKept.capacity(domain)?)?
        .checked_add(Word::YourGoals.capacity(domain)?)?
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
    let foot_nodes = 69_u32.checked_add(choices)?.checked_add(offers)?.checked_add(projects)?;
    // Up to eight help notes, and the TUI's unknown-command note.
    let note_lines = 8_u32.checked_mul(HELP_LINES)?.checked_add(1)?;
    let nodes =
        foot_nodes.checked_add(64)?.checked_add(note_lines.checked_mul(2)?)?.checked_add(entries.checked_mul(7)?)?;
    let most = u32::try_from(crate::BoxLine::MOST).ok()?;
    // /log and the stopping note can each draw the retained log.
    let front_text = BOX_LOG.checked_mul(2)?.checked_mul(LOG_LINE)?.checked_add(most)?.checked_add(4096)?;
    let front_nodes = 192_u32.checked_add(BOX_LOG.checked_mul(2)?)?;
    let foot_text = field
        .checked_add(line.checked_mul(16)?)?
        .checked_add(offer_text)?
        .checked_add(project_text)?
        .checked_add(path)?;
    let copy = copy_room(domain, &forge)?;
    let screens = skein_ui::Limits {
        // Signing in: Page, Main, ten pairs of blocks and text leaves,
        // the field, ContentInfo and its paragraph and status text pairs.
        nodes,
        // Welcome's Forge item can contain two refusal paragraphs with text leaves.
        depth: 10,
        text_per_node: field.max(line).max(most).max(project_item).max(path),
        text_bytes: signing
            .max(launchpad.checked_add(own)?.checked_add(foot_text)?.checked_add(line.checked_mul(note_lines)?)?),
        styles_per_node: 2,
        patches: nodes.checked_mul(4)?,
        bindings: 14_u32.max(choices).max(projects),
        ..skein_ui::Limits::EMPTY
    };
    let limits = skein_ui::Limits {
        nodes: screens.nodes.max(view.nodes).checked_add(front_nodes)?.checked_add(copy.nodes)?,
        depth: screens.depth.max(view.depth),
        text_per_node: screens.text_per_node.max(view.text_per_node).max(copy.text_per_node),
        text_bytes: screens.text_bytes.max(view.text_bytes).checked_add(front_text)?.checked_add(copy.text_bytes)?,
        drawing_bytes: screens.drawing_bytes.max(view.drawing_bytes),
        styles_per_node: screens.styles_per_node.max(view.styles_per_node),
        patches: screens
            .patches
            .max(view.patches)
            .checked_add(front_nodes.checked_mul(4)?)?
            .checked_add(copy.patches)?,
        bindings: screens.bindings.max(view.bindings).checked_add(1)?,
        slots: screens.slots.max(view.slots),
        markdown_depth: screens.markdown_depth.max(view.markdown_depth),
        scene_marks: screens.scene_marks.max(view.scene_marks),
        scene_bytes: screens.scene_bytes.max(view.scene_bytes),
    };
    if skein_ui::valid(&limits) { Some(limits) } else { None }
}

fn copy_room(domain: &Domain, forge: &temper_client_protocol_wire::v1::Limits) -> Option<skein_ui::Limits> {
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
    // One unbound line per live delegate, plus two nodes each for the opening paragraph and the quiet line part.
    let delegates = domain.client.domain.delegates;
    let copy_nodes = delegates.checked_add(4)?.checked_add(ACCEPTS)?;
    let close_line = domain.client.domain.long_text.checked_add(64)?;
    // The delegate lines, the longer confirmation's head, its numbered choices, and the change hint.
    let copy_foot = delegates.checked_mul(close_line)?.checked_add(192)?;
    // Each answered accept is one node, with the longer of the two line forms.
    let accepted = temper_client_view_parts::words::copy_accept_bytes(forge)?.checked_add(4)?;
    Some(skein_ui::Limits {
        nodes: copy_nodes,
        text_per_node: copy_intro.max(close_line).max(accepted),
        text_bytes: copy_intro.checked_add(copy_foot)?.checked_add(ACCEPTS.checked_mul(accepted)?)?,
        patches: copy_nodes.checked_mul(4)?,
        ..skein_ui::Limits::EMPTY
    })
}
