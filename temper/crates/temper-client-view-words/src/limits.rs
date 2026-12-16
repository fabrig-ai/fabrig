//! Checked edge bounds for temper's frame, cards, transcript and tree.
use crate::words::Words;
// A run's line is cut at 253 bytes and its rows at 160 (chat_line.rs).
// Their names and displayed text fit 512 bytes per structure node, even
// when the receiving text bound is smaller (client/view.md, 4, and client/pages/chat/conversation.md, 2).
const STRUCTURE_TEXT: u32 = 512;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub tree: skein_ui::Limits,
}
impl Limits {
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one checked set of expressions prices the composed pages and their edges"
    )]
    pub fn of(domain: &temper_client_domain::Limits, words: &Words) -> Option<Limits> {
        let receiving = &domain.client.domain;
        let draw_bytes = domain.draw_document_bytes();
        let phrase = words.ordinary_capacity()?;
        let classes_phrase = words.classes_capacity()?;
        let ways_pushed = words.ways_pushed_capacity()?;
        let chat_title = words.chat_title_capacity()?;
        // A follow box has its title, composed words, status and optional stopped line;
        // the tiers box composes every verify stop (client/pages/settings.md, 2).
        let follows_phrase = words.follows_capacity()?;
        let follows_boxes = temper_client_protocol_wire::v1::CEILINGS.follows_panel_follows.checked_add(1)?;
        let follows_nodes = follows_boxes.checked_mul(24)?.checked_add(receiving.rows.checked_mul(7)?)?;
        let follows_text = follows_boxes.checked_mul(8)?.checked_mul(follows_phrase)?;
        let wire = temper_client_protocol_wire::v1::CEILINGS;
        // A direct change draws the named paths whole. They come from one
        // admitted panel; the finish check and the omission each take a paragraph and text.
        let comparison_bytes = u32::try_from(receiving.document_bytes).ok()?;
        let comparison_path = comparison_bytes.min(wire.compare_files_item);
        let comparison_nodes = wire.compare_files.checked_mul(2)?.checked_add(4)?;
        // A tag (2) and dialog, with the larger of the step list and
        // the arrival list. A row is an item, two named texts and a button
        // at most. The dialog's fixed room includes its footer and refusal.
        let guide = wire.playground_tour_steps.max(wire.playground_answer_tours).checked_mul(6)?.checked_add(24)?;
        // A region and list, with one landing offer and every other standing offer.
        // Each row has a title, optional prompt and Accept. The last answer can
        // repeat a prompt's sentence, or carry the engine's refusal words.
        let offers = wire.copy_answer_offers.checked_add(1)?;
        let offer_prompt = wire.standing_offer_prompt_some.checked_mul(3)?;
        let offer_answer = crate::words::copy_accept_bytes(&wire)?
            .max(wire.offer_refusal_words_words.checked_mul(3)?.checked_add(14)?);
        // A file row can show its name, source, pending revision and refusal, with text leaves.
        let file_nodes = wire.ways_panel_files.checked_mul(9)?.checked_add(6)?;
        // Home draws every follow and dependency of its first four answered panels
        // (client/pages/home.md, 1). Its boxes compose no paths or tier lists.
        let home_boxes = wire
            .follows_panel_follows
            .checked_add(wire.follows_panel_dependencies)?
            .checked_mul(temper_client_domain::pages::all_home::FOLLOWED)?;
        let home_nodes = home_boxes.checked_mul(24)?.checked_add(8)?;
        // Source names occur in the group name and twice in its chip; stopped
        // words twice. Home draws within the draw bound per panel. Project
        // names come from me: at most six copies per box, plus its fixed words.
        let home_text = u32::try_from(draw_bytes)
            .ok()?
            .checked_mul(temper_client_domain::pages::all_home::FOLLOWED)?
            .checked_mul(3)?
            .checked_add(home_boxes.checked_mul(receiving.text.checked_mul(6)?.checked_add(256)?)?)?;
        // Three class lines per proposal item and card; Settings holds its summary as name and text.
        let classes_text = receiving
            .rows
            .checked_mul(3)?
            .checked_mul(temper_client_domain::pages::inbox::card_capacity(receiving.reads).checked_add(1)?)?
            .checked_add(2)?
            .checked_mul(classes_phrase)?;
        let text =
            phrase.max(receiving.text.checked_mul(2)?).max(domain.forge.field_bytes.checked_mul(3)?.checked_add(128)?);
        // An account heading joins the provider, plan/display and holder's words.
        let text = text.max(receiving.text.checked_add(words.name_bytes.min(256).checked_mul(3)?)?.checked_add(64)?);
        // The toast wraps a full outgoing choice or reply label and "Answered: ".
        let text = text.max(temper_client_protocol_wire::CUE_BYTES.checked_add(24)?);
        // The sign-in return link percent-encodes a whole authorization address.
        let text = text.max(3400).max(wire.tour_step_words);
        // Builders draws each admitted host name whole, as name and text (client/pages/README.md).
        let builder_name = jig_client::contract::PROGRAM_HOST_NAME.checked_mul(2)?;
        // Each base has a line, named detail and text leaf; a cut adds a paragraph and text.
        let worker_base = words.worker_base_capacity()?;
        let bases_nodes = wire.bases_bases.checked_mul(3)?.checked_add(2)?;
        let bases_text =
            wire.bases_bases.checked_mul(worker_base.checked_mul(2)?)?.checked_add(text.checked_mul(2)?)?;
        let markdown = skein_ui::markdown::max_nodes(receiving.text)?;
        let card = card_nodes(receiving, markdown)?;
        let inbox_cards = card.checked_mul(temper_client_domain::pages::inbox::card_capacity(receiving.reads))?;
        // Each watched task has one card at its first anchor: sixteen structural
        // nodes plus the result's markdown, and one region for live delegates.
        let delegations = temper_client_domain::pages::delegation::bound(domain);
        let delegated = markdown.checked_add(16)?.checked_mul(delegations)?.checked_add(1)?;
        // The window charges LINE_ROOM for each line, message, block, object
        // and part. Ten nodes per room cover block shells and per-document
        // Markdown wrappers (client/view.md, 4, and client/pages/chat/conversation.md, 2).
        let bytes = u32::try_from(draw_bytes).ok()?;
        let lines = bytes.checked_div(jig_client::contract::LINE_ROOM)?;
        let window_structure = lines.checked_mul(10)?;
        // A browser visit draws at most one copy list of kept rows and one of drops.
        // Price the label and actions (including the preview URL), plus a turn slot at an end without text.
        let handed = wire.copy_answer_handed_files.checked_mul(2)?;
        let window_nodes =
            skein_ui::markdown::max_nodes(bytes)?.checked_add(window_structure)?.checked_add(handed.checked_mul(7)?)?;
        let window_text = skein_ui::markdown::max_text_bytes(bytes)?
            .checked_add(window_structure.checked_mul(STRUCTURE_TEXT)?)?
            .checked_add(handed.checked_mul(phrase.checked_mul(5)?.checked_add(64)?)?)?;
        // Thread projects at most `lines` pending words and live turns together.
        // Pending words total at most the thread's bytes, with a paragraph
        // per newline. The shared structural room covers ten nodes a line.
        let pending_nodes = skein_ui::markdown::max_nodes(bytes)?;
        // Each live turn has `live` bytes; prune_live bounds their total by
        // the window's bytes. Price the smaller of these two independent bounds.
        let live = u64::from(receiving.long_text).checked_mul(u64::from(lines))?.min(draw_bytes);
        let live = u32::try_from(live).ok()?;
        let live_nodes =
            skein_ui::markdown::max_nodes(live)?.checked_add(pending_nodes)?.checked_add(window_structure)?;
        let live_text = skein_ui::markdown::max_text_bytes(live)?
            .checked_add(window_structure.checked_mul(STRUCTURE_TEXT)?)?
            .checked_add(bytes)?;
        let turn = receiving.turn_text.max(receiving.long_text);
        let request_nodes = receiving.long_text.checked_add(1)?.checked_mul(2)?;
        let turns = 2_u32
            // The conversation log.
            .checked_add(1)?
            // Request: region, message/who/says slots and the requester's
            // paragraph/text. Its variable words and nodes are priced once.
            .checked_add(6)?
            // End line: one paragraph and its text, including the report's words.
            .checked_add(2)?;
        let counts = receiving.accounts;
        // Per row: sources and their actions, state/fact pairs, ranks, editor and outcome.
        // Program observations may appear in both the state notice and the source list.
        // Fixed room covers disclosure/heading, controls, confirmation and sign-in ending.
        let hosts = counts.accounts.checked_mul(counts.sources.checked_mul(2)?.checked_add(4)?)?;
        let account = counts
            .sources
            .checked_mul(16)?
            .checked_add(hosts)?
            .checked_add(domain.row_uses.checked_mul(2)?)?
            .checked_add(64)?
            // Trial (domain/trial.md, 6.2): stacked line 3, why 2, acts 4,
            // disclosure/list 2 and three steps with text/status/text 12.
            .checked_add(23)?
            // Usage (client/pages/accounts-words.md, 1): one group, up to 24 held
            // facts, each a window group, name, meter, share, pace and two texts.
            .checked_add(1_u32.checked_add(24_u32.checked_mul(7)?)?)?;
        let account_nodes = account
            .checked_mul(counts.accounts)?
            .checked_mul(2)?
            .checked_add(counts.sign_ins.checked_mul(2)?)?
            // Switcher row: slot, named button, repository text, link, label and count.
            .checked_add(receiving.projects.checked_mul(6)?)?
            .checked_add(128)?
            .checked_add(receiving.rows.checked_mul(3)?)?
            // Worker and program observations, omission rows and retained sign-out failures.
            .checked_add(counts.accounts.checked_mul(counts.sources.checked_add(2)?)?.checked_mul(2)?)?
            .checked_add(2)?
            .checked_add(128_u32.checked_mul(2)?)?;
        // Each model may occur under every account in its wire-bound offer.
        // Each occurrence has item/button/name and heading/list room; the
        // default tag adds three nodes. Efforts follow once, with a group.
        let choices = temper_client_domain::pages::choice::MODELS
            .checked_mul(temper_client_domain::pages::choice::MODEL_ACCOUNTS.checked_add(1)?)?
            .checked_mul(10)?
            .checked_add(temper_client_domain::pages::choice::EFFORTS.checked_mul(2)?)?
            .checked_add(receiving.rows.checked_mul(5)?)?
            .checked_add(40)?;
        // A goal's result: region, heading, status, their text and words slot plus
        // markdown; its contract paragraph and text. Budget: region, heading, balance,
        // six term/description pairs, a funder link, models term and cut line,
        // including text leaves: 34 nodes, plus two per allowed model name.
        let goal = markdown
            .checked_add(6)?
            .checked_add(2)?
            .checked_add(34)?
            // A procedure's goal slot, paragraph and link, including text leaves.
            .checked_add(5)?
            .checked_add(jig_client::contract::AUTHORITY_MODELS.checked_mul(2)?)?;
        // Each plan row adds a spend paragraph, dependency list and cut item
        // with a paragraph: six nodes including their text children. Each
        // dependency adds an item, link, status and added mark (client/pages/goal.md,
        // 2) with text: seven nodes, bounded by jig's receiving rows count per row.
        let dependencies = receiving.rows.checked_mul(7)?.checked_add(6)?.checked_mul(receiving.rows)?;
        // An agent's lineage, taskbar, brief and run: 32 fixed nodes including
        // text leaves, plus the spec's markdown and a dependency list. Jig's
        // task translation bounds dependencies by the receiving rows count:
        // one item, link, status and added mark (client/pages/goal.md, 2),
        // seven nodes with text per dependency.
        let agent = markdown.checked_add(33)?.checked_add(receiving.rows.checked_mul(7)?)?;
        // A full document's Markdown, two slots per heading (at most one
        // per three bytes), intro wrapper, path, group and attribution.
        let document = skein_ui::markdown::max_nodes(receiving.long_text)?
            .checked_add(receiving.long_text.checked_div(3)?.checked_mul(2)?)?
            .checked_add(24)?;
        // A question can show up to 16 finding rows, as context. Home previews
        // up to three questions; Needs you shows one detail.
        let findings = temper_client_domain::question::FINDINGS.checked_mul(10)?.checked_add(16)?.checked_mul(3)?;
        // Inbox's full cards and Chat's anchored delegate cards are on different
        // pages. Keep the extra standalone card on either page.
        let structural = card
            .checked_add(inbox_cards.max(delegated))?
            // Limits' bounded page: heading, definition, figures, unit, timing and held bytes per row.
            .checked_add(
                temper_client_protocol_wire::v1::CEILINGS.limits_answer_rows.checked_mul(26)?.checked_add(14)?,
            )?
            // One held task's limit facts, raise and refusal.
            .checked_add(12)?
            // Tell temper: head, field, About, Goes to, refusal, bound and acts (client/pages/needs-you.md, 1).
            .checked_add(28)?
            // Needs you draws one paragraph and text leaf per role-file notice (domain/forge/role-files.md, 9).
            .checked_add(wire.approvals_role_files.checked_mul(2)?)?
            .checked_add(findings)?
            .checked_add(follows_nodes)?
            .checked_add(file_nodes)?
            .checked_add(turns)?
            .checked_add(goal)?
            .checked_add(agent)?
            .checked_add(receiving.rows.checked_mul(32)?)?
            .checked_add(dependencies)?
            // Switcher row: slot, named button, repository text, link, label and count.
            .checked_add(receiving.projects.checked_mul(6)?)?
            .checked_add(128)?
            // Welcome steps, cards and foot, plus the shared accounts form.
            .max(account_nodes.checked_add(64)?)
            // Choice cards: region, heading, body, note and link with text;
            // the fixed step card also holds fields, snippets or progress.
            .max(temper_client_domain::forge::forges::ROWS.checked_mul(16)?.checked_add(152)?)
            // The menu feedback uses the ordinary text bound.
            .checked_add(40)?
            // What reaches you and its question routing row (client/pages/settings-workflow.md, 1).
            .checked_add(51)?
            // Each of Home's seven live decision rows can offer Overturn (3.5).
            .checked_add(7)?
            // Owned rows add Runs and First password: a slot, term and description each.
            .checked_add(temper_client_domain::forge::forges::ROWS.checked_mul(6)?)?
            // The context line splits the repository from its forge suffix.
            .checked_add(1)?
            // Task amendment region, fields, buttons and explanatory text leaves (5.11).
            .checked_add(16)?
            // Chats adds its intro (seven nodes), section head and repository tag
            // above the filters and empty words; rows retain borrowed lines and scalar keys.
            .checked_add(16)?
            // Chat rename: form, field, two buttons and refusal with its text (client/pages/chat/README.md, 1).
            .checked_add(6)?
            .checked_add(offers.checked_mul(6)?.checked_add(4)?)?
            // A chat log holds its inner column and the working indicator with three dots.
            .checked_add(5)?
            // Start a chat heading and its text outside the playground start (2), and
            // a failed playground start's alert, its text leaf and Try again (3).
            .checked_add(5)?
            // Home's stopped try paragraph and retry button (temper/docs/design/domain/trial.md, 6.3).
            .checked_add(2)?
            // The rail menu wrapper, menu and three items.
            .checked_add(5)?
            // Start goal's request field and asking group.
            .checked_add(13)?
            // The adoption form's region, named by the page's heading.
            .checked_add(1)?
            // One question read whole: sixteen choices and their marks, context, Saw and cut line.
            .checked_add(temper_client_domain::question::CHOICES.checked_mul(3)?.checked_add(12)?)?
            // GitHub's App line keeps each installation in its own bounded text slot.
            .checked_add(
                temper_client_domain::forge::forges::ROWS
                    .checked_mul(temper_client_domain::forge::forges::INSTALLATIONS)?
                    .checked_mul(2)?,
            )?
            // The toast holds a refusal, its Look again sentence and button (six nodes),
            // or a proposal's lead and at most rows role recipients (two nodes each).
            .checked_add(receiving.rows.checked_mul(2)?.checked_add(3)?.max(6))?;
        // A job's output and a conversation never share a page. Price the
        // larger window, including the job's process list and a whole page
        // that exceeds its window.
        let output_window = u32::try_from(domain.window_bytes.unwrap_or(draw_bytes)).ok()?;
        let (output_nodes, output_text) =
            job_output(output_window, u32::try_from(receiving.document_bytes).ok()?, phrase)?;
        let window_text = window_text.checked_add(live_text)?.max(output_text);
        let text_bytes = choices
            .checked_mul(crate::words::MODEL_SHOWN.checked_mul(2)?.checked_add(128)?)?
            .checked_add(structural.checked_mul(text)?)?
            .checked_add(window_text)?
            .checked_add(offers.checked_mul(offer_prompt)?)?
            .checked_add(offer_answer.checked_mul(2)?)?
            // The chat's numbered name and its hint, or the agent's full numbered heading.
            .checked_add(chat_title.checked_mul(2)?)?
            .checked_add(skein_ui::markdown::max_text_bytes(receiving.long_text)?)?
            // One chat request, one composer and the Start goal request, each at long_text.
            .checked_add(receiving.long_text.checked_mul(3)?)?
            // A rename's value opens with the heading, up to 72 Unicode scalars (288 bytes).
            .checked_add(jig_client::contract::TASK_NAME_BYTES.max(288))?
            // One question read whole.
            .checked_add(receiving.long_text)?
            .checked_add(text.checked_mul(24)?)?
            .checked_add(classes_text)?;
        // Landing boxes occur on Settings, not alongside a full conversation.
        // Price their page separately: the shared frame and path, reaches and
        // role cards fit 4096 structural nodes, plus the watch's budget rows.
        let settings_text = follows_text.checked_add(classes_text)?.checked_add(
            receiving.rows.checked_mul(7)?.checked_add(4096)?.checked_add(file_nodes)?.checked_mul(text)?,
        )?;
        // How work runs draws one standalone Save receipt, as the paragraph's
        // name and its text leaf. Reserve both copies once, not at every node.
        let text_bytes =
            text_bytes.max(settings_text).checked_add(home_text)?.checked_add(ways_pushed.checked_mul(2)?)?;
        let nodes = choices
            .checked_add(structural)?
            .checked_add(request_nodes)?
            .checked_add(window_nodes.checked_add(live_nodes)?.max(output_nodes))?
            .checked_add(document)?
            .checked_add(home_nodes)?
            .checked_add(guide)?
            .checked_add(comparison_nodes)?
            .checked_add(bases_nodes)?;
        let tree = skein_ui::Limits {
            nodes,
            depth: receiving.rows.checked_add(34)?,
            text_per_node: text
                .max(ways_pushed)
                .max(chat_title)
                .max(follows_phrase.checked_mul(6)?)
                .max(classes_phrase.checked_mul(2)?)
                .max(turn.checked_mul(2)?)
                .max(builder_name)
                .max(worker_base)
                .max(offer_answer)
                .max(comparison_path)
                .max(
                    temper_client_protocol_wire::v1::CEILINGS
                        .deployment_answer_program_login_some
                        .checked_add(phrase)?
                        .checked_add(1)?,
                ),
            // Whole builder names are held once per document row.
            text_bytes: text_bytes
                .checked_add(receiving.rows.checked_mul(builder_name)?)?
                .checked_add(guide.checked_mul(text)?)?
                .checked_add(comparison_bytes)?
                .checked_add(bases_text)?
                .checked_add(text.checked_mul(4)?)?,
            // Room for a flow and a 32-stop path (client/pages/chat/conversation.md, 3).
            drawing_bytes: 2048_u32.max(crate::paths::DATA).max(crate::rail::DATA),
            scene_marks: skein_ui::flow::marks(24)?.max(crate::paths::MARKS).max(crate::rail::MARKS),
            scene_bytes: skein_ui::flow::scene_bytes(24, 2048)?
                .max(crate::paths::SCENE_BYTES)
                .max(crate::rail::SCENE_BYTES),
            // Work, tool and run, plus independent running and failed states (3.5).
            styles_per_node: 5,
            // A diff emits at most four patches a node (skein's ui/README.md, 7).
            patches: nodes.checked_mul(4)?,
            bindings: nodes,
            slots: 0,
            markdown_depth: 3,
        };
        let limits = Limits { tree };
        // The capacities above checked every vocabulary bound.
        valid_edges(&limits, domain, words).then_some(limits)
    }
}
// A job's output replaces the conversation, but can stand over a task plan
// (temper/docs/design/client/pages/task-output.md, 1–3, 5). A whole page can
// exceed the window and has at most the receiving owned record's bytes.
fn job_output(window: u32, page: u32, phrase: u32) -> Option<(u32, u32)> {
    // A heading with its text and a keyed button slot with its button and
    // text, for up to 256 processes. The log, status and acts share 16 nodes.
    let rows = 256_u32;
    let nodes = rows.checked_mul(5)?.checked_add(16)?;
    let labels = rows.checked_mul(3)?.checked_add(10)?.checked_mul(phrase)?;
    // A line has a keyed slot and paragraph, and each span uses a source
    // byte. The blank line and gap each have three nodes. Begin and end
    // spend no stream bytes.
    let nodes = nodes.checked_add(window.max(page).checked_mul(3)?)?.checked_add(3)?;
    // Six bytes for an escape. A gap uses at most 22 times its missing byte
    // count. A single oversized page instead pays for gap text from its 32
    // possible records (jig/docs/design/client/domain/contract/output.md, 4).
    let text = window.checked_mul(22)?.max(page.checked_mul(6)?.checked_add(32 * 48)?);
    Some((nodes, labels.checked_add(text)?))
}

