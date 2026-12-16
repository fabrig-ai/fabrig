use skein_scratch::paths::workspace;
use std::{collections::BTreeSet, fs, path::Path};
use temper_client_shell_web::{FILES, MAIN_CSS_TEXT as CSS, STYLESHEETS};
use temper_client_view_words::look::NAMES;

const TASK_PAGES_CSS: &str = include_str!("../../task-pages.css");

#[test]
fn bundle_assets_are_exported_from_the_workspace() {
    let root = workspace();
    for path in STYLESHEETS {
        assert!(Path::new(path).is_relative() && root.join(path).is_file(), "stylesheet {path}");
    }
    assert!(Path::new(FILES).is_relative() && root.join(FILES).is_dir(), "files directory {FILES}");
    assert_eq!(fs::read_to_string(root.join(STYLESHEETS[0])).expect("first stylesheet"), CSS);
}

#[test]
fn every_class_the_stylesheet_selects_is_a_look_name() {
    let stylesheets = [CSS, TASK_PAGES_CSS].join("\n");
    let mut source = stylesheets.as_str();
    let mut css = String::new();
    while let Some((before, comment)) = source.split_once("/*") {
        css.push_str(before);
        let (_, after) = comment.split_once("*/").expect("stylesheet comment ends");
        source = after;
    }
    css.push_str(source);
    let mut classes = BTreeSet::new();
    for block in css.split('{') {
        let selector = block.rsplit('}').next().expect("selector before declarations");
        for class in selector.split(".temper-").skip(1) {
            let end = class.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').unwrap_or(class.len());
            let name = format!("temper-{}", &class[..end]);
            assert!(!name.starts_with("temper-reserved-"), "stylesheet selects reserved slot: {name}");
            assert!(NAMES.styles.contains(&name.as_bytes()), "stylesheet selects unknown look: {name}");
            classes.insert(name);
        }
    }
    assert!(!classes.is_empty(), "stylesheet selects look classes");
}

#[test]
fn the_switchers_phone_links_hide_only_on_wide_pages() {
    assert!(CSS.contains(
        "@media (min-width: 761px) {\n  #app > .temper-rail .temper-projects-acts > .temper-projects-phone { display: none; }\n}"
    ));
}

#[test]
fn the_chat_message_star_is_only_in_the_wide_chat_margin() {
    let mark =
        "#app > .temper-session.temper-mode-chat:where(:not(.temper-terminal)) .temper-message.temper-by-agent::before";
    let wide = media_blocks("@media (width > 760px)").into_iter().find(|css| css.contains(mark)).expect("wide chat");
    let star = ["'✦' / ''"];
    assert_eq!(property_values_in(wide, mark, "content"), star);
    assert_eq!(property_values(mark, "content"), star, "the mark must not be repeated outside the wide chat");
}

#[test]
fn decisions_and_answered_share_three_tracks_that_reduce_on_phones() {
    let row = "#app .temper-decision-row";
    assert_eq!(property_values(row, "display"), ["grid"]);
    assert_eq!(property_values(row, "grid-template-columns"), ["72px minmax(0, 1fr) 72px", "72px minmax(0, 1fr)"]);
    assert_eq!(property_values(row, "padding-block"), ["8px", "12px"]);
    assert_eq!(property_values(row, "border-bottom"), ["1px solid var(--gf-line)"]);
    assert_eq!(property_values("#app a.temper-decision-row:hover", "background"), ["var(--gf-hover)"]);
    assert_eq!(property_values("#app .temper-decision-question", "max-width"), ["70%", "100%"]);
    assert_eq!(property_values("#app .temper-decision-question", "flex"), ["0 0 auto"]);
    assert_eq!(property_values("#app .temper-decision-took", "flex"), ["0 1 auto"]);
    assert_eq!(
        property_values("#app .temper-decision-question, #app .temper-decision-took", "text-overflow"),
        ["ellipsis"]
    );
    assert_eq!(property_values("#app .temper-decision-status.temper-decision-landed", "color"), ["var(--gf-good)"]);
    let phone = media_blocks("@media (max-width: 760px)").into_iter().find(|css| css.contains(row)).unwrap();
    assert_eq!(property_values_in(phone, row, "grid-template-columns"), ["72px minmax(0, 1fr)"]);
    assert_eq!(
        property_values_in(phone, "#app .temper-decision-took, #app .temper-decision-status", "display"),
        ["none"]
    );
}

#[test]
fn column_pages_share_one_width() {
    assert_eq!(property_values(":root", "--temper-column"), ["760px"]);
    assert_eq!(CSS.matches("--temper-column:").count(), 1, "one definition of the column width");
    for (selector, caps) in [
        ("#app > .temper-home > *", &["var(--temper-column)"][..]),
        ("#app > .temper-chats-page > *", &["var(--temper-column)"][..]),
        ("#app > .temper-public-page > *", &["var(--temper-column)"][..]),
        (".temper-settings-col", &["var(--temper-column)"][..]),
        ("#app > .temper-work-page", &["calc(var(--temper-column) + 96px)"][..]),
        ("#app > .temper-tell-page", &["calc(var(--temper-column) + 96px)"][..]),
        ("#app > .temper-home:has(.temper-home-wide) > *", &[][..]),
        ("#app > .temper-settings .temper-settings-col.temper-how-wide", &["1020px", "100%"][..]),
    ] {
        assert_eq!(property_values(selector, "max-width"), caps, "column widths on {selector}");
    }
}

#[test]
fn how_work_runs_fits_the_phone_column() {
    let wide = "#app > .temper-settings .temper-settings-col.temper-how-wide";
    for (property, value) in [("width", "100%"), ("min-width", "0")] {
        assert_eq!(property_values(wide, property), [value]);
    }
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|body| body.contains(wide))
        .expect("How work runs' phone override");
    assert_eq!(property_values_in(phone, wide, "max-width"), ["100%"]);
}

#[test]
fn catalogue_tabs_wrap_above_the_pane_at_every_width() {
    let layout = ".temper-catalogue-layout";
    assert_eq!(property_values(layout, "display"), ["grid"]);
    assert_eq!(property_values(layout, "grid-template-columns"), ["minmax(0, 1fr)"]);
    assert_eq!(property_values(layout, "gap"), ["10px"]);
    let tabs = ".temper-catalogue-tabs";
    assert_eq!(property_values(tabs, "display"), ["flex"]);
    assert_eq!(property_values(tabs, "flex-wrap"), ["wrap"]);
    assert_eq!(property_values("#app .temper-catalogue-tabs", "gap"), ["2px"]);
    assert_eq!(property_values("#app .temper-catalogue-tabs", "background"), ["var(--gf-hover)"]);
}

#[test]
fn catalogue_names_ellipsize_without_cropping_the_switch() {
    let slot = ".temper-catalogue-tabs > *";
    assert_eq!(property_values(slot, "min-width"), ["0"]);
    assert_eq!(property_values(slot, "max-width"), ["100%"]);
    for (property, value) in
        [("display", "block"), ("white-space", "nowrap"), ("overflow", "hidden"), ("text-overflow", "ellipsis")]
    {
        assert_eq!(property_values(".temper-catalogue-tab", property), [value], "{property}");
    }
}

#[test]
fn the_selected_catalogue_tab_is_raised_and_the_pane_has_no_ground() {
    let selected = "#app .temper-catalogue-tab.temper-catalogue-selected";
    assert_eq!(property_values(selected, "background"), ["var(--gf-surface)"]);
    assert_eq!(property_values(&format!("html:root[data-night] {selected}"), "background"), ["#3b3b37"]);
    let pane = "#app .temper-catalogue-pane";
    assert_eq!(property_values(pane, "background"), ["none"]);
    assert_eq!(property_values(pane, "padding"), ["12px 0 0"]);
}

#[test]
fn ways_rail_has_a_bundled_plex_mono_semibold_face() {
    const FAMILY: &str = "font-family: 'IBM Plex Mono';";
    const SEMIBOLD: &[u8] = include_bytes!("../../files/fonts/ibm-plex-mono-latin-600-normal.woff2");
    // The pinned @fontsource 5.0.8 asset (files/fonts/README.txt).
    const SEMIBOLD_BYTES: usize = 15_704;
    assert!(
        media_blocks("@font-face").windows(2).any(|faces| {
            let [medium, semibold] = faces else { return false };
            medium.contains(FAMILY)
                && medium.contains("font-weight: 500;")
                && semibold.contains(FAMILY)
                && semibold.contains("font-style: normal;")
                && semibold.contains("font-weight: 600;")
                && semibold.contains("src: url(files/fonts/ibm-plex-mono-latin-600-normal.woff2) format('woff2');")
        }),
        "the local normal 600 face follows Plex Mono 500"
    );
    assert_eq!(SEMIBOLD.len(), SEMIBOLD_BYTES);
    assert!(SEMIBOLD.starts_with(b"wOF2"));
}

#[test]
fn a_ways_line_is_cut_at_the_two_lines_its_box_holds() {
    for (property, value) in [
        ("display", "-webkit-box"),
        ("-webkit-box-orient", "vertical"),
        ("-webkit-line-clamp", "2"),
        ("overflow", "hidden"),
        ("max-width", "560px"),
        ("min-height", "3.1em"),
    ] {
        assert_eq!(property_values(".temper-catalogue-line", property), [value], "{property}");
    }
    let in_settings = "#app > .temper-settings .temper-catalogue-line";
    assert_eq!(property_values(in_settings, "line-height"), ["1.6"]);
    assert_eq!(property_values(in_settings, "font-size"), ["15px"]);
}

#[test]
fn a_need_from_line_sets_work_links_in_ink_and_metadata_in_muted_mono() {
    let from = "#app > .temper-home .temper-need-from";
    assert_eq!(property_values(from, "font"), ["400 13px/1.6 var(--gf-mono)"]);
    assert_eq!(property_values(from, "color"), ["var(--gf-muted)"]);
    let links = "#app > .temper-home .temper-need-from > a:not(.temper-chip)";
    assert_eq!(property_values(links, "font"), ["500 14px/1.6 var(--gf-sans)"]);
    assert_eq!(property_values(links, "color"), ["var(--gf-ink)"]);
    assert_eq!(property_values(links, "text-decoration"), ["none"]);
}

#[test]
fn needs_uses_work_heads_and_three_tracks_that_reduce_on_phones() {
    assert_eq!(property_values("#app > .temper-work-page", "gap"), ["60px", "32px"]);
    assert_eq!(property_values(".temper-work-section-head", "border-bottom"), ["1px solid var(--gf-line)"]);
    let heads = ".temper-needs :is(.temper-work-section-head, .temper-decided-head) > h2";
    assert_eq!(property_values(heads, "text-transform"), ["uppercase"]);
    assert_eq!(property_values(&format!("{heads} strong"), "color"), ["var(--gf-signal)"]);
    let row = "#app .temper-need-row";
    assert_eq!(property_values(row, "grid-template-columns"), ["94px minmax(0, 1fr) 64px", "7px minmax(0, 1fr) 64px"]);
    assert_eq!(property_values(row, "padding-block"), ["7px", "12px"]);
    assert_eq!(property_values(row, "border-bottom"), ["1px solid var(--gf-line)"]);
    assert_eq!(property_values(".temper-need-row:hover .temper-need-row-title", "text-decoration"), [] as [&str; 0]);
    let list = ".temper-needs > section > .temper-work-rows";
    assert_eq!(property_values(list, "margin-inline"), ["-8px"]);
    assert_eq!(property_values(row, "padding-inline"), ["8px"]);
    let hover = "#app .temper-need-row:hover";
    assert_eq!(property_values(hover, "background"), ["var(--gf-home-row-hover)"]);
    assert_eq!(property_values(row, "text-decoration"), ["none"]);
    assert_eq!(property_values(hover, "text-decoration"), [] as [&str; 0]);
    for selector in [row, hover, "#app .temper-need-row:focus-visible"] {
        assert!(property_values(selector, "outline").is_empty(), "the shared focus ring applies");
    }
    assert_eq!(property_values(".temper-need-kind::before", "height"), ["7px"]);
    assert_eq!(property_values(".temper-need-kind::before", "background"), ["var(--gf-signal)"]);
    assert_eq!(property_values(".temper-need-row-title", "max-width"), ["70%", "100%"]);
    assert_eq!(property_values(".temper-need-age", "text-align"), ["right"]);
    assert_eq!(property_values(".temper-need-overdue", "color"), ["var(--gf-signal)"]);
    assert_eq!(property_values(".temper-need-unread, .temper-need-row-source", "color"), ["var(--gf-muted)"]);
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|block| block.contains(".temper-need-row-source"))
        .unwrap();
    assert_eq!(property_values_in(phone, row, "padding-block"), ["12px"]);
    assert_eq!(property_values_in(phone, ".temper-need-row-source", "display"), ["none"]);
    assert_eq!(property_values_in(phone, ".temper-need-row .temper-need-kind", "font-size"), ["0"]);
}

