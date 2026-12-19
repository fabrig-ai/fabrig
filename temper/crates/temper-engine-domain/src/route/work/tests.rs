//! The model a chat starts on: its person's preview, taken as the start's model flags.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
use super::*;
use jig_domain_core::Model;
use skein_lib::{List, Name};

const SOL: u8 = 0;
const OPUS: u8 = 1;
const HOLE: u8 = 2;
const LOW: u8 = 0;
const HIGH: u8 = 1;
const ULTRAFAST: &[u8] = b"ultrafast";
const ACCOUNT: u32 = 4;

/// Two models declaring [low, high], the second also the speed `ULTRAFAST`, and a hole after them.
fn catalogue() -> [Model; 3] {
    let scripted = jig_test_profile::scripted_model();
    let sol = Model { name: b"gpt-6.2-sol".as_slice().into(), ..scripted.clone() };
    let speed = jig_domain_core::Speed {
        name: ULTRAFAST.into(),
        also: Box::new([]),
        input_price: scripted.input_price,
        cached_price: scripted.cached_price,
        cache_write_price: scripted.cache_write_price,
        output_price: scripted.output_price,
    };
    let opus = Model { name: b"claude-opus-5-5".as_slice().into(), speeds: Box::new([speed]), ..scripted.clone() };
    [sol, opus, Model { name: Box::new([]), ..scripted }]
}

fn preview(model: u8, effort: Option<u8>, speed: Option<&[u8]>) -> tasks::LlmChoice {
    let speed = speed.map(|name| Name::from_checked(name).expect("fixture speed"));
    tasks::LlmChoice {
        account: None,
        main: Some(tasks::ModelEffort { model, effort, speed }),
        subagents: Some(Box::new([])),
        later: None,
    }
}

/// The project role of a person whose templates preview as `defaults` (template number, choice).
fn project(defaults: Vec<(u32, tasks::LlmChoice)>) -> documents::FrameProjectRole {
    let mut shown = List::with_capacity(4);
    for row in defaults {
        shown.push(row).expect("room for the fixture previews");
    }
    documents::FrameProjectRole {
        left_out: 0,
        members: 0,
        public: false,
        project: 1,
        role: jig_domain_people::Role::Owner,
        name: documents::Text { bytes: Box::from(&b"acme"[..]), cut: false },
        pool: None,
        creating: None,
        models: jig_domain_authority::Models::ALL,
        offer: List::with_capacity(0),
        defaults: shown,
        templates: List::with_capacity(0),
    }
}

fn flags(model: Option<&[u8]>, effort: Option<&[u8]>, speed: Option<&[u8]>, account: Option<u32>) -> WorkLlm {
    let text = |value: &[u8]| Box::from(value);
    WorkLlm { model: model.map(text), effort: effort.map(text), speed: speed.map(text), account }
}

#[test]
fn a_chats_model_flags_come_from_its_named_choice_else_its_persons_preview() {
    const SOL_NAME: &[u8] = b"gpt-6.2-sol";
    const OPUS_NAME: &[u8] = b"claude-opus-5-5";
    let opus_high = || project(vec![(1, preview(OPUS, Some(HIGH), None))]);
    let named_sol = || flags(Some(SOL_NAME), Some(b"low"), None, None);
    // (what, the project's previews, what the person named, the flags the chat starts with)
    let cases = [
        ("no project, no preview", None, None, None),
        ("a project without previews", Some(project(vec![])), None, None),
        (
            "a preview of another template than the chat's",
            Some(project(vec![(2, preview(OPUS, Some(HIGH), None))])),
            None,
            None,
        ),
        (
            "nothing named takes the preview",
            Some(opus_high()),
            None,
            Some(flags(Some(OPUS_NAME), Some(b"high"), None, None)),
        ),
        (
            "the preview's named effort and speed ride along",
            Some(project(vec![(1, preview(OPUS, Some(LOW), Some(ULTRAFAST)))])),
            None,
            Some(flags(Some(OPUS_NAME), Some(b"low"), Some(ULTRAFAST), None)),
        ),
        (
            "a preview speed its model lacks leaves the model alone",
            Some(project(vec![(1, preview(SOL, Some(LOW), Some(ULTRAFAST)))])),
            None,
            Some(flags(Some(SOL_NAME), None, None, None)),
        ),
        (
            "a preview effort its model lacks leaves the model alone",
            Some(project(vec![(1, preview(OPUS, Some(7), None))])),
            None,
            Some(flags(Some(OPUS_NAME), None, None, None)),
        ),
        (
            "a preview of a hole in the catalogue names no model",
            Some(project(vec![(1, preview(HOLE, None, None))])),
            None,
            None,
        ),
        (
            "a preview with no effort takes none",
            Some(project(vec![(1, preview(SOL, None, None))])),
            None,
            Some(flags(Some(SOL_NAME), None, None, None)),
        ),
        ("the person's named model beats the preview", Some(opus_high()), Some(named_sol()), Some(named_sol())),
        (
            "an account with no model takes the preview's model and effort",
            Some(opus_high()),
            Some(flags(None, None, None, Some(ACCOUNT))),
            Some(flags(Some(OPUS_NAME), Some(b"high"), None, Some(ACCOUNT))),
        ),
        (
            "an account with an effort of its own keeps it",
            Some(opus_high()),
            Some(flags(None, Some(b"low"), None, Some(ACCOUNT))),
            Some(flags(Some(OPUS_NAME), Some(b"low"), None, Some(ACCOUNT))),
        ),
        (
            "an account with a model of its own takes no preview",
            Some(opus_high()),
            Some(flags(Some(SOL_NAME), None, None, Some(ACCOUNT))),
            Some(flags(Some(SOL_NAME), None, None, Some(ACCOUNT))),
        ),
        (
            "an account with no preview to follow stays as named",
            None,
            Some(flags(None, None, None, Some(ACCOUNT))),
            Some(flags(None, None, None, Some(ACCOUNT))),
        ),
    ];
    let catalogue = catalogue();
    for (what, project, named, expected) in cases {
        assert_eq!(chat_flags(&catalogue, project.as_ref(), named), expected, "{what}");
    }
}
