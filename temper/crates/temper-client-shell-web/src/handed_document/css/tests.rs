use super::{Budget, MAX_BYTES, MAX_DECLARATIONS, MAX_RULES, MAX_SELECTOR_PARTS, MAX_SELECTORS, MAX_TOKENS};

#[test]
fn shares_css_byte_token_and_declaration_limits_across_blocks() {
    let comment = |room| format!("/*{}*/", "x".repeat(room));
    let comment_room = MAX_BYTES - "/* */".len() + 1;
    for (name, at_bound, extra) in [
        ("bytes", comment(comment_room), " "),
        ("tokens", ";".repeat(MAX_TOKENS), ";"),
        ("declarations", "x:0;".repeat(MAX_DECLARATIONS), "x:0"),
    ] {
        let mut budget = Budget::default();
        assert_eq!(budget.inline(&at_bound).as_deref(), Some(""), "{name} at the bound");
        assert_eq!(budget.inline(extra), None, "{name} past the bound");
    }
}

#[test]
fn bounds_rules_selector_lists_and_complexity_before_output() {
    const TWO_PARTS_PER_CLASS: usize = 2;
    const TWO_SELECTORS_PER_RULE: usize = 2;
    let compound = |parts| format!("{}{{}}", ".a".repeat(parts / TWO_PARTS_PER_CLASS));
    let rule_count = MAX_SELECTORS / TWO_SELECTORS_PER_RULE;
    for (name, at_bound, excess) in [
        ("rules", ".a{}".repeat(MAX_RULES), ".a{}".repeat(MAX_RULES + 1)),
        ("selectors", ".a,.b{}".repeat(rule_count), format!("{}.a,.b,.c{{}}", ".a,.b{}".repeat(rule_count - 1))),
        ("parts", compound(MAX_SELECTOR_PARTS), compound(MAX_SELECTOR_PARTS + TWO_PARTS_PER_CLASS)),
    ] {
        assert_eq!(Budget::default().stylesheet(&at_bound).as_deref(), Some(""), "{name} at the bound");
        assert_eq!(Budget::default().stylesheet(&excess), None, "{name} past the bound");
    }
}