#[test]
fn need_pages_keep_the_box_and_arrows_in_the_frame() {
    let card = ".temper-need-box";
    assert_eq!(property_values(card, "padding"), ["22px 26px 18px", "18px 16px 14px"]);
    assert_eq!(property_values(card, "border-radius"), ["14px", "12px"]);
    assert_eq!(property_values(card, "gap"), ["16px"]);
    assert_eq!(property_values(card, "background"), ["var(--gf-surface)"]);
    assert_eq!(property_values(card, "border"), ["1px solid var(--gf-line)"]);
    assert_eq!(property_values(card, "box-shadow"), ["0 1px 2px rgba(0,0,0,.04), 0 10px 28px rgba(0,0,0,.07)"]);
    assert_eq!(property_values(":root[data-night] .temper-need-box", "box-shadow"), ["0 10px 28px rgba(0,0,0,.28)"]);
    assert_eq!(property_values(card, "position"), Vec::<&str>::new());
    assert_eq!(property_values(".temper-need-box .temper-flow-q", "font-size"), ["22px", "19px"]);
    assert_eq!(
        property_values(".temper-need-box .temper-tasks-detail-facts", "grid-template-columns"),
        ["minmax(0, 1fr)"]
    );
    assert_eq!(property_values(".temper-tasks-fact-label", "flex"), ["0 0 68px"]);
    assert_eq!(property_values("#app .temper-need-nav > button:disabled", "color"), ["var(--gf-line-2)"]);
    assert_eq!(property_values("#app .temper-need-nav > button:disabled", "cursor"), ["default"]);
    assert_eq!(property_values("#app .temper-need-nav > button::before", "font-size"), ["16px"]);
    assert_eq!(property_values("#app .temper-need-nav > button:first-of-type::before", "content"), [r#""‹" / """#]);
    assert_eq!(property_values("#app .temper-need-nav > button:last-of-type::before", "content"), [r#""›" / """#]);
    for old in ["temper-ask-pager", "temper-needs-bar", "form.temper-ask[data-folds-away]"] {
        assert!(!CSS.contains(old), "retired Needs overlay: {old}");
    }
    assert_eq!(property_values("#app dialog.temper-confirm::backdrop", "background"), ["var(--gf-backdrop)"]);
}

#[test]
fn adjacent_piece_needs_are_twelve_pixels_apart_at_both_widths() {
    let page = "#app > .temper-piece";
    assert_eq!(property_values(page, "--temper-piece-section-gap"), ["40px", "28px"]);
    assert_eq!(property_values(page, "gap"), ["var(--temper-piece-section-gap)"]);
    assert_eq!(
        property_values(".temper-piece-need + .temper-piece-need", "margin-top"),
        ["calc(12px - var(--temper-piece-section-gap))"]
    );
}

#[test]
fn the_pieces_need_shadow_uses_the_same_night_rule_as_needs_you() {
    let night_needs = property_values(":root[data-night] .temper-need-box", "box-shadow");
    assert_eq!(night_needs, ["0 10px 28px rgba(0,0,0,.28)"]);
    assert_eq!(property_values(":root[data-night] .temper-piece-need", "box-shadow"), night_needs);
}

#[test]
fn show_earlier_keeps_the_fold_look_without_a_button_frame() {
    assert_eq!(property_values(".temper-work-day-fold", "font-size"), ["13px"]);
    assert_eq!(property_values(".temper-work-day-fold", "color"), ["var(--gf-muted)"]);
    let button = "button.temper-work-day-fold";
    assert_eq!(property_values(button, "cursor"), ["pointer"]);
    assert_eq!(property_values(button, "border"), ["0"]);
    assert_eq!(property_values(button, "background"), ["none"]);
}

#[test]
fn ruled_work_lists_start_at_the_head_line() {
    let ruled = ".temper-work-section:has(> .temper-flight-rows, > .temper-work-rows > .temper-work-day-row)";
    assert_eq!(property_values(ruled, "gap"), ["0"]);
    assert_eq!(property_values(".temper-work-section", "gap"), ["14px"]);
    let other_joins = concat!(
        ".temper-work-section:has(> .temper-flight-rows, > .temper-work-rows > .temper-work-day-row)",
        " > :has(+ *):not(.temper-work-section-head:has(+ .temper-flight-rows, + .temper-work-rows))",
    );
    assert_eq!(property_values(other_joins, "margin-bottom"), ["14px"]);
    let head = ".temper-work-section-head";
    assert_eq!(property_values(head, "padding-bottom"), ["8px"]);
    assert_eq!(property_values(head, "border-bottom"), ["1px solid var(--gf-line)"]);
    let line = ".temper-flight-line";
    assert_eq!(property_values(line, "padding-block")[0], "9px");
    assert_eq!(property_values(".temper-work-day-row", "padding-block"), ["8px"]);
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|body| body.contains(".temper-work-history .temper-flight-line"))
        .expect("phone work rows");
    for selector in [
        ".temper-home-list > .temper-work-section > .temper-flight-rows > .temper-flight-line",
        ".temper-work-history .temper-flight-line",
    ] {
        assert_eq!(property_values_in(phone, selector, "padding-block"), ["11px"], "{selector}");
    }
}

#[test]
fn how_budget_rows_start_at_the_head_line() {
    let ruled = concat!(
        "#app > .temper-settings .temper-how-wide .temper-settings-body",
        " > .temper-settings-section:has(> .temper-how-row)",
    );
    let section = "#app > .temper-settings .temper-how-wide .temper-settings-body > .temper-settings-section";
    assert_eq!(property_values(ruled, "gap"), ["0"]);
    assert_eq!(property_values(section, "gap"), ["14px"]);
    assert_eq!(property_values("#app > .temper-settings .temper-how-row", "padding"), ["12px 0"]);
}

#[test]
fn team_areas_start_at_the_head_line_without_pulling_in_the_routing_line() {
    let table = concat!(
        "#app:has(> .temper-rail) .temper-team > .temper-settings-section",
        " > .temper-settings-section-head + .temper-team-areas",
    );
    assert_eq!(property_values(table, "margin-top"), ["-14px"]);
    assert_eq!(property_values("#app:has(> .temper-rail) .temper-team > .temper-settings-section", "gap"), ["14px"]);
}

#[test]
fn team_wake_rows_touch_without_moving_the_kicker_or_rules() {
    let wakes = "#app:has(> .temper-rail) .temper-team-wakes";
    let rules = "#app:has(> .temper-rail) .temper-team-rules";
    assert_eq!(property_values(wakes, "gap"), ["0"]);
    assert_eq!(property_values(rules, "gap"), ["12px"]);
    let kicker = "#app:has(> .temper-rail) .temper-team-wakes > .temper-team-kicker";
    assert_eq!(property_values(kicker, "margin-bottom"), ["12px"]);
    let note = "#app:has(> .temper-rail) .temper-team-wakes > .temper-team-wake-row + .temper-settings-empty";
    assert_eq!(property_values(note, "margin-top"), ["12px"]);
    assert_eq!(property_values("#app:has(> .temper-rail) .temper-team-wake-row", "padding"), ["10px 0"]);
}

#[test]
fn milestone_goal_rows_touch_without_moving_the_heading_or_fold() {
    let adjacent = "#app .temper-goal-report > .temper-ms-goal + .temper-ms-goal";
    assert_eq!(property_values(adjacent, "margin-top"), ["-16px"]);
    assert_eq!(property_values("#app:has(> .temper-rail) .temper-goal-report", "gap"), ["16px"]);
    let folded = "#app .temper-goal-report .temper-goal-landed-fold > .temper-ms-goal:first-of-type";
    assert_eq!(property_values(folded, "margin-top"), ["6px"]);
}

#[test]
fn wait_rows_touch_without_moving_filters_or_more_waits() {
    let adjacent = ".temper-work-section > .temper-wait-row + .temper-wait-row";
    assert_eq!(property_values(adjacent, "margin-top"), ["-14px"]);
    assert_eq!(property_values(".temper-work-section", "gap"), ["14px"]);
    assert_eq!(property_values(".temper-work-intro", "gap"), ["14px"]);
    assert_eq!(property_values(".temper-wait-row", "padding"), ["12px 0"]);
}

#[test]
fn control_focus_uses_the_same_ring_on_controls_and_their_proxies() {
    let (_, focus) = CSS.split_once("/* Browser focus (").expect("shared browser focus rules");
    for selector in [
        "#app :where(:focus-visible:not(.temper-terminal, .temper-terminal *, [tabindex=\"-1\"]:not([role=menuitem], [role=treeitem])))",
        "#app .temper-connect-sources input:focus-visible + label",
    ] {
        assert_eq!(property_values_in(focus, selector, "outline"), ["2px solid var(--gf-composer-focus-line)"]);
        assert_eq!(property_values_in(focus, selector, "outline-offset"), ["2px"]);
    }
    let chat_link = "#app > .temper-chats-page .temper-chats-line:focus-visible";
    assert_eq!(property_values(chat_link, "outline"), ["none"], "only the Chats proxy rings");
    let chat_proxy = "#app > .temper-chats-page .temper-chats-line:focus-visible::after";
    assert_eq!(property_values(chat_proxy, "outline"), ["2px solid var(--gf-ink)"]);
    assert_eq!(property_values(chat_proxy, "outline-offset"), ["2px"]);
    let menu_item = "#app > .temper-rail [role=menuitem]:is(:hover, :focus)";
    assert_eq!(property_values(menu_item, "background"), ["var(--gf-hover)"]);
    assert_eq!(property_values(menu_item, "outline"), ["0"]);
    assert_eq!(property_values("#app > .temper-terminal :focus-visible", "outline"), ["1px solid var(--accent)"]);
    assert_eq!(property_values(":root", "--gf-composer-focus-line"), ["#a8a8a2"]);
}

#[test]
fn field_focus_uses_the_composer_box_without_an_outline_or_inner_halo() {
    let no_outline =
        "#app :is(input:not([type=radio], [type=checkbox]), textarea, select):focus:where(:not(.temper-terminal *))";
    assert_eq!(property_values(no_outline, "outline"), ["none"]);

    let box_rule = "#app#app :where(:not(.temper-terminal *)):is(";
    let (_, block) = CSS.split_once(box_rule).expect("shared field-box rule");
    let (selectors, declarations) = block.split_once('{').expect("field-box selectors");
    let (declarations, _) = declarations.split_once('}').expect("field-box declarations");
    let (field, container) = selectors.split_once("  ),\n").expect("individual fields and their containers");
    assert!(field.contains(":is(input:not([type=radio], [type=checkbox]), textarea, select):focus:not("));
    for wrapper in [
        ".temper-ask-line",
        ".temper-entry",
        ".temper-session-composer",
        ".temper-goal-composer",
        ".temper-filters div:has(> input)",
    ] {
        assert!(field.contains(wrapper) && container.contains(wrapper), "only the box takes the halo: {wrapper}");
    }
    assert!(container.contains("):focus-within"), "both a click and Tab focus the containing box");
    assert!(declarations.contains("border-color: var(--gf-composer-focus-line);"));
    assert!(declarations.contains("box-shadow: var(--gf-composer-focus-shadow);"));
    assert_eq!(property_values(":root", "--gf-composer-focus-shadow"), ["0 0 0 3px var(--gf-shadow-edge)"]);
    assert_eq!(
        property_values("html:root[data-night]:has(#app)", "--gf-composer-focus-shadow"),
        ["0 0 0 3px var(--gf-hover)"]
    );
    assert_eq!(
        property_values(
            "#app > .temper-terminal .temper-session-foot > .temper-session-composer:focus-within",
            "border-color"
        ),
        ["var(--dim)"]
    );
}

#[test]
fn narrow_task_and_plan_layouts_apply_only_beside_an_unfolded_playground() {
    let mut scoped = false;
    for block in TASK_PAGES_CSS.split('{') {
        let selector = block.rsplit('}').next().expect("rule prelude").trim();
        if selector.starts_with("#app:has(> .temper-playground-panel") {
            assert!(
                selector.starts_with("#app:has(> .temper-playground-panel:not(.temper-playground-folded))"),
                "folded pages must not pick up {selector}"
            );
            scoped = true;
        }
    }
    assert!(scoped, "the unfolded panel still has narrow task and plan layouts");
}

// Read each declaration for the selector, including overrides in media queries.
fn property_values(selector: &str, property: &str) -> Vec<&'static str> {
    property_values_in(CSS, selector, property)
}

fn property_values_in(mut source: &'static str, selector: &str, property: &str) -> Vec<&'static str> {
    let mut values = Vec::new();
    while let Some((before, after)) = source.split_once('{') {
        source = after;
        let prelude = before.rsplit('}').next().expect("rule prelude");
        let prelude = prelude.rsplit("*/").next().expect("selectors after a section comment");
        if prelude.trim() != selector && !prelude.lines().any(|line| line.trim().trim_end_matches(',') == selector) {
            continue;
        }
        let (declarations, _) = after.split_once('}').expect("rule ends");
        values.extend(declarations.split(';').filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            (name.trim() == property).then_some(value.trim())
        }));
    }
    values
}

#[test]
fn night_tokens_use_the_graphite_palette() {
    let night = "html:root[data-night]:has(#app)";
    for (token, value) in [
        ("--gf-paper", "#1e1e1c"),
        ("--gf-surface", "#282826"),
        ("--gf-ink", "#edece7"),
        ("--gf-ink-2", "#d6d4cd"),
        ("--gf-muted", "#aaa8a0"),
        ("--gf-faint", "#8f8d86"),
        ("--gf-line", "#373734"),
        ("--gf-line-2", "#4b4a46"),
        ("--gf-hover", "#2e2e2b"),
        ("--gf-signal", "#f08c4e"),
        ("--gf-signal-pale", "#3a2a20"),
        ("--gf-signal-line", "#7a4a2c"),
        ("--gf-signal-ink", "#f6b58b"),
        ("--gf-hint", "#8f8d86"),
        ("--gf-good", "#62c48a"),
        ("--gf-good-line", "#2f6a47"),
        ("--gf-good-pale", "#22342a"),
        ("--gf-goal-running", "#7d7b75"),
        ("--gf-primary", "#f08c4e"),
        ("--gf-primary-hover", "#f49b63"),
        ("--gf-primary-ink", "#1e1e1c"),
        ("--gf-composer-focus-line", "#6c6a65"),
        ("--gf-effort-selected", "#3a3a37"),
        ("--temper-canvas", "#1e1e1c"),
        ("--temper-topbar", "#222220"),
        ("--temper-paper", "#282826"),
        ("--temper-ink", "#edece7"),
        ("--temper-muted", "#aaa8a0"),
        ("--temper-faint", "#8f8d86"),
        ("--temper-line", "#373734"),
        ("--temper-accent", "#f08c4e"),
        ("--temper-accent-dark", "#f49b63"),
        ("--temper-accent-pale", "#3a2a20"),
        ("--temper-green", "#62c48a"),
        ("--temper-green-pale", "#22342a"),
        ("--temper-amber", "#e6b25e"),
        ("--temper-amber-pale", "#3a3122"),
        ("--temper-red", "#f08a84"),
        ("--temper-red-pale", "#3b2624"),
        ("--temper-on-accent", "#1e1e1c"),
        ("--temper-flow-primary-ink", "#1e1e1c"),
    ] {
        assert_eq!(property_values(night, token), [value], "night token {token}");
    }
}

#[test]
fn night_canvas_is_plain_paper_without_glow_or_grain() {
    assert_eq!(property_values(":root[data-night]:has(body #app) body", "background"), ["var(--gf-paper)"]);
    for removed in ["--gf-glow", "night-grain"] {
        assert!(!CSS.contains(removed), "stylesheet still names {removed}");
    }
}

#[test]
fn night_chat_has_a_graphite_bubble_and_send_arrow() {
    let bubble =
        ":root[data-night] #app > .temper-session:where(:not(.temper-terminal)) .temper-by-person > .temper-says";
    assert_eq!(property_values(bubble, "background"), ["#33332f"]);
    assert!(include_str!("../../files/send-night.svg").contains("stroke='#1e1e1c'"));
}

#[test]
fn night_rules_keep_no_navy_values() {
    for (selector, declarations) in CSS.split('}').filter_map(|rule| rule.rsplit_once('{')) {
        if selector.contains("[data-night]") {
            for navy in ["#01061b", "#070d2b", "#050a24", "#0a0f22", "rgba(140, 170, 230", "rgba(40, 28, 150"] {
                assert!(!declarations.contains(navy), "night rule {selector} still uses {navy}");
            }
        }
    }
}

fn media_blocks(query: &str) -> Vec<&'static str> {
    let mut source = CSS;
    let mut blocks = Vec::new();
    while let Some((_, after)) = source.split_once(query) {
        let (_, body) = after.split_once('{').expect("media body");
        let mut depth = 1_u32;
        let end = body
            .char_indices()
            .find_map(|(at, ch)| {
                match ch {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(at)
            })
            .expect("media block ends");
        blocks.push(&body[..end]);
        source = &body[end + 1..];
    }
    blocks
}

#[test]
fn tasks_stuck_signal_shares_the_headline_baseline_or_wraps_whole() {
    let intro = "#app > .temper-tasks-page > .temper-work-intro";
    for (property, value) in
        [("flex-flow", "row wrap"), ("align-items", "baseline"), ("column-gap", "10px"), ("row-gap", "14px")]
    {
        assert_eq!(property_values(intro, property), [value], "{property}");
    }
    let full_row = "#app > .temper-tasks-page > .temper-work-intro > *";
    assert_eq!(property_values(full_row, "flex"), ["0 0 100%"]);
    let headline = "#app > .temper-tasks-page > .temper-work-intro > .temper-work-headline";
    assert_eq!(property_values(headline, "flex"), ["0 1 auto"]);
    assert_eq!(property_values(headline, "min-width"), ["0"]);

    let button = "#app > .temper-tasks-page > .temper-work-intro > button.temper-tasks-signal";
    for (property, value) in [
        ("flex", "none"),
        ("align-self", "baseline"),
        ("color", "var(--gf-signal)"),
        ("font", "500 16.33px/1.3 var(--gf-sans)"),
        ("text-decoration", "none"),
        ("white-space", "nowrap"),
    ] {
        assert_eq!(property_values(button, property), [value], "{property}");
    }
    let hover = "#app > .temper-tasks-page > .temper-work-intro > button.temper-tasks-signal:hover";
    assert_eq!(property_values(hover, "text-decoration"), ["underline"]);
    assert_eq!(property_values(hover, "text-underline-offset"), ["3px"]);
    assert_eq!(property_values("#app .temper-tasks-signal", "color"), ["var(--gf-signal)"]);
}

#[test]
fn tasks_rows_keep_aligned_tracks_and_cut_the_why_before_the_title() {
    let row = ".temper-tasks-row";
    assert_eq!(
        property_values(row, "grid-template-columns"),
        ["94px minmax(0, 1fr) 52px 44px", "7px minmax(0, 1fr) 52px 44px"]
    );
    assert_eq!(property_values(".temper-tasks-page .temper-work-rows", "margin-inline"), ["-8px"]);
    assert_eq!(property_values(row, "padding-inline"), ["8px"]);
    assert_eq!(property_values(row, "padding-block"), ["7px", "12px"]);
    assert_eq!(property_values(row, "font"), ["14px/20px var(--gf-sans)"]);
    assert_eq!(property_values(row, "border-bottom"), ["1px solid var(--gf-line)"]);
    let hover = property_values(".temper-tasks-row:hover", "background");
    assert_eq!(hover, ["var(--gf-home-row-hover)"]);
    assert_eq!(hover, property_values("#app > .temper-home .temper-home-rows > li > a:hover", "background"));
    assert_eq!(property_values(row, "text-decoration"), ["none"]);
    assert_eq!(
        property_values(".temper-tasks-row:hover :is(.temper-tasks-title, .temper-tasks-untitled)", "text-decoration"),
        [] as [&str; 0]
    );
    for selector in [row, ".temper-tasks-row:hover", ".temper-tasks-row:focus-visible"] {
        assert!(property_values(selector, "outline").is_empty(), "the shared focus ring applies");
    }
    assert_eq!(property_values(".temper-tasks-age", "text-align"), ["right"]);
    let title = ".temper-tasks-row-words:has(.temper-tasks-why) > :first-child";
    assert_eq!(property_values(title, "max-width"), ["70%", "100%"]);
    assert_eq!(property_values(title, "flex-shrink"), ["0"]);
    assert_eq!(property_values(".temper-tasks-row-words > *", "text-overflow"), ["ellipsis"]);
    assert_eq!(property_values(".temper-tasks-why", "flex"), ["1 1 0"]);
    assert_eq!(property_values(".temper-tasks-knob-label", "font-size"), ["12px"]);
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|body| body.contains(".temper-tasks-knob"))
        .expect("Tasks phone rules");
    assert_eq!(property_values_in(phone, ".temper-tasks-knob", "grid-template-columns"), ["minmax(0, 1fr)"]);
    assert_eq!(property_values_in(phone, row, "padding-block"), ["12px"]);
    assert_eq!(property_values_in(phone, row, "padding-inline"), [] as [&str; 0]);
    assert_eq!(property_values_in(phone, ".temper-tasks-row .temper-tasks-kind::before", "margin-inline-end"), ["0"]);
    for selector in [".temper-tasks-kind-name", ".temper-tasks-why"] {
        assert_eq!(property_values_in(phone, selector, "display"), ["none"]);
    }
}

