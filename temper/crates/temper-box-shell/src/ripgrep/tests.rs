use super::{needs_fetch, settings};

#[test]
fn fetch_requires_a_path_that_smith_cannot_find_rg_on() {
    assert!(needs_fetch(Some(b"/usr/bin:/bin"), |path| {
        assert_eq!(path, Some(b"/usr/bin:/bin".as_slice()));
        None
    }));
    assert!(!needs_fetch(Some(b"/usr/bin:/bin"), |_| Some("/usr/bin/rg".into())));
    assert!(!needs_fetch(None, |_| panic!("no PATH to extend")));
}

#[test]
fn the_box_passes_all_three_directories_to_the_ripgrep_child() {
    let flags = ["--config", "/cfg", "--data", "/d", "--cache", "/c"].map(|word| word.as_bytes().into());
    let (directories, _) = crate::directories::resolve(&flags, &[], b"/").expect("box directories");
    let environment = [(b"PATH".as_slice().into(), b"/usr/bin:/bin".as_slice().into())];
    let scheduled = settings(&environment, &directories, |_| None).expect("missing rg schedules a fetch");
    assert_eq!(scheduled.version.as_ref(), b"16.0.0");
    assert_eq!(scheduled.args[..2], [Box::from(b"internal".as_slice()), Box::from(b"fetch-ripgrep".as_slice())]);
    assert_eq!(scheduled.args[2..], flags);
    assert!(settings(&environment, &directories, |_| Some("/usr/bin/rg".into())).is_none());
    assert!(settings(&[], &directories, |_| panic!("no PATH to extend")).is_none());
}
