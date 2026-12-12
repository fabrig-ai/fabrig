use super::*;

fn take_edit(out: &mut Queue<Request>) -> (Key, c::ChangeSettings) {
    let Some(Request::Client(jig_client::Event::Send { key, request: jig_client::Ask::Jig(request), .. })) = out.pop()
    else {
        panic!("one settings write")
    };
    let c::Ask::ChangeSettings(edit) = *request else { panic!("change settings") };
    (key, edit)
}

fn projects(edit: &c::ChangeSettings) -> List<u32> {
    let item = edit.items.get(0).expect("one setting");
    assert_eq!(item.setting, SETTING);
    assert_eq!(edit.running, c::Running::Stays);
    let c::SettingEdit::Set(c::SettingSet { value: c::SettingValue::Application(bytes) }) = &item.edit else {
        panic!("application setting value")
    };
    w::RunConfinement::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap().projects
}

fn readout(projects: &[u32], inactive: &[u32], revision: u32) -> Readout {
    let value = w::RunConfinement { projects: List::from_boxed(projects.into()) }.encode(&w::CEILINGS).unwrap();
    let answer = w::SettingAnswer {
        value: Some(value),
        revision: Some(revision),
        files: List::with_capacity(0),
        areas_from: None,
        combine_from: None,
        stock: None,
        inactive: List::from_boxed(inactive.into()),
    };
    Readout::Family { family: wire::FORGE, record: Some(wire::setting_answer(&answer)) }
}

#[test]
fn a_stale_confinement_edit_reads_again_and_keeps_other_active_projects() {
    let limits = crate::tests::fixtures::limits().forge;
    let mut pages = Pages::new();
    let mut out = Queue::uncapped();
    pages.run_confinement.snapshot = Some(Snapshot { against: 7, projects: Box::new([3]) });
    send(&mut pages, limits, Intent { project: 2, on: true, retried: false }, &mut out);
    let (key, edit) = take_edit(&mut out);
    assert_eq!(edit.against, 7);
    assert_eq!(projects(&edit).as_slice(), [2, 3]);
    assert_eq!(pages.run_confinement.choice(3), Some(Choice { on: true, sending: true }));

    let stale = c::Answer::Refused { refusal: c::Refusal::Stale(c::RefusalStale { newest: 9 }), at: None };
    let outcome = Outcome::Answered(Answered::Jig(stale));
    assert!(told(&mut pages, limits, &Told::Answered { key, outcome }, &mut out));
    let Some(Request::Client(jig_client::Event::Read { handle, .. })) = out.pop() else {
        panic!("the fresh list must be read before retrying")
    };
    assert!(out.is_empty());
    assert!(told(&mut pages, limits, &Told::Page { handle, page: readout(&[3, 5, 99], &[99], 9) }, &mut out));
    let (key, edit) = take_edit(&mut out);
    assert_eq!(edit.against, 9);
    assert_eq!(projects(&edit).as_slice(), [2, 3, 5]);

    let changed = c::Outcome::SettingsChanged(c::OutcomeSettingsChanged { revision: 10 });
    let outcome = Outcome::Answered(Answered::Jig(c::Answer::Done(changed)));
    assert!(told(&mut pages, limits, &Told::Answered { key, outcome }, &mut out));
    assert_eq!(pages.take_run_confinement_answer(), Some(Answer::Saved { project: 2, on: true }));
    assert_eq!(pages.run_confinement.choice(2), Some(Choice { on: true, sending: false }));
    assert_eq!(pages.run_confinement.choice(5), Some(Choice { on: true, sending: false }));
}

#[test]
fn switching_off_removes_only_the_selected_project() {
    let before = Snapshot { against: 4, projects: Box::new([2, 3, 5]) };
    let after = before.edited(Intent { project: 3, on: false, retried: false });
    assert_eq!(after.projects.as_slice(), [2, 5]);
}