#[test]
fn tasks_detail_uses_work_width_and_phone_facts() {
    let work = "#app > .temper-work-page";
    let detail = "#app > .temper-tasks-detail";
    assert_eq!(property_values(work, "max-width"), ["calc(var(--temper-column) + 96px)"]);
    assert!(property_values(detail, "max-width").is_empty(), "the shared Work width applies");
    let facts = ".temper-tasks-detail-facts";
    assert_eq!(property_values(facts, "grid-template-columns"), ["repeat(2, minmax(0, 1fr))", "minmax(0, 1fr)"]);
    let phone: Vec<_> = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .flat_map(|body| property_values_in(body, facts, "grid-template-columns"))
        .collect();
    assert_eq!(phone, ["minmax(0, 1fr)"]);
}

#[test]
fn tasks_transcript_contains_scroll_below_its_head() {
    let port = ".temper-tasks-transcript-scroll";
    assert_eq!(property_values(".temper-tasks-transcript-head", "position"), [] as [&str; 0]);
    assert_eq!(property_values(".temper-tasks-transcript", "overflow"), [] as [&str; 0]);
    assert_eq!(property_values(port, "border"), [] as [&str; 0]);
    assert_eq!(property_values(port, "overflow"), ["auto"]);
    assert_eq!(property_values(port, "overscroll-behavior"), ["contain"]);
    let desktop = "clamp(240px, calc(100dvh - var(--temper-tasks-scroll-top, 0px) - 32px), 560px)";
    assert_eq!(property_values(port, "max-height"), [desktop, "60dvh"]);
    let phone: Vec<_> = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .flat_map(|body| property_values_in(body, port, "max-height"))
        .collect();
    assert_eq!(phone, ["60dvh"]);
    let fade = ".temper-tasks-transcript-box:has(> .temper-tasks-transcript-scroll[data-scrolled])::before";
    assert_eq!(property_values(fade, "height"), ["28px"]);
    assert_eq!(property_values(fade, "pointer-events"), ["none"]);
    let latest = ".temper-tasks-transcript-box > .temper-tasks-transcript-latest";
    assert_eq!(property_values(latest, "position"), ["absolute"]);
    assert_eq!(property_values(latest, "inset-inline-end"), ["20px"]);
    assert_eq!(property_values(latest, "bottom"), ["8px"]);
}

#[test]
fn a_tasks_run_cuts_only_its_name_on_one_line() {
    let summary = ".temper-tasks-transcript .temper-tasks-run > summary";
    assert_eq!(property_values(summary, "display"), ["flex"]);
    assert_eq!(property_values(summary, "flex-wrap"), ["nowrap"]);
    assert_eq!(property_values(summary, "white-space"), ["nowrap"]);
    let name = format!(r#"{summary} > [id^="skein-ui-disclosure-name-"]"#);
    assert_eq!(property_values(&name, "flex"), ["0 1 auto"]);
    assert_eq!(property_values(&name, "min-width"), ["0"]);
    assert_eq!(property_values(&name, "overflow"), ["hidden"]);
    assert_eq!(property_values(&name, "text-overflow"), ["ellipsis"]);
    for fixed in [
        format!("{summary}::before"),
        format!(r#"{summary} > [id^="skein-ui-description-"]"#),
        format!("{summary}::after"),
    ] {
        assert_eq!(property_values(&fixed, "flex"), ["none"], "{fixed}");
        assert!(property_values(&fixed, "text-overflow").is_empty(), "{fixed}");
    }
}

#[test]
fn each_phone_target_stands_44_pixels() {
    let mut rules = Vec::new();
    for body in media_blocks("@media (max-width: 760px)") {
        for rule in body.split('}') {
            if let Some((selectors, declarations)) = rule.split_once('{') {
                // A section comment is not part of its first selector.
                let selectors = selectors.rsplit("*/").next().unwrap();
                rules.push((selectors.trim(), declarations));
            }
        }
    }
    for target in [
        "#app > .temper-rail .temper-projects > summary",
        "#app > .temper-rail > .temper-night-switch::after",
        "#app > .temper-top > .temper-night-switch::after",
        "#app > .temper-tabbar > a",
        "#app > .temper-session .temper-session-composer > button::after",
        "#app > .temper-session .temper-model > summary::before",
        "#app > .temper-session .temper-model-menu button::before",
        "#app > .temper-session .temper-model-menu a::before",
        "#app > .temper-session .temper-model-find",
        "#app > .temper-session .temper-crumbs > .temper-back::after",
        "#app > .temper-session .temper-session-right > button::after",
        "#app > .temper-home .temper-need-acts .temper-recommended",
        "#app > .temper-home .temper-need-card > .temper-need-more",
        "#app > .temper-home .temper-home-acts > :is(a, button)::after",
        "#app > .temper-home .temper-home-small::after",
        "#app > .temper-home .temper-home-skip::after",
        "#app > .temper-home .temper-home-head > :is(a, button)::after",
        "#app > .temper-home > .temper-home-phone > a",
        "#app > .temper-home .temper-home-rows > li > a",
        "#app .temper-need-detail .temper-ask-choices button:not(.temper-need-tell > button)",
        "#app .temper-need-detail .temper-ask-choices a.temper-recommended",
        "#app .temper-need-detail .temper-ask-choices > details > summary",
        "#app > .temper-need-detail .temper-need-tell > button::after",
        "#app > .temper-need-detail .temper-ask-quiet::after",
        "#app > :is(.temper-need-detail, .temper-tasks-question) .temper-ask-saw > summary::after",
        "#app > .temper-need-detail .temper-ask-context > a::after",
        "#app > .temper-needs .temper-needs-home::after",
        "#app .temper-decision-act > button::after",
        "#app > :is(.temper-home, .temper-needs) .temper-answered-undo::after",
        "#app > .temper-need-detail .temper-tasks-detail-body > .temper-work-kicker::after",
        "#app > .temper-work-page .temper-work-chip::after",
        "#app > .temper-home .temper-home-list button.temper-flight-tag::after",
        "#app > .temper-home .temper-home-list .temper-work-section-head > a::after",
        "#app > .temper-settings .temper-settings-row :is(button, a)",
    ] {
        assert!(
            rules.iter().any(|(selectors, declarations)| {
                selectors.split(",\n").any(|selector| selector.trim() == target)
                    && declarations.split(';').any(|declaration| {
                        let Some((property, value)) = declaration.split_once(':') else { return false };
                        property.trim() == "min-height"
                            && value
                                .trim()
                                .strip_suffix("px")
                                .and_then(|n| n.parse::<u32>().ok())
                                .is_some_and(|height| height >= 44)
                    })
            }),
            "phone target needs at least 44 px: {target}"
        );
    }
}

#[test]
fn the_top_bar_night_switch_keeps_the_requested_rules() {
    for rule in [
        r"#app > .temper-top > .temper-night-switch { position: relative; flex: none; width: 30px; height: 30px; margin: 0 -6px 0 0; padding: 0; font-size: 0; border: 0; border-radius: 8px; background: none; color: var(--gf-muted); cursor: pointer; }",
        r"#app > .temper-top > .temper-night-switch::before { content: ''; position: absolute; inset: 7px; background: currentColor;
  -webkit-mask: url(files/moon.svg) center / contain no-repeat;
          mask: url(files/moon.svg) center / contain no-repeat; }",
        r#"#app > .temper-top > .temper-night-switch[aria-pressed="true"]::before { -webkit-mask-image: url(files/sun.svg); mask-image: url(files/sun.svg); }"#,
        r"#app > .temper-top > .temper-night-switch:hover { background: var(--gf-hover); color: var(--gf-ink); }",
        r"@media (max-width: 760px) {
  #app > .temper-top > .temper-night-switch::after { content: ''; position: absolute; inset: 50% auto auto 50%; min-width: 44px; min-height: 44px; transform: translate(-50%, -50%); }
}",
    ] {
        assert!(CSS.contains(rule), "missing top-bar switch rule: {rule}");
    }
}

