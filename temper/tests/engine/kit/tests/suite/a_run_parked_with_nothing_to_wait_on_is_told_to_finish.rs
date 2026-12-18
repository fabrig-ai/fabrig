//! A producer that parks with no delegate and no question to wait on is woken at once and told nothing more will
//! come; it then goes on as its default does, and the change lands.
//!
//! There is no original: no test of the engine domain world tells it as a person sees it. The story drops the
//! wake's message number and the run's attempt count: it reads the words the run was handed and the file in main.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_run_parked_with_nothing_to_wait_on_is_told_to_finish() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.next(Who::Charter("implementer"), Act::Rest);
    d.run_until_quiet();
    let told = d.told(Who::Charter("implementer"));
    let nudge = b"Nothing more will come";
    assert!(told.iter().any(|words| words.starts_with(nudge)), "the parked run was told to finish: {told:?}");
    assert!(d.task(change).done, "the change landed: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
