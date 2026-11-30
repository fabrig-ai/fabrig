//! Shared Markdown and flow test inputs (skein/docs/design/testing/layout.md, 1).
#![no_std]

pub const MARKDOWN_TABLE: &[u8] = include_str!("markdown/13.md").as_bytes();
pub const MARKDOWN_NUMBERED_LIST: &[u8] = include_str!("markdown/17.md").as_bytes();

pub const HOW_HELLO_WORKS: &[u8] = include_str!("flow/how-hello-works.md").as_bytes();
pub const REVIEW_FLOW: &[u8] = include_str!("flow/review.md").as_bytes();
pub const HOW_HELLO_WORKS_640_SVG: &str = include_str!("flow/how-hello-works.640.svg");