#[test]
fn the_top_bar_brand_keeps_the_left_edge_without_steps() {
    assert!(CSS.contains("#app > .temper-top > .temper-brand { margin-right: auto; }"));
}

#[test]
fn account_rows_keep_the_requested_quiet_rules() {
    for rule in [
        "#app > .temper-settings .temper-settings-row > .temper-account-check, #app > .temper-settings .temper-settings-row > .temper-account-pays { font-size: 13.5px; color: var(--gf-muted); }",
        "#app > .temper-settings .temper-settings-row :is(button, a), #app > .temper-settings .temper-settings-row li > :is(button, a),\n#app > .temper-settings .temper-settings-section-head > .temper-settings-btn, #app > .temper-settings .temper-settings-sign-out .temper-settings-btn {\n  min-height: 32px; padding: 5px 10px; border: 0; border-radius: 6px; background: none; color: var(--gf-muted); font-size: 13.5px; font-weight: 400; }",
        "#app > .temper-settings .temper-settings-row :is(button, a):hover, #app > .temper-settings .temper-settings-section-head > .temper-settings-btn:hover,\n#app > .temper-settings .temper-settings-sign-out .temper-settings-btn:hover { background: var(--gf-hover); color: var(--gf-ink); }",
        "#app > .temper-settings .temper-settings-row li > button:first-of-type { margin-left: -10px; }",
        "#app > .temper-settings .temper-settings-row > .temper-account-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; margin: 10px 0 0 -10px; }",
        "#app > .temper-settings .temper-account-acts > .temper-account-remove { margin-left: auto; }",
        "#app > .temper-settings .temper-account-acts > .temper-account-remove:hover { color: var(--temper-red); }",
        "#app > .temper-settings .temper-account-acts > .temper-account-move, #app > .temper-settings .temper-settings-row li > .temper-account-move { min-width: 32px; justify-content: center; padding: 5px 0; font-size: 0; }",
        "#app > .temper-settings .temper-account-up::before { content: '↑'; font-size: 15px; }",
        "#app > .temper-settings .temper-account-down::before { content: '↓'; font-size: 15px; }",
        "@media (max-width: 760px) {\n  #app > .temper-settings .temper-settings-row :is(button, a) { min-height: 44px; }\n}",
    ] {
        assert!(CSS.contains(rule), "missing account-row rule: {rule}");
    }
    for old in [
        ".temper-settings-row :is(button, a) { display: inline-flex; align-items: center; gap: 8px; min-height: 40px;",
        ".temper-settings-row li > :is(button, a) { min-height: 34px;",
        ".temper-settings .temper-settings-small { min-height: 34px;",
        ".temper-settings-row .temper-flow-primary { border-color:",
    ] {
        assert!(!CSS.contains(old), "replaced box rule remains: {old}");
    }
}

#[test]
fn welcome_column_keeps_the_requested_padding() {
    assert!(CSS.contains(
        "#app > .temper-welcome { width: min(680px, 100%); margin: 0 auto; padding: 40px 24px; display: flex; flex-direction: column; font-size: 15px; letter-spacing: normal; }"
    ), "the wide welcome column has 40px top and bottom padding");
    let mut phone_rule = false;
    for block in CSS.split("\n@media (max-width: 760px) {\n").skip(1) {
        let Some((rules, _)) = block.split_once("\n}") else { continue };
        if rules.contains("#app > .temper-welcome { padding: 16px 20px 56px; }") {
            phone_rule = true;
            break;
        }
    }
    assert!(phone_rule, "the phone welcome column keeps its padding inside the phone media query");
    assert!(!CSS.contains("padding: 40px 24px 80px"), "the replaced welcome padding is gone");
}

#[test]
fn playground_tour_icons_keep_their_day_and_night_tints() {
    for (selector, background, ink) in [
        (".temper-playground-card-icon", "#dbe9fc", "#26538b"),
        (".temper-playground-card-milestone .temper-playground-card-icon", "#d2eef0", "#006369"),
        (":root[data-night] .temper-playground-card-icon", "rgba(88, 148, 224, .2)", "#b8d7ff"),
        (
            ":root[data-night] .temper-playground-card-milestone .temper-playground-card-icon",
            "rgba(0, 169, 177, .2)",
            "#a1e2e5",
        ),
    ] {
        assert_eq!(property_values(selector, "background"), [background], "{selector}");
        assert_eq!(property_values(selector, "color"), [ink], "{selector}");
    }
}

#[test]
fn playground_tours_go_to_one_column_at_760_pixels() {
    let selector = ".temper-playground-tours";
    let tracks = "grid-template-columns";
    assert_eq!(property_values(selector, tracks), ["repeat(2, minmax(0, 1fr))", "minmax(0, 1fr)"]);
    assert!(
        media_blocks("@media (max-width: 760px)")
            .iter()
            .any(|block| property_values_in(block, selector, tracks) == ["minmax(0, 1fr)"]),
        "the single track is a phone rule",
    );
}

#[test]
fn playground_desktop_reserves_a_track_and_scrolls_only_the_timeline() {
    let grid = "#app:has(> .temper-playground-panel)";
    assert_eq!(property_values(grid, "grid-template-columns"), ["232px minmax(0, 1fr) 288px"]);
    assert!(
        media_blocks("@media (width > 760px)").into_iter().any(|block| {
            property_values_in(block, grid, "grid-template-columns") == ["232px minmax(0, 1fr) 288px"]
        })
    );
    assert_eq!(
        property_values("#app:has(> .temper-playground-panel):has(> .temper-mode-split)", "grid-template-columns"),
        ["56px minmax(0, 1fr) 288px"]
    );
    assert_eq!(
        property_values("#app:has(> .temper-rail)", "grid-template-columns"),
        ["232px minmax(0, 1fr)", "minmax(0, 1fr)"]
    );

    let card = "#app > .temper-playground-panel";
    assert_eq!(property_values(card, "width").first().copied(), Some("264px"));
    assert_eq!(property_values(card, "inset"), ["12px 12px 12px auto"]);
    assert_eq!(property_values(card, "overflow"), ["hidden"]);
    let body = ".temper-playground-panel-body";
    assert_eq!(property_values(body, "min-height"), ["0"]);
    assert_eq!(property_values(body, "overflow-y"), ["auto"]);
    for fixed in [".temper-playground-panel-head", ".temper-playground-panel-foot"] {
        assert_eq!(property_values(fixed, "flex"), ["none"]);
    }
}

#[test]
fn playground_phone_bar_and_sheet_keep_the_page_acts_clear() {
    let compact = "#app > .temper-playground-compact";
    let phone_compact = "#app > .temper-playground-compact:not(.temper-playground-desktop)";
    let bar = ".temper-playground-compact > .temper-playground-bar";
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|block| property_values_in(block, bar, "display") == ["grid"])
        .expect("the bar appears at phone widths");
    assert_eq!(property_values_in(phone, phone_compact, "inset"), ["auto 8px var(--tour-phone-inset) 8px"]);
    assert_eq!(property_values(compact, "display"), ["none"]);
    assert_eq!(property_values_in(phone, phone_compact, "display"), ["block"]);
    assert_eq!(property_values(bar, "display"), ["grid"]);
    assert_eq!(
        property_values_in(
            phone,
            ":root:has(#app > .temper-playground-compact):not(:has(#app > .temper-session))",
            "scroll-padding-bottom"
        ),
        ["calc(128px + env(safe-area-inset-bottom))"],
    );
    assert_eq!(property_values_in(phone, "#app > .temper-playground-panel", "display"), ["none"]);
    assert_eq!(
        property_values_in(
            phone,
            "#app:has(> .temper-playground-compact):has(> :is(.temper-agent-page, .temper-session))",
            "padding-bottom"
        ),
        ["calc(var(--tour-phone-inset) + var(--tour-phone-bar))"]
    );
    assert_eq!(
        property_values_in(
            phone,
            ".temper-playground-bar > :is(.temper-playground-step, .temper-playground-panel-what)",
            "grid-area"
        ),
        ["2 / 2 / auto / 4"]
    );
    assert_eq!(property_values("#app > dialog.temper-playground-sheet[open]", "display"), ["flex"]);
    assert_eq!(property_values("#app > dialog.temper-playground-sheet:not([open])", "display"), ["none"]);
    assert_eq!(
        property_values("#app > dialog.temper-playground-sheet", "max-height"),
        ["calc(100dvh - 8px - max(8px, env(safe-area-inset-bottom)))"]
    );
}

#[test]
fn playground_busy_and_exit_foot_remain_visible_on_a_phone() {
    let status = "#app > .temper-playground-panel:is(.temper-playground-restarting, :has(> .temper-playground-panel-foot > :is(p, [role=status], [role=alert])))";
    assert!(
        media_blocks("@media (max-width: 760px)")
            .into_iter()
            .any(|block| { property_values_in(block, status, "display") == ["flex"] })
    );
    assert_eq!(property_values(status, "inset"), ["auto 8px var(--tour-phone-inset) 8px"]);
    let frame = "#app:has(> :is(.temper-playground-panel, .temper-playground-sheet).temper-playground-restarting) > :is(main, .temper-rail, .temper-tabbar)";
    assert_eq!(property_values(frame, "opacity"), [".5"]);
    assert_eq!(property_values(frame, "pointer-events"), ["none"]);
    assert_eq!(property_values(".temper-playground-panel-acts button:disabled", "opacity"), [".5"]);
    assert_eq!(
        property_values(".temper-playground-panel-acts button.temper-playground-busy::before", "animation"),
        ["temper-welcome-spin .8s linear infinite"]
    );
}

#[test]
fn playground_timeline_keeps_its_tints_without_requiring_motion() {
    let person = ".temper-playground-yours > .temper-playground-node";
    let live = ".temper-playground-live > .temper-playground-node::before";
    assert_eq!(property_values(person, "animation"), ["temper-playground-call 2.4s ease-out infinite", "none"]);
    assert!(media_blocks("@media (prefers-reduced-motion: reduce)").into_iter().any(|block| {
        property_values_in(block, person, "animation") == ["none"]
            && property_values_in(block, live, "animation") == ["none"]
    }));
    let surfaces = ":is(.temper-playground-panel, .temper-playground-sheet, .temper-playground-bar)";
    assert_eq!(property_values(surfaces, "--tour-ink"), ["#26538b"]);
    assert_eq!(property_values(&format!(":root[data-night] {surfaces}"), "--tour-ink"), ["#b8d7ff"]);
    assert_eq!(
        property_values(":root[data-night] .temper-playground-bar.temper-playground-tour-milestone", "--tour-ink"),
        ["#a1e2e5"]
    );
}

