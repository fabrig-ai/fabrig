//! Chromium scenarios through the shared real-loop rig.
use real::{Profile, Rig, Scenario, chromium};
pub use skein_browser_rig as real;
#[path = "suite/folds_away.rs"]
mod folds_away;
#[path = "suite/log_end.rs"]
mod log_end;
#[path = "suite/log_reading.rs"]
mod log_reading;

#[test]
fn chromium_reports_streamed_answers_and_the_leaving_documents_load() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Requests);
    rig.run();
    assert!(rig.root_closed && rig.exited && rig.child_closed);
}

#[test]
fn chromium_opens_finds_and_presses_a_button() {
    let chromium = chromium();
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium, &profile.0, Scenario::Button);
    rig.run();
    assert!(rig.root_closed && rig.exited && rig.child_closed);
    assert!(rig.version.starts_with(b"Chrome/"), "version: {}", String::from_utf8_lossy(&rig.version));
}

#[test]
fn a_heading_that_never_appears_fails_with_its_own_deadline_figures() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::MissingHeading);
    let report = rig.run_reporting_wait_failure().expect_err("the absent heading must expire its wait");
    assert!(report.contains("a Chromium expectation: patience 500000000 ns"), "{report}");
    assert!(rig.root_closed && rig.child_closed);
}

#[test]
fn a_render_between_mouse_down_and_up_keeps_the_click_only_on_the_held_element() {
    for replace in [true, false] {
        let update =
            if replace { "button.replaceWith(button.cloneNode(true))" } else { "button.dataset.updated='yes'" };
        let page = format!(
            r#"<!doctype html><button onmousedown="const button=this; {update}" onclick="document.querySelector('h1').textContent='Done'">Press</button><h1>Before</h1>"#
        );
        let profile = Profile::fresh();
        let mut rig = Rig::new(&chromium(), &profile.0, Scenario::MouseDown { replace });
        rig.fixed_page(page.into_bytes());
        rig.run();
    }
}

#[test]
fn chromium_selects_all_replaces_and_submits_a_form() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Form).run();
}

#[test]
fn chromium_rejects_a_covered_button() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Covered).run();
}

#[test]
fn chromium_scrolls_to_a_far_button() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Scroll).run();
}

#[test]
fn chromium_obeys_content_security_policy() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Csp).run();
}

#[test]
fn chromium_gives_a_fixed_page_chosen_dropped_and_pasted_files() {
    const PAGE: &[u8] = br#"<!doctype html>
        <button id="attach">Attach</button><input id="chooser" type="file" hidden>
        <button id="drop">Drop here</button><input id="paste" aria-label="Paste here">
        <h1>Ready</h1>
        <script>
        const attach = document.querySelector('#attach');
        const chooser = document.querySelector('#chooser');
        const drop = document.querySelector('#drop');
        const paste = document.querySelector('#paste');
        const heading = document.querySelector('h1');
        function show(events, files) {
            heading.textContent = events + ': ' + Array.from(files, file =>
                file.name + ' ' + file.type + ' ' + file.size).join(', ');
        }
        attach.onclick = () => chooser.click();
        const choosing = [];
        chooser.oninput = () => choosing.push('input');
        chooser.onchange = () => {
            choosing.push('change');
            show(choosing.join(','), chooser.files);
        };
        const dragging = [];
        for (const type of ['dragenter', 'dragover', 'drop']) {
            drop.addEventListener(type, event => {
                event.preventDefault();
                dragging.push(event.type);
                if (event.type === 'drop') show(dragging.join(','), event.dataTransfer.files);
            });
        }
        paste.onpaste = event => {
            if (document.activeElement === paste && event.clipboardData.types.join(',') === 'Files') {
                show(event.type, event.clipboardData.files);
            }
        };
        </script>"#;
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::FileGiving);
    rig.fixed_page(PAGE.to_vec());
    rig.run();
    assert!(rig.root_closed && rig.exited && rig.child_closed);
}

#[test]
fn chromium_reports_a_script_exception() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Throw).run();
}

#[test]
fn chromium_presses_an_svg_shape_through_its_figure_at_a_point() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Figure).run();
}

