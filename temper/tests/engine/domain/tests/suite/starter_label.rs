//! The starter workflow's runner label is one rule of the setup step crate: the forge record's first label, else its
//! mode's own.
use temper_engine_domain_forge::{First, FirstState, Mode};
use temper_engine_domain_forge_setup::making::label;

#[test]
fn a_mode_without_a_recorded_label_has_its_own() {
    for (mode, own) in [
        (Mode::Owned, b"temper-host".as_slice()),
        (Mode::Fake, b"temper-host"),
        (Mode::Managed, b"docker"),
        (Mode::Connected, b"docker"),
    ] {
        assert_eq!(label(mode, None), own, "{mode:?}");
    }
}

#[test]
fn a_recorded_label_wins_in_every_mode() {
    for mode in [Mode::Owned, Mode::Fake, Mode::Managed, Mode::Connected] {
        assert_eq!(label(mode, Some(&first(b"my-runner"))), b"my-runner", "{mode:?}");
    }
}

fn first(label: &[u8]) -> First {
    First {
        playground: false,
        sample: false,
        org: b"org".as_slice().into(),
        repository: b"repo".as_slice().into(),
        state: FirstState::Making,
        label: label.into(),
    }
}