#[test]
fn playground_arrival_keeps_the_native_dialog_look() {
    let guide = "#app > dialog.temper-playground-guide";
    assert_eq!(property_values(guide, "border"), ["0"]);
    assert_eq!(property_values(guide, "border-radius"), ["16px"]);
    assert_eq!(property_values(guide, "padding"), ["28px 28px 20px"]);
    assert!(property_values(guide, "z-index").is_empty(), "the modal's top layer supplies its stacking");
    for retired in [
        ".temper-playground-tag",
        ".temper-playground-list",
        ".temper-playground-ring",
        ":not(.temper-playground-tour)",
    ] {
        assert!(!CSS.contains(retired), "the stylesheet no longer uses {retired}");
    }
}

#[test]
fn night_sheets_lift_above_the_page() {
    let sheets = concat!(
        ":root[data-night] #app :is(dialog.temper-welcome-sheet, dialog.temper-confirm, .temper-sheet, dialog.temper-connect-sheet,\n",
        "    dialog.temper-gallery, dialog.temper-new-chat-sheet, dialog.temper-playground-guide, dialog.temper-playground-sheet)",
    );
    assert_eq!(property_values("html:root[data-night]:has(#app)", "--gf-backdrop"), ["rgba(0, 0, 0, .62)"]);
    for (property, value) in [
        ("--gf-surface", "#323230"),
        ("--gf-line", "#42413d"),
        ("--gf-line-2", "#56554f"),
        ("background", "var(--gf-surface)"),
        ("box-shadow", "0 24px 64px rgba(0, 0, 0, .5), 0 0 0 1px var(--gf-line-2)"),
    ] {
        assert_eq!(property_values(sheets, property), [value], "{property}");
    }
}

#[test]
fn new_chat_has_a_borderless_wrapping_terminal_prompt() {
    let prompt = ".temper-new-chat-sheet > .temper-new-chat-prompt";
    for (property, value) in [
        ("border", "0"),
        ("border-radius", "8px"),
        ("padding", "14px 16px"),
        ("background", "#141413"),
        ("color", "#8f8d86"),
        ("font", "400 13px/1.6 ui-monospace, SFMono-Regular, Menlo, Consolas, 'Liberation Mono', monospace"),
        ("overflow-wrap", "anywhere"),
    ] {
        assert_eq!(property_values(prompt, property), [value], "{property}");
    }
    assert_eq!(property_values(".temper-new-chat-prompt > .temper-new-chat-caret", "color"), ["#edece7"]);
}

#[test]
fn welcome_shows_a_spinner_and_holds_setup_while_the_playground_starts() {
    let busy = "#app > .temper-welcome .temper-welcome-card > button.temper-welcome-starting";
    assert_eq!(property_values(busy, "cursor"), ["progress"]);
    assert_eq!(property_values(busy, "opacity"), ["1"]);
    let spinner = ".temper-welcome-starting::before";
    assert_eq!(property_values(spinner, "width"), ["13px"]);
    assert_eq!(property_values(spinner, "height"), ["13px"]);
    assert_eq!(property_values(spinner, "border-top-color"), ["var(--gf-ink-2)"]);
    assert_eq!(property_values(spinner, "animation"), ["temper-welcome-spin .8s linear infinite"]);
    assert!(CSS.contains("@keyframes temper-welcome-spin { to { transform: rotate(360deg); } }"));
    assert!(
        media_blocks("@media (prefers-reduced-motion: reduce)").iter().any(|block| property_values_in(
            block,
            spinner,
            "animation-duration"
        ) == ["2.4s"]),
        "the spinner slows under reduced motion",
    );
    let held = "#app > .temper-welcome .temper-welcome-card > a.temper-welcome-held";
    assert_eq!(property_values(held, "opacity"), [".45"]);
    assert_eq!(property_values(held, "pointer-events"), ["none"]);
}

#[test]
fn account_usage_keeps_the_requested_rules() {
    for rule in [
        "#app > .temper-settings .temper-settings-row > summary > .temper-usage { display: grid; gap: 4px; margin-top: 10px; }",
        "#app > .temper-settings .temper-usage-window { display: grid; grid-template-columns: 48px 120px 36px minmax(0, 1fr); align-items: center; column-gap: 12px; font-size: 13px; line-height: 1.6; color: var(--gf-muted); font-variant-numeric: tabular-nums; }",
        "#app > .temper-settings .temper-usage-bar { height: 4px; border-radius: 2px; background: linear-gradient(to right, var(--gf-ink-2) 0 var(--skein-ui-progress, 0%), var(--gf-line) var(--skein-ui-progress, 0%) 100%); }",
        "#app > .temper-settings .temper-usage-bar { font-size: 0; overflow: hidden; }",
        "#app > .temper-settings .temper-usage-window.temper-usage-warned > .temper-usage-bar { background: linear-gradient(to right, var(--temper-amber) 0 var(--skein-ui-progress, 0%), var(--gf-line) var(--skein-ui-progress, 0%) 100%); }",
        "#app > .temper-settings .temper-usage-window.temper-usage-limited > .temper-usage-bar { background: var(--temper-red); }",
        "#app > .temper-settings .temper-usage-used { text-align: right; color: var(--gf-ink); }",
        "#app > .temper-settings .temper-usage-pace { min-width: 0; color: var(--gf-faint); }",
        "#app > .temper-settings .temper-usage-fills { color: var(--temper-amber); }",
        "@media (max-width: 760px) {\n  #app > .temper-settings .temper-usage-window { grid-template-columns: 48px minmax(0, 1fr) 36px; }\n  #app > .temper-settings .temper-usage-pace { grid-column: 2 / -1; }\n}",
    ] {
        assert!(CSS.contains(rule), "missing usage rule: {rule}");
    }
    for old in [
        ".temper-usage-window { display: grid; grid-template-columns: 40px ",
        ".temper-usage-window { grid-template-columns: 40px ",
    ] {
        assert!(!CSS.contains(old), "replaced usage name column remains: {old}");
    }
}

/// The browser chat's card hides progress steps (temper/docs/design/client/web/testing.md, 6).
#[test]
fn a_browser_chat_card_hides_its_steps() {
    let rule = CSS
        .split_once("#app > .temper-session .temper-task-card > :is(.temper-meta, .temper-steps) {")
        .expect("chat card's hidden parts")
        .1
        .split_once('}')
        .expect("style rule")
        .0;
    assert!(rule.contains("display: none;"), "chat cards hide their progress steps");
}

#[test]
fn project_tell_keeps_the_field_and_footer_in_the_column() {
    assert_eq!(property_values(".temper-work-section-head", "border-bottom"), ["1px solid var(--gf-line)"]);
    for (property, value) in
        [("width", "100%"), ("min-height", "72px"), ("border", "1px solid var(--gf-line-2)"), ("border-radius", "8px")]
    {
        assert_eq!(property_values(".temper-tell-field", property), [value]);
    }
    assert_eq!(property_values(".temper-tell > .temper-tell-field", "background"), ["var(--gf-surface)"]);
    assert_eq!(property_values(".temper-tell-foot", "display"), ["flex"]);
    assert_eq!(property_values(".temper-tell-foot", "flex-wrap"), ["wrap"]);
    let meta = ".temper-tell-foot > .temper-tell-meta";
    assert_eq!(property_values(meta, "font-size"), ["12px"]);
    assert_eq!(property_values(meta, "color"), ["var(--gf-faint)"]);
    assert_eq!(property_values(".temper-tell-foot > .temper-tell-acts", "margin-left"), ["auto"]);
    assert_eq!(property_values(".temper-tell .temper-tell-acts > button", "min-height"), ["34px"]);
    let acts = ":is(.temper-tell, .temper-tell-page) .temper-tell-acts";
    assert_eq!(property_values(&format!("{acts} > button"), "border"), ["1px solid var(--gf-line-2)"]);
    assert_eq!(property_values(&format!("{acts} > .temper-ask-quiet"), "border-color"), ["transparent"]);
}

#[test]
fn phone_tell_rules_keep_the_controls_usable() {
    for rule in [
        ".temper-tell-page .temper-tell-acts > button { min-height: 44px; }",
        ".temper-tell-top > a, .temper-tell-link { display: inline-flex; align-items: center; min-height: 44px; }",
        "#app > .temper-needs .temper-tell { display: none; }",
        ".temper-tell-page .temper-tell-field { min-height: 120px; }",
    ] {
        assert!(CSS.contains(rule), "phone Tell rule: {rule}");
    }
}

#[test]
fn home_modes_share_kept_cells_and_ink_marks_the_pressed_icon() {
    let cell = ":is(.temper-home-top-states, .temper-home-area)";
    assert_eq!(property_values(cell, "display"), ["grid"]);
    assert_eq!(property_values(&format!("{cell} > *"), "grid-area"), ["1 / 1"]);
    assert_eq!(property_values(".temper-home-hidden", "visibility"), ["hidden"]);
    assert_eq!(property_values("#app > .temper-home .temper-home-top-line .temper-home-kicker", "font-size"), ["15px"]);
    let switch = "#app > .temper-home .temper-home-switch";
    let button = format!("{switch} > button");
    let pressed = format!("{button}[aria-pressed=true]");
    assert_eq!(property_values(switch, "padding"), ["3px"]);
    assert_eq!(property_values(switch, "gap"), ["2px"]);
    assert_eq!(property_values(&format!("{switch}:empty"), "inline-size"), ["68px"]);
    assert_eq!(property_values(&format!("{switch}:empty"), "block-size"), ["32px"]);
    assert_eq!(property_values(&button, "width"), ["30px"]);
    assert_eq!(property_values(&button, "height"), ["26px"]);
    assert_eq!(property_values(&pressed, "background"), ["var(--gf-surface)"]);
    assert_eq!(property_values(&format!("html:root[data-night] {pressed}"), "background"), ["#3b3b37"]);
    assert_eq!(property_values(&pressed, "box-shadow"), ["0 1px 2px var(--gf-selection-shadow)"]);
    let icon = ".temper-home-switch > button::before";
    assert_eq!(property_values(icon, "width"), ["16px"]);
    assert_eq!(property_values(icon, "height"), ["16px"]);
    assert_eq!(property_values(icon, "background"), ["var(--gf-muted)"]);
    assert_eq!(
        property_values(".temper-home-switch > button[aria-pressed=true]::before", "background"),
        ["var(--gf-ink)"]
    );
    assert_eq!(property_values(icon, "mask"), ["url(files/home-brief.svg) center / contain no-repeat"]);
    assert_eq!(
        property_values(".temper-home-switch > button:last-child::before", "mask-image"),
        ["url(files/home-dashboard.svg)"]
    );
    assert_eq!(property_values(".temper-home-switch > button::after", "font"), ["12px/1.5 var(--gf-sans)"]);
    let caption = ".temper-home-switch > button:is(:hover, :focus-visible)::after";
    assert_eq!(property_values(caption, "opacity"), ["1"]);
    assert_eq!(property_values(caption, "transition-delay"), ["0.25s"]);
    assert_eq!(property_values(".temper-home-points", "font-size"), ["16px"]);
    assert_eq!(property_values(".temper-home-points", "color"), ["var(--gf-ink-2)"]);
    assert_eq!(property_values(".temper-home-points", "gap"), ["6px"]);
    for (property, value) in [("white-space", "nowrap"), ("overflow", "hidden"), ("text-overflow", "ellipsis")] {
        assert_eq!(property_values(".temper-home-points > li", property), [value]);
    }
}

