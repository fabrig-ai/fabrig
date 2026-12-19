//! The change panel's approval wait reaches its requester through the real engine root.

// An enforced approval wait reaches the requester.
#[test]
fn landing_rule_approval_wait_is_visible_to_requester() {
    super::forge_routes::approval_identity::approval_wait_story();
}