// A reload after either kind of exception must not race the kit's DOM/AX reads.
const RELOAD_SOURCES: &[(&str, &str)] = &[
    (
        "JavaScript",
        "Promise.resolve().then(() => { try { throw Error('reduction'); } finally { setTimeout(() => location.reload(), 0); } });",
    ),
    (
        "Wasm",
        "WebAssembly.instantiate(new Uint8Array([0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,2,1,0,7,8,1,4,116,114,97,112,0,0,10,5,1,3,0,0,11])).then(({instance}) => { try { instance.exports.trap(); } finally { setTimeout(() => location.reload(), 0); } });",
    ),
];
#[test]
#[expect(clippy::print_stderr, reason = "name each reload case before the browser runs it")]
fn chromium_survives_a_page_that_reloads_itself() {
    for (name, source) in RELOAD_SOURCES {
        eprintln!("reload case {name}");
        let page = format!(
            "<!doctype html><html><body><h1>Reloaded</h1><script>if (!sessionStorage.getItem('reload-fact')) {{ sessionStorage.setItem('reload-fact', '1'); document.querySelector('h1').textContent='Before'; {source} }}</script></body></html>"
        );
        let profile = Profile::fresh();
        let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Reduction);
        rig.fixed_page(page.into_bytes());
        rig.run();
    }
}

#[test]
fn chromium_accepts_the_closing_warning_on_a_reload() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Leave).run();
}
#[test]
fn chromium_dismisses_a_confirm_as_trouble() {
    let chromium = chromium();
    let profile = Profile::fresh();
    Rig::new(&chromium, &profile.0, Scenario::Confirm).run();
}

#[test]
fn chromium_refuses_a_scope_found_before_a_reload() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::ScopeReload);
    rig.fixed_page(
        b"<!doctype html><html><body><section aria-label='Scope'><h1>Inside</h1></section></body></html>".to_vec(),
    );
    rig.run();
}

const ATTRIBUTE_PAGE: &[u8] =
    b"<!doctype html><input type=hidden value='first' data-note='named'><input type=hidden value='second'>";
fn attribute_rig(
    selector: &'static [u8],
    name: &'static [u8],
    expected: &'static [u8],
    absent_selector: Option<&'static [u8]>,
) {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Attribute { selector, name, expected, absent_selector });
    rig.fixed_page(ATTRIBUTE_PAGE.to_vec());
    rig.run();
}
#[test]
fn chromium_reads_the_first_hidden_inputs_value_attribute() {
    attribute_rig(b"input[type=hidden]", b"value", b"first", Some(b".absent"));
}
#[test]
fn chromium_reads_a_named_markup_attribute() {
    attribute_rig(b"input", b"data-note", b"named", None);
}

#[test]
fn a_download_is_saved_in_the_persons_directory() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Download { allow: true });
    rig.run();
    let (name, path) = rig.downloaded.expect("completed download");
    assert_eq!(name.as_ref(), b"recording.txt");
    assert_eq!(path.parent(), Some(rig.download_directory.as_path()));
    assert_eq!(std::fs::read(path).expect("saved file"), b"recorded bytes");
}
#[test]
fn a_person_without_a_directory_downloads_nothing() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Download { allow: false });
    rig.run();
    assert!(rig.downloaded.is_none());
    assert!(!rig.download_directory.exists());
    assert!(rig.download_trouble, "Chromium 147 reports a denied download as Trouble::Download");
}
#[test]
fn a_letter_with_alt_and_shift_reaches_the_page() {
    let profile = Profile::fresh();
    Rig::new(&chromium(), &profile.0, Scenario::Letter).run();
}

#[test]
fn chromium_lists_a_pressed_tab_and_its_cut_opener_but_blocks_an_unpressed_opening() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Tabs);
    rig.fixed_page(br#"<!doctype html><button id="open">Open</button><button id="cut">Cut opener</button><h1>Before</h1><script src="/tabs.js"></script>"#.to_vec());
    rig.tab_script();
    rig.run();
    assert!(rig.root_closed && rig.exited && rig.child_closed);
}

#[test]
fn chromium_finds_and_presses_the_page_beside_its_loading_tab() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::TabBeside);
    rig.beside_page();
    rig.run();
}

#[test]
fn chromium_applies_each_requested_viewport_to_layout() {
    let profile = Profile::fresh();
    let mut rig = Rig::new(&chromium(), &profile.0, Scenario::Viewport);
    rig.fixed_page(b"<!doctype html><style>body{margin:0}h1{width:100vw;margin:0}</style><h1>Viewport</h1>".to_vec());
    rig.run();
}