#[test]
fn dashboard_tiles_keep_their_grid_type_and_signals() {
    let grid = ".temper-home-tiles";
    assert_eq!(
        property_values(grid, "grid-template-columns"),
        ["repeat(4, minmax(0, 1fr))", "repeat(2, minmax(0, 1fr))"]
    );
    assert_eq!(property_values(grid, "gap"), ["12px", "8px"]);
    assert_eq!(property_values(grid, "block-size"), ["100%"]);
    assert_eq!(property_values(".temper-home-area", "min-block-size"), ["205px", "302px"]);
    assert_eq!(property_values(grid, "grid-template-rows"), ["minmax(0, 1fr)", "repeat(2, minmax(0, 1fr))"]);
    assert_eq!(property_values(".temper-home-tile-foot", "margin-block-start"), ["auto"]);
    let wide_only = ".temper-home-tile-wide-only";
    let narrow_only = ".temper-home-tile-narrow-only";
    assert_eq!(property_values(wide_only, "display"), ["none"]);
    assert_eq!(property_values(narrow_only, "display"), ["none", "block"]);
    assert!(media_blocks("@media (max-width: 760px)").into_iter().any(|body| {
        property_values_in(body, wide_only, "display") == ["none"]
            && property_values_in(body, narrow_only, "display") == ["block"]
    }));
    let tile = ".temper-home-tiles .temper-home-tile";
    for (property, value) in [
        ("display", "flex"),
        ("flex-direction", "column"),
        ("padding", "13px 14px 12px"),
        ("box-sizing", "border-box"),
        ("border", "1px solid var(--gf-line)"),
        ("border-radius", "10px"),
        ("background", "var(--gf-surface)"),
    ] {
        assert_eq!(property_values(tile, property), [value]);
    }
    assert_eq!(property_values(tile, "padding-block-start"), ["14px"]);
    let narrow_rules = media_blocks("@media (max-width: 760px)");
    assert!(narrow_rules.iter().any(|body| property_values_in(body, tile, "padding-block-start") == ["14px"]));
    assert!(
        narrow_rules
            .iter()
            .any(|body| property_values_in(body, "#app > .temper-home", "padding") == ["8px 20px 112px"])
    );
    let label = ".temper-home-tile-label";
    let number = ".temper-home-tile-number";
    let line = ".temper-home-tile-line";
    assert_eq!(property_values(label, "font"), ["12.5px/1.5 var(--gf-mono)"]);
    assert_eq!(property_values(number, "min-block-size"), ["1.2em"]);
    assert_eq!(property_values(label, "color"), ["var(--gf-muted)"]);
    assert_eq!(property_values(number, "color"), ["var(--gf-ink)"]);
    assert_eq!(property_values(number, "font"), ["500 34px/1.2 var(--gf-sans)"]);
    assert_eq!(property_values(number, "font-size"), ["28px"]);
    assert_eq!(property_values(number, "font-variant-numeric"), ["tabular-nums"]);
    for (property, value) in [
        ("font", "13.5px/1.2 var(--gf-sans)"),
        ("color", "var(--gf-muted)"),
        ("white-space", "nowrap"),
        ("overflow", "hidden"),
    ] {
        assert_eq!(property_values(line, property), [value]);
    }
    for selector in [label, number, line] {
        assert!(property_values(selector, "text-overflow").is_empty(), "{selector} must not elide");
    }
    assert_eq!(property_values(".temper-home-tile-branch-clip", "text-overflow"), ["ellipsis"]);
    assert_eq!(property_values(".temper-home-tile-faded", "opacity"), ["0.5"]);
    for (property, value) in [
        ("content", "\"\""),
        ("display", "inline-block"),
        ("inline-size", "7px"),
        ("block-size", "7px"),
        ("margin-inline-end", "7px"),
        ("border-radius", "50%"),
        ("vertical-align", "1px"),
        ("background", "var(--temper-home-kind, var(--gf-line-2))"),
    ] {
        assert_eq!(property_values(".temper-home-tile-kind::before", property), [value]);
    }
    for (mark, light, night) in [
        (1, "#16b09b", "#16b09b"),
        (2, "#ba93fb", "#ab79f5"),
        (3, "#305eb7", "#286cab"),
        (4, "#a82571", "#ae2c77"),
        (5, "#e19b1b", "#a36e09"),
    ] {
        let token = format!("--gf-kind-{mark}");
        assert_eq!(property_values(":root:has(#app > .temper-rail)", &token), [light]);
        assert_eq!(property_values(":root[data-night]:has(#app > .temper-rail)", &token), [night]);
        let kind = format!(".temper-home-tile-kind-{mark}");
        assert_eq!(property_values(&kind, "--temper-home-kind"), [format!("var({token})")]);
        assert!(property_values(&kind, "color").is_empty(), "mark changes the dot, not the words");
    }
    dashboard_tiles_use_semantic_selectors();
    assert_eq!(property_values(".temper-home-tile-red", "color"), ["var(--gf-signal)"]);
    assert_eq!(property_values(".temper-home-tile-number.temper-home-tile-landed-number", "color"), ["var(--gf-good)"]);
    assert_eq!(property_values(".temper-home-tile-hour", "color"), ["var(--gf-line-2)"]);
    assert_eq!(property_values(".temper-home-tile-after-read", "color"), ["var(--gf-good)"]);
}

fn dashboard_tiles_use_semantic_selectors() {
    for block in CSS.split('{') {
        let tail = block.rsplit('}').next().expect("CSS block tail");
        let selectors = tail.rsplit("*/").next().expect("selector after comments");
        if selectors.contains(".temper-home-tile") {
            for position in [
                ":nth-",
                ":first-child",
                ":last-child",
                ":only-child",
                ":first-of-type",
                ":last-of-type",
                ":only-of-type",
            ] {
                assert!(!selectors.contains(position), "Dashboard tile styles cannot depend on position: {selectors}");
            }
        }
    }
}

#[test]
fn dashboard_work_styles_its_states_without_borrowing_kind_marks_or_geometry() {
    let accent = ".temper-home-tiles .temper-home-tile-work-accent";
    assert_eq!(property_values(accent, "border-color"), ["var(--gf-signal-line)"]);
    for child in ["label", "number"] {
        let selector = format!(".temper-home-tile-work-accent > .temper-home-tile-{child}");
        assert_eq!(property_values(&selector, "color"), ["var(--gf-signal)"]);
    }
    let dot = ".temper-home-tile-work-state::before";
    for (property, value) in [
        ("content", "\"\""),
        ("display", "inline-block"),
        ("box-sizing", "border-box"),
        ("inline-size", "7px"),
        ("block-size", "7px"),
        ("margin-inline-end", "7px"),
        ("border-radius", "50%"),
        ("vertical-align", "1px"),
        ("background", "var(--temper-home-work-dot)"),
    ] {
        assert_eq!(property_values(dot, property), [value]);
    }
    assert!(property_values(dot, "border").is_empty(), "the default dot is filled");
    for (state, dot, words, ring) in [
        ("signal", "signal", "signal", false),
        ("repairing", "signal", "ink-2", true),
        ("landing", "good", "good", false),
        ("moving", "ink", "ink-2", false),
        ("muted", "muted", "muted", true),
    ] {
        let selector = format!(".temper-home-tile-work-{state}");
        assert_eq!(property_values(&selector, "--temper-home-work-dot"), [format!("var(--gf-{dot})")]);
        assert_eq!(property_values(&selector, "color"), [format!("var(--gf-{words})")]);
        let pseudo = format!(".temper-home-tile-work-state{selector}::before");
        let (border, background) = if ring {
            (&["1.5px solid var(--temper-home-work-dot)"][..], &["transparent"][..])
        } else {
            (&[][..], &[][..])
        };
        assert_eq!(property_values(&pseudo, "border"), border);
        assert_eq!(property_values(&pseudo, "background"), background);
    }
    for block in CSS.split('{') {
        let selectors = block.rsplit('}').next().unwrap().rsplit("*/").next().unwrap();
        if selectors.contains(".temper-home-tile-work-") {
            assert!(!selectors.contains(".temper-home-tile-kind"));
        }
    }
    for geometry in ["border", "border-width", "border-radius", "padding", "block-size", "inline-size"] {
        assert!(property_values(accent, geometry).is_empty(), "the accent changes only colour");
    }
}

#[test]
fn dashboard_fits_both_full_cuts_in_the_stock_tiles() {
    // Home §1.1 at 1366 × 745 and 485 px; the grid, padding, border and type are held above.
    const LABEL_BLOCK: f64 = 12.5 * 1.5;
    const WIDE_INSETS: f64 = 13.0 + 12.0 + 2.0;
    const NARROW_INSETS: f64 = 14.0 + 12.0 + 2.0;
    const WIDE_HEADLINE: f64 = 34.0 * 1.2;
    const NARROW_HEADLINE: f64 = 28.0 * 1.2;
    const WIDE_TILE: f64 = 205.0;
    const NARROW_TILE: f64 = (302.0 - 8.0) / 2.0;
    const LINE: f64 = 13.5 * 1.2;
    const TASK_ROW: f64 = 14.5;
    const NAME_GAP: f64 = 6.0;
    const WIDE_BRANCH_GAP: f64 = 8.0;
    const BASELINE_INSET: f64 = 3.0;
    const WIDE_CHART: f64 = 56.0;
    const NARROW_CHART: f64 = 36.0;
    let running = ".temper-home-tile-running";
    assert_eq!(property_values(running, "display"), ["flex"]);
    assert_eq!(property_values(running, "flex-direction"), ["column"]);
    for selector in [running, ".temper-home-tile-work-lines"] {
        assert_eq!(property_values(selector, "margin-block-start"), ["6px"]);
    }
    let phases = ".temper-home-tile-task-phases";
    assert_eq!(property_values(phases, "display"), ["grid"]);
    assert_eq!(property_values(phases, "grid-template-columns"), ["repeat(2, minmax(0, 1fr))"]);
    assert_eq!(property_values(phases, "column-gap"), ["8px"]);
    assert_eq!(property_values(phases, "grid-template-rows"), ["repeat(3, 14.5px)"]);
    assert_eq!(
        property_values(phases, "grid-template-areas"),
        ["\"idle queued\" \"waiting closing\" \"stuck paused\""]
    );
    for phase in ["idle", "queued", "waiting", "closing", "stuck", "paused"] {
        assert_eq!(property_values(&format!(".temper-home-tile-task-{phase}"), "grid-area"), [phase]);
    }
    let tasks_foot = ".temper-home-tile-tasks-foot";
    let running_line = format!("{running} > .temper-home-tile-line");
    for container in [running, phases, tasks_foot] {
        let selector = format!("{container} > .temper-home-tile-line");
        assert_eq!(property_values(&selector, "line-height"), ["14.5px"]);
        assert_eq!(property_values(&selector, "overflow"), ["visible"], "leave descenders whole in {container}");
        assert_eq!(property_values(&selector, "overflow-x"), ["clip"], "clip only sideways in {container}");
    }
    let compact = ".temper-home-tile-tasks-foot > .temper-home-tile-narrow-only";
    assert_eq!(property_values(compact, "inline-size"), ["100%"]);
    let branch = ".temper-home-tile-branch";
    let chart = ".temper-home-tile-hours";
    let branch_gap = "--temper-home-branch-gap";
    let tiles = ".temper-home-tiles";
    assert_eq!(property_values(tiles, branch_gap), ["8px", "0px"]);
    assert_eq!(property_values(branch, "margin-block-start"), ["var(--temper-home-branch-gap)"]);
    assert_eq!(property_values(chart, "block-size"), ["56px", "36px"]);
    assert_eq!(property_values(chart, "margin-block-end"), ["calc(var(--temper-home-branch-gap) + 3px)"]);
    assert_eq!(property_values(".temper-home-tile-caption", "min-block-size"), ["1lh"]);
    assert!(media_blocks("@media (max-width: 760px)").into_iter().any(|body| {
        property_values_in(body, &running_line, "line-height") == ["14.5px"]
            && property_values_in(body, tiles, branch_gap) == ["0px"]
            && property_values_in(body, chart, "block-size") == ["36px"]
    }));
    let suffix = ".temper-home-tile-tasks-suffix";
    assert_eq!(property_values(suffix, "font"), ["13.5px/1.2 var(--gf-sans)"]);
    assert_eq!(property_values(suffix, "color"), ["var(--gf-muted)"]);
    assert_eq!(property_values(suffix, "margin-inline-start"), ["6px"]);
    assert!(property_values(suffix, "display").is_empty(), "the suffix stays inline with the number");
    let wide_room = WIDE_TILE - WIDE_INSETS - LABEL_BLOCK - WIDE_HEADLINE;
    let narrow_room = NARROW_TILE - NARROW_INSETS - LABEL_BLOCK - NARROW_HEADLINE;
    let tasks = NAME_GAP + 4.0 * LINE + 3.0 * TASK_ROW;
    assert!(wide_room - tasks >= 4.0, "wide Tasks clears the fixed foot");
    assert!(NAME_GAP + 6.0 * LINE <= wide_room, "six wide Work lines fit");
    assert!(NAME_GAP + 7.0 * LINE > wide_room, "seven wide Work lines do not fit");
    for (room, branch_gap, chart) in [(wide_room, WIDE_BRANCH_GAP, WIDE_CHART), (narrow_room, 0.0, NARROW_CHART)] {
        assert!(4.0 * LINE + branch_gap <= room, "three train lines and the branch line");
        assert!(chart + branch_gap + BASELINE_INSET + LINE <= room, "chart aligned with train and a caption row");
    }
    assert!(NAME_GAP + 3.0 * LINE <= narrow_room, "three narrow Work lines fit");
    assert!(NAME_GAP + 3.0 * TASK_ROW + TASK_ROW <= narrow_room, "three narrow names and the total fit");
}

#[test]
fn home_lists_use_the_shown_content_height() {
    let list = ".temper-home-list";
    assert_eq!(property_values(list, "display"), ["flex"]);
    assert_eq!(property_values(list, "flex-direction"), ["column"]);
    assert_eq!(property_values(list, "gap"), ["60px", "32px"]);
    for property in ["block-size", "min-block-size", "grid-template-rows"] {
        assert!(property_values(list, property).is_empty(), "the shown rows size the list: {property}");
    }
    let empty = ".temper-home-empty-row";
    assert_eq!(property_values(empty, "min-block-size"), ["39px", "43px"]);
    assert!(property_values(empty, "border-bottom").is_empty(), "empty Progress rows are unruled");
}