fn card_nodes(receiving: &jig_client::DomainLimits, markdown: u32) -> Option<u32> {
    // Each grant and note scope has a bounded sequence of pattern segments.
    let pattern = receiving.segments.checked_add(2)?.checked_mul(2)?;
    let authority = pattern.checked_mul(2)?.checked_add(4)?.checked_mul(receiving.rows)?.checked_add(24)?;
    let proposed = markdown
        .checked_mul(2)?
        .checked_add(authority)?
        // A classes preview has a heading, three classes and six sets, each with its text leaf.
        .checked_add(receiving.rows.checked_mul(20)?)?
        .checked_add(32)?;
    // Conversation controls share one slot.
    proposed
        .checked_mul(receiving.rows)?
        .checked_add(129)?
        // A question's path is a paragraph and its text.
        .checked_add(2)
}
/// Refuses unrepresentable UI limits, account row counts and phrase capacity.
#[must_use]
pub fn valid(limits: &Limits, domain: &temper_client_domain::Limits, words: &Words) -> bool {
    valid_edges(limits, domain, words) && words.capacity().is_some()
}
fn valid_edges(limits: &Limits, domain: &temper_client_domain::Limits, words: &Words) -> bool {
    skein_ui::valid(&limits.tree)
        && skein_ui::phrases::valid(words.book().limits())
        && domain.client.domain.rows.checked_mul(3).is_some()
}
