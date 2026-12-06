use super::{run_story, setup};
use skein_browser::boundary::Upload;
use skein_fake_person_browser::{
    Outcome, Play, Script, Step,
    harness::{Scripted, Shown},
    person::{Find, Step as PersonStep},
};
use skein_ui::Role;

#[test]
fn a_hosted_story_completes_each_file_step_with_the_scripted_browser() {
    let path: &[u8] = b"/files";
    let name: &[u8] = b"Take a file";
    let browser = Scripted::new()
        .page(path, Shown { nodes: vec![(b"textbox".as_slice().into(), name.into())], elements: vec![] });
    let files: Box<[Upload]> = Box::new([Upload {
        name: b"a.txt".as_slice().into(),
        kind: b"text/plain".as_slice().into(),
        bytes: b"hello".as_slice().into(),
    }]);
    let find = Find::exactly_named(Role::TextField, name);
    let mut story = Script::new(Box::new([
        Step::Person(PersonStep::Go { address: path.into() }),
        Step::Choose { files: files.clone() },
        Step::Drop { find: find.clone(), files: files.clone() },
        Step::Paste { find, files },
    ]));

    assert_eq!(run_story(&mut setup(vec![]), &mut [&mut story], browser).outcome, Outcome::Done);
    assert_eq!(story.at(), 4);
}