#[test]
fn home_progress_uses_in_flight_columns_and_disclosure_rows() {
    let phone = media_blocks("@media (width < 760px)");
    let line = ".temper-home-purpose-line";
    for selector in [".temper-home-progress-rows", line] {
        assert_eq!(property_values(selector, "display"), ["grid"]);
        assert_eq!(property_values(selector, "column-gap"), ["12px"]);
        assert_eq!(
            property_values(selector, "grid-template-columns"),
            ["12px minmax(0, 1fr) 100px 52px 80px", "12px minmax(0, 1fr) 44px 80px",]
        );
        assert!(phone.iter().any(
            |body| property_values_in(body, selector, "grid-template-columns") == ["12px minmax(0, 1fr) 44px 80px"]
        ));
    }
    let pale = ".temper-home-pale-row";
    for selector in [line, pale] {
        assert_eq!(property_values(selector, "padding-block"), ["9px", "11px"]);
        assert_eq!(property_values(selector, "font"), ["14px/20px var(--gf-sans)"]);
        assert_eq!(property_values(selector, "border-bottom"), ["1px solid var(--gf-line)"]);
    }
    let note = ".temper-home-progress-note";
    assert_eq!(property_values(note, "min-block-size"), ["39px", "43px"]);
    assert_eq!(property_values(note, "font-size"), ["14px"]);
    assert_eq!(property_values(note, "color"), ["var(--gf-muted)"]);
    assert_eq!(property_values(note, "border-bottom"), [] as [&str; 0]);
    let caret = ".temper-home-purpose-caret";
    assert_eq!(property_values(caret, "font-size"), ["11px"]);
    assert_eq!(property_values(caret, "color"), ["var(--gf-faint)"]);
    assert_eq!(property_values(".temper-home-purpose > summary:hover", "background"), ["var(--gf-home-row-hover)"]);
    assert_eq!(
        property_values(".temper-home-purpose[open] .temper-home-purpose-caret::before", "content"),
        ["'▾' / ''"]
    );
    assert_eq!(property_values(".temper-home-purpose:not([open]) > .temper-home-purpose-pieces", "display"), ["none"]);
    let name = ".temper-home-purpose-name";
    for (property, value) in
        [("white-space", "nowrap"), ("overflow", "hidden"), ("text-overflow", "ellipsis"), ("color", "var(--gf-ink)")]
    {
        assert_eq!(property_values(name, property), [value]);
    }
    let pieces = ".temper-home-purpose > .temper-home-purpose-pieces";
    assert_eq!(
        property_values(pieces, "grid-template-columns"),
        ["max-content minmax(0, 1fr) 100px 52px 80px", "max-content minmax(0, 1fr) 44px 80px",]
    );
    assert_eq!(property_values(pieces, "margin-inline-start"), ["24px"]);
    assert_eq!(property_values(pieces, "border-bottom"), ["1px solid var(--gf-line)"]);
    let piece = ".temper-home-purpose-pieces > .temper-flight-line";
    assert_eq!(property_values(piece, "padding-block"), ["7px", "8px"]);
    assert_eq!(property_values(piece, "font-size"), ["13.5px"]);
    assert_eq!(property_values(piece, "border-bottom"), ["0"]);
    assert_eq!(property_values(".temper-home-purpose-pieces .temper-flight-name", "color"), ["var(--gf-ink-2)"]);
    for suffix in ["bar", "underway", "figure", "pieces", "name"] {
        assert!(!CSS.contains(&format!(".temper-home-progress-{suffix}")));
    }
}

const HOME_PALE: &str = ".temper-home-pale";
const HOME_PULSE: &str = ".temper-home-compact:has(.temper-home-pale)";
const HOME_SPINNER: &str = ".temper-home-spinner";

#[test]
fn home_writing_points_and_spinner_keep_their_look() {
    assert_eq!(property_values(HOME_PALE, "height"), ["10px"]);
    assert_eq!(property_values(HOME_PALE, "background"), ["var(--gf-line)"]);
    assert_eq!(property_values(HOME_PALE, "border-radius"), ["5px"]);
    assert_eq!(property_values(HOME_PALE, "opacity"), ["var(--temper-home-pale-opacity, 1)"]);
    assert_eq!(property_values(HOME_PULSE, "animation"), ["temper-home-pulse 1.6s ease-in-out infinite", "none"]);
    assert_eq!(property_values("50%", "--temper-home-pale-opacity"), [".4"]);
    let opacity = "@property --temper-home-pale-opacity";
    assert_eq!(property_values(opacity, "inherits"), ["true"]);
    assert_eq!(property_values(opacity, "initial-value"), ["1"]);
    assert_eq!(property_values(".temper-home-points", "line-height"), ["24px"]);
    assert_eq!(property_values(".temper-home-points > li", "list-style"), ["none"]);
    assert_eq!(property_values(".temper-home-points", "list-style-position"), [] as [&str; 0]);
    for (property, value) in [
        ("content", "''"),
        ("display", "inline-block"),
        ("box-sizing", "border-box"),
        ("width", "7px"),
        ("height", "7px"),
        ("margin", "0 14px 0 1px"),
        ("border-radius", "50%"),
        ("vertical-align", "2px"),
        ("background", "var(--gf-faint)"),
    ] {
        assert_eq!(property_values(".temper-home-points > li::before", property), [value]);
    }
    for (point, width) in [(1, "86%"), (2, "72%"), (3, "80%"), (4, "58%")] {
        let selector = format!(".temper-home-points > li:nth-child({point}) > {HOME_PALE}");
        assert_eq!(property_values(&selector, "width"), [width]);
    }
    let writing = "#app > .temper-home .temper-home-byline.temper-home-writing";
    assert_eq!(property_values(writing, "color"), ["var(--gf-muted)"]);
    for (property, value) in [
        ("width", "9px"),
        ("height", "9px"),
        ("margin-inline-end", "7px"),
        ("border", "1.5px solid var(--gf-line-2)"),
        ("border-top-color", "var(--gf-muted)"),
        ("border-radius", "50%"),
    ] {
        assert_eq!(property_values(HOME_SPINNER, property), [value]);
    }
    assert_eq!(property_values(HOME_SPINNER, "animation"), ["temper-welcome-spin .9s linear infinite", "none"]);
}

#[test]
fn home_brief_dots_take_the_points_tone() {
    for (tone, background) in
        [("landed", "var(--gf-good)"), ("moving", "var(--gf-ink)"), ("trouble", "none"), ("needs", "var(--gf-signal)")]
    {
        let selector = format!(".temper-home-points > li.temper-home-point-{tone}::before");
        assert_eq!(property_values(&selector, "background"), [background], "{tone}");
    }
    let trouble = ".temper-home-points > li.temper-home-point-trouble::before";
    assert_eq!(property_values(trouble, "border"), ["1.5px solid var(--gf-signal)"]);
}

#[test]
fn pale_brief_points_have_no_dot() {
    assert_eq!(property_values(".temper-home-points > li:has(> .temper-home-pale)::before", "content"), ["none"]);
}

#[test]
fn home_writing_time_is_faint_with_tabular_figures() {
    let time = ".temper-home-writing > .temper-home-writing-time";
    assert_eq!(property_values(time, "color"), ["var(--gf-faint)"]);
    assert_eq!(property_values(time, "font-variant-numeric"), ["tabular-nums"]);
}

#[test]
fn home_grouping_pale_rows_match_a_purpose_grid() {
    let pale = ".temper-home-pale-row";
    let name = ".temper-home-pale-row > :nth-child(1)";
    let bar = ".temper-home-pale-row > :nth-child(2)";
    let count = ".temper-home-pale-row > :nth-child(3)";
    assert_eq!(property_values(pale, "grid-template-columns"), ["subgrid"]);
    for (selector, column) in [(name, "2"), (bar, "3"), (count, "4")] {
        assert_eq!(property_values(selector, "grid-column"), [column]);
    }
    assert_eq!(property_values(".temper-home-pale-row::after", "height"), ["20px"]);
    assert_eq!(property_values(name, "width"), ["38%"]);
    for (row, width) in [(2, "52%"), (3, "30%")] {
        let selector = format!(".temper-home-pale-row:nth-child({row} of .temper-home-pale-row) > :nth-child(1)");
        assert_eq!(property_values(&selector, "width"), [width]);
    }
    assert_eq!(property_values(bar, "width"), ["100%"]);
    assert_eq!(property_values(bar, "height"), ["5px"]);
    assert_eq!(property_values(count, "width"), ["36px"]);
    assert_eq!(property_values(count, "justify-self"), ["end"]);
    let phone = media_blocks("@media (width < 760px)");
    assert!(phone.iter().any(|body| property_values_in(body, count, "display") == ["none"]));
}

#[test]
fn home_writing_stops_the_pulse_and_spin_under_reduced_motion() {
    let blocks = media_blocks("@media (prefers-reduced-motion: reduce)");
    for selector in [HOME_PULSE, HOME_PALE, HOME_SPINNER] {
        let animations: Vec<_> =
            blocks.iter().flat_map(|body| property_values_in(body, selector, "animation")).collect();
        assert_eq!(animations, ["none"], "{selector}");
    }
}

#[test]
fn settings_rail_lit_mark_eases_without_a_glow() {
    let mark = ".temper-way-rail-stop .temper-way-rail-mark";
    let lit = ".temper-way-rail-stop[data-rail-lit] .temper-way-rail-mark";
    assert_eq!(property_values(mark, "transition"), ["transform .25s", "none"]);
    assert_eq!(property_values(lit, "transform"), ["scale(1.4)", "none"]);
    for selector in [mark, lit] {
        assert!(property_values(selector, "filter").is_empty(), "{selector} must not glow");
    }
}

#[test]
fn settings_rail_hides_on_phones_and_leaves_a_whole_trail_without_motion() {
    let phone = media_blocks("@media (max-width: 760px)");
    assert!(phone.iter().any(|body| property_values_in(body, ".temper-way-rail", "display") == ["none"]));
    let reduced = media_blocks("@media (prefers-reduced-motion: reduce)");
    assert!(reduced.iter().any(|body| {
        property_values_in(body, ".temper-way-rail-figure[data-drawn] > svg .temper-way-rail-road", "stroke-width")
            == ["3"]
            && property_values_in(body, ".temper-way-rail-dot", "display") == ["none"]
            && property_values_in(body, ".temper-way-rail-stop[data-rail-lit] .temper-way-rail-mark", "transform")
                == ["none"]
    }));
    assert_eq!(property_values(".temper-way-rail-card", "width"), ["340px"]);
    assert_eq!(property_values(".temper-way-rail-card:popover-open", "position"), ["fixed"]);
    assert_eq!(
        property_values(
            ".temper-way-rail-figure[data-drawn] > svg .temper-way-rail-stop[data-rail-focus] .temper-way-rail-hit",
            "stroke"
        ),
        ["var(--gf-composer-focus-line)"]
    );
    assert_eq!(
        property_values(
            ".temper-way-rail-figure[data-rail-local] .temper-way-rail-hit ~ .temper-way-rail-words",
            "pointer-events"
        ),
        ["all"],
        "a long label remains a hit target beyond its stop's column"
    );
}

#[test]
fn phone_way_views_show_only_the_readable_stop_list() {
    let phone = media_blocks("@media (max-width: 760px)")
        .into_iter()
        .find(|body| body.contains(".temper-way-rail {"))
        .expect("the ways rail phone cut");
    assert_eq!(property_values_in(phone, ":is(.temper-view, .temper-gallery) .temper-way-rail", "display"), ["block"]);
    for selector in [
        ":is(.temper-view, .temper-gallery) .temper-way-rail-figure > svg",
        ":is(.temper-view, .temper-gallery) .temper-way-rail-key",
    ] {
        assert_eq!(property_values_in(phone, selector, "display"), ["none"]);
    }
    let list = ":is(.temper-view, .temper-gallery) .temper-way-rail-figure[data-drawn] > .temper-way-rail-stops";
    for (property, value) in [
        ("position", "static"),
        ("width", "auto"),
        ("height", "auto"),
        ("overflow", "visible"),
        ("clip-path", "none"),
        ("white-space", "normal"),
    ] {
        assert_eq!(property_values_in(phone, list, property), [value], "{property}");
    }
}

#[test]
fn phone_keeps_the_dashboard_landing_time_and_title_but_hides_the_suffix_and_commit() {
    let phone = media_blocks("@media (width < 760px)")
        .into_iter()
        .find(|body| body.contains(".temper-work-day-row"))
        .expect("the Work landing phone cut");
    assert_eq!(property_values_in(phone, ".temper-work-day-row", "grid-template-columns"), ["86px minmax(0, 1fr)"]);
    for suffix in [".temper-work-day-inside", ".temper-work-day-commit"] {
        assert_eq!(property_values_in(phone, suffix, "display"), ["none"]);
    }
    for kept in [".temper-work-day-time", ".temper-work-day-title"] {
        assert!(!property_values_in(phone, kept, "display").contains(&"none"));
    }
}

#[test]
fn work_flight_uses_one_subgrid_and_leaves_sixty_characters_at_1366() {
    let rows = ".temper-flight-rows";
    assert_eq!(property_values(rows, "display"), ["grid"]);
    assert_eq!(
        property_values(rows, "grid-template-columns"),
        ["max-content minmax(0, 1fr) 100px 52px max-content", "max-content minmax(0, 1fr) 44px max-content"]
    );
    assert_eq!(property_values(rows, "column-gap"), ["12px"]);
    for subgrid in [".temper-flight-line", ".temper-flight-detail"] {
        assert_eq!(property_values(subgrid, "display"), ["grid"]);
        assert_eq!(property_values(subgrid, "grid-column"), ["1 / -1"]);
        assert_eq!(property_values(subgrid, "grid-template-columns"), ["subgrid"]);
        assert_eq!(property_values(subgrid, "min-width"), ["0"]);
    }
    let line = ".temper-flight-line";
    assert_eq!(property_values(line, "padding-block"), ["9px", "11px"]);
    assert_eq!(property_values(line, "border-bottom"), ["1px solid var(--gf-line)"]);
    assert_eq!(property_values(line, "font"), ["14px/20px var(--gf-sans)"]);
    assert_eq!(property_values(".temper-flight-tag", "font"), ["500 12px/18px var(--gf-sans)"]);
    assert_eq!(property_values(".temper-flight-count", "text-align"), ["right"]);
    assert_eq!(property_values(".temper-flight-count", "font"), ["12px/20px var(--gf-mono)"]);
    assert_eq!(property_values(".temper-flight-state", "font-size"), ["13px"]);
    assert_eq!(property_values(".temper-flight-detail", "font"), ["13.5px/22px var(--gf-sans)"]);
    assert_eq!(property_values("#app:has(> .temper-rail)", "grid-template-columns")[0], "232px minmax(0, 1fr)");
    assert_eq!(property_values(":root", "--temper-column"), ["760px"]);
    assert_eq!(property_values("#app > .temper-work-page", "max-width"), ["calc(var(--temper-column) + 96px)"]);
    assert_eq!(property_values("#app > .temper-work-page", "padding")[0], "64px 48px 96px");
    // Width budget, without printing a page. At 1366 the rail leaves room for the
    // capped column and both gutters. Budget 74px for “milestone” including padding,
    // 64px for temper's widest 13px state (84px for “implementing”),
    // and 7px per character of an ordinary title.
    let max_column: u32 = property_values(":root", "--temper-column")[0].strip_suffix("px").unwrap().parse().unwrap();
    let column = (1366 - 232 - 2 * 48).min(max_column);
    let title_room = column - 74 - 100 - 52 - 64 - 4 * 12;
    assert_eq!(title_room, 422);
    assert!(title_room >= 60 * 7);
    let title_room_with_way_word = column - 74 - 100 - 52 - 84 - 4 * 12;
    assert_eq!(title_room_with_way_word, 402);
    assert_eq!(title_room_with_way_word / 7, 57);
}

#[test]
fn work_flight_protects_the_red_mark_and_cuts_the_open_names_on_phones() {
    let name = ".temper-flight-name";
    assert_eq!(property_values(name, "min-width"), ["0"]);
    assert_eq!(property_values(name, "display"), ["flex"]);
    assert_eq!(property_values(name, "grid-column"), ["2"]);
    assert_eq!(property_values(name, "gap"), ["8px"]);
    assert_eq!(property_values(".temper-flight-reds", "flex"), ["none"]);
    assert_eq!(property_values(".temper-flight-reds", "white-space"), ["nowrap"]);
    assert_eq!(property_values(".temper-flight-reds", "font"), ["12px/20px var(--gf-mono)"]);
    assert_eq!(property_values(".temper-flight-link", "min-width"), ["0"]);
    assert_eq!(property_values(".temper-flight-link", "white-space"), ["nowrap"]);
    assert_eq!(property_values(".temper-flight-link", "overflow"), ["hidden"]);
    assert_eq!(property_values(".temper-flight-link", "text-overflow"), ["ellipsis"]);
    assert_eq!(property_values(".temper-flight-detail .temper-flight-state", "contain"), ["inline-size"]);
    let phone = media_blocks("@media (width < 760px)")
        .into_iter()
        .find(|body| body.contains(".temper-flight-rows"))
        .expect("the compact phone cut");
    assert_eq!(property_values_in(phone, ".temper-flight-line", "padding-block"), ["11px"]);
    assert_eq!(property_values_in(phone, ".temper-flight-count", "display"), ["none"]);
    assert_eq!(property_values_in(phone, ".temper-flight-state", "grid-column"), ["4"]);
    assert_eq!(property_values_in(phone, ".temper-flight-detail .temper-flight-name", "grid-column"), ["1 / 4"]);
}

#[test]
fn work_flight_paints_each_share_and_keeps_state_and_night_tag_colours() {
    assert_eq!(property_values(".temper-flight-bar", "grid-column"), ["3"]);
    assert_eq!(property_values(".temper-flight-bar", "height"), ["5px"]);
    assert_eq!(property_values(".temper-flight-bar", "width"), ["100%"]);
    assert_eq!(property_values(".temper-flight-share", "flex"), ["1 0 var(--skein-ui-progress, 0%)"]);
    assert_eq!(property_values(".temper-flight-segments .temper-flight-share", "flex"), ["1 1 0"]);
    assert_eq!(property_values(".temper-flight-segments > div", "gap"), ["3px"]);
    assert_eq!(property_values(".temper-flight-done", "background"), ["var(--gf-ink)"]);
    assert_eq!(property_values(".temper-flight-live", "background"), ["var(--gf-goal-running)"]);
    assert_eq!(property_values(".temper-flight-waiting", "box-shadow"), ["inset 0 0 0 1px var(--gf-line-2)"]);
    assert_eq!(property_values(".temper-flight-rest", "background"), ["var(--gf-line)"]);
    for (selector, color) in [
        (".temper-flight-state", "var(--gf-ink-2)"),
        (".temper-flight-muted", "var(--gf-muted)"),
        (".temper-flight-reds", "var(--gf-signal)"),
        (".temper-flight-signal", "var(--gf-signal)"),
        (".temper-flight-good", "var(--gf-good)"),
    ] {
        assert_eq!(property_values(selector, "color"), [color]);
    }
    assert_eq!(
        property_values("button.temper-flight-tag[aria-expanded=true]", "box-shadow"),
        ["inset 0 0 0 1px currentColor"]
    );
    // A line in flight (temper/docs/design/client/pages/work.md, 1).
    for (tag, bg, ink, night_bg, night_ink) in [
        ("1", "#dbe9fc", "#26538b", "rgba(88, 148, 224, .2)", "#b8d7ff"),
        ("2", "#efe3f7", "#663f7c", "rgba(173, 121, 203, .2)", "#e3c9f4"),
        ("3", "#d2eef0", "#006369", "rgba(0, 169, 177, .2)", "#a1e2e5"),
        ("4", "#f3e6d2", "#724900", "rgba(189, 135, 28, .2)", "#ecd0a5"),
        ("5", "#fbe0e3", "#813645", "rgba(212, 110, 128, .2)", "#fcc3ca"),
        ("6", "#deedda", "#2f6024", "rgba(101, 165, 86, .2)", "#bedfb7"),
    ] {
        let day = format!(".temper-flight-way-{tag}");
        let night = format!(":root[data-night] {day}");
        for (selector, bg, ink) in [(&day, bg, ink), (&night, night_bg, night_ink)] {
            assert_eq!(property_values(selector, "background"), [bg], "{selector}: background");
            assert_eq!(property_values(selector, "color"), [ink], "{selector}: color");
        }
    }
    assert_eq!(property_values(".temper-flight-way-other", "box-shadow"), ["inset 0 0 0 1px var(--gf-line-2)"]);
    assert_eq!(property_values(".temper-flight-recipe", "flex"), ["0 0 58px"]);
}

#[test]
fn an_empty_flight_track_sweeps_unless_motion_is_reduced() {
    let track = ".temper-flight-bar.temper-flight-empty";
    let band = ".temper-flight-sweep::after";
    assert_eq!(property_values(track, "background"), ["var(--gf-line)"]);
    for (property, value) in [
        ("content", "\"\""),
        ("position", "absolute"),
        ("inset", "0 auto 0 -40%"),
        ("width", "40%"),
        ("background", "linear-gradient(90deg, transparent, var(--gf-goal-running), transparent)"),
        ("animation", "temper-flight-sweep 3.2s ease-in-out infinite"),
    ] {
        assert_eq!(property_values(band, property), [value]);
    }
    let keyframes = media_blocks("@keyframes temper-flight-sweep");
    let [stops] = keyframes.as_slice() else { panic!("one sweep keyframes rule") };
    assert_eq!(property_values_in(stops, "0%", "left"), ["-40%"]);
    assert_eq!(property_values_in(stops, "60%, 100%", "left"), ["100%"]);
    let reduced = media_blocks("@media (prefers-reduced-motion: reduce)")
        .into_iter()
        .find(|body| body.contains(band))
        .expect("the sweep's reduced motion rule");
    assert_eq!(property_values_in(reduced, band, "display"), ["none"]);
}

#[test]
fn work_history_aligns_both_grids_and_keeps_age_on_phones() {
    assert_eq!(
        property_values(".temper-work-history .temper-flight-rows", "grid-template-columns"),
        ["76px minmax(0, 1fr) 100px 52px 64px", "76px minmax(0, 1fr) 44px 64px",]
    );
    let age = ".temper-work-history .temper-work-ended-rows .temper-flight-count";
    assert_eq!(property_values(age, "grid-column"), ["3"]);
    assert_eq!(property_values(age, "display"), ["block"]);
    assert_eq!(property_values(".temper-work-history .temper-flight-tag", "text-overflow"), ["ellipsis"]);
}

#[test]
fn work_and_tasks_facts_keep_their_ink_and_use_a_token_underline() {
    let run = ".temper-piece-facts > a.temper-piece-run";
    let task = ".temper-tasks-fact a";
    for selector in [run, task] {
        assert_eq!(property_values(selector, "color"), ["inherit"]);
        assert_eq!(property_values(selector, "text-decoration"), ["underline"]);
        assert_eq!(property_values(selector, "text-decoration-color"), ["var(--gf-line-2)"]);
        assert_eq!(property_values(selector, "text-underline-offset"), ["3px"]);
        assert_eq!(property_values(&format!("{selector}:hover"), "text-decoration-color"), ["var(--gf-ink)"]);
    }
    assert_eq!(property_values(&format!("{run}:hover"), "color"), ["var(--gf-ink)"]);
    assert_eq!(property_values(".temper-tasks-question .temper-tasks-fact a", "color"), [] as [&str; 0]);
}

#[test]
fn tasks_question_applies_the_look_overlay_and_shared_disclosure() {
    for rule in [
        ".temper-tasks-detail-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }",
        ".temper-tasks-detail-head > .temper-tasks-kind-open { --temper-home-kind: var(--gf-signal); }",
        ".temper-tasks-waiting { color: var(--gf-signal); }",
        ".temper-tasks-answer { display: flex; flex-direction: column; gap: 6px; padding: 12px 16px 14px; border-radius: 10px; background: var(--gf-good-pale); }",
        ".temper-tasks-answer-head { display: flex; align-items: baseline; gap: 8px; font-size: 14px; }",
        ".temper-tasks-answer-head::before { content: \"✓\"; color: var(--gf-good); font-weight: 600; }",
        ".temper-tasks-answer-label { font-weight: 500; color: var(--gf-ink); }",
        ".temper-tasks-answer-when { margin-inline-start: auto; font: 12px/20px var(--gf-mono); color: var(--gf-muted); }",
        ".temper-tasks-answer-words { color: var(--gf-ink-2); font-size: 15px; line-height: 1.5; }",
        ".temper-tasks-asked { line-height: 1.5; }",
        ".temper-tasks-offered h2 { margin: 0 0 8px; font: 500 13px/20px var(--gf-sans); color: var(--gf-muted); }",
        ".temper-tasks-offered ul { display: flex; flex-direction: column; gap: 6px; margin: 0; padding: 0; list-style: none; }",
        ".temper-tasks-offered li { display: flex; align-items: baseline; gap: 10px; padding: 2px 0 2px 12px; border-inline-start: 2px solid var(--gf-line); font-size: 14px; color: var(--gf-ink-2); }",
        ".temper-tasks-offered-tag { flex: none; margin-inline-start: auto; font-size: 12px; color: var(--gf-muted); }",
        ".temper-tasks-offered-chosen > :first-child::before { content: \"✓\"; margin-inline-end: 8px; color: var(--gf-good); font-weight: 600; }",
    ] {
        assert!(CSS.contains(rule), "missing Tasks question rule: {rule}");
    }
    let saw = ":is(.temper-need-detail, .temper-tasks-question, .temper-home) .temper-ask-saw";
    for (selector, property, value) in [
        (saw.to_owned(), "color", "var(--gf-muted)"),
        (format!("{saw} summary"), "cursor", "pointer"),
        (format!("#app > {saw} p"), "margin", "6px 0 0"),
    ] {
        assert_eq!(property_values(&selector, property), [value]);
    }
    let phone = media_blocks("@media (max-width: 760px)");
    assert!(phone.iter().any(|css| css.contains(
        ".temper-tasks-offered li { flex-direction: column; gap: 2px; }\n  .temper-tasks-offered-tag { margin-inline-start: 0; }"
    )));
    let saw_summary = "#app > :is(.temper-need-detail, .temper-tasks-question) .temper-ask-saw > summary";
    assert!(phone.iter().any(|css| {
        property_values_in(css, saw_summary, "position") == ["relative"]
            && property_values_in(css, &format!("{saw_summary}::after"), "min-height") == ["44px"]
    }));
}
