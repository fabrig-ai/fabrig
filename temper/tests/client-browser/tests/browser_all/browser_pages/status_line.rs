//! The chat bar's title is the only flexible part of a named wait (temper/docs/design/client/web/look-chats.md, 1).
use super::see;
use skein_fake_person::Find;
use skein_fake_person_browser::{
    Step,
    harness::{Origin, Page, Setup},
};
use skein_ui::Role;
use temper_client_browser_world::Stories;
use temper_client_shell_web::MAIN_CSS;

const HTML: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>Chat status line</title>
<link rel="stylesheet" href="/temper.css">
<style>* { font-family: system-ui !important; }</style>
<div id="app"><main class="temper-session"><form>
<div role="status" class="temper-status-line" aria-label="Waiting on a milestone: Agents judge; mechanics wait and prove · Running · 2 min"><div class="temper-status-star">✦</div><span>Waiting on a milestone: </span><span class="temper-status-title">Agents judge; mechanics wait and prove</span><span> · Running · 2 min</span></div>
</form></main></div>
<h1>Measuring</h1>
<script>
const row = document.querySelector('.temper-status-line');
const [star, lead, title, tail] = row.children;
row.style.width = '720px';
const widths = [star, lead, title, tail].map(node => node.getBoundingClientRect().width);
row.style.width = `${widths.reduce((sum, width) => sum + width, 0) + 14 - 70}px`;
const kept = [star, lead, tail].every((node, at) => {
  const box = node.getBoundingClientRect();
  return box.width === widths[at === 2 ? 3 : at] && node.scrollWidth <= node.clientWidth &&
    box.right <= row.getBoundingClientRect().right;
});
const style = getComputedStyle(title);
const clipped = title.clientWidth > 0 && title.scrollWidth > title.clientWidth &&
  style.textOverflow === 'ellipsis' && style.overflowX === 'hidden' && style.whiteSpace === 'nowrap';
const oneLine = lead.offsetHeight === tail.offsetHeight && row.offsetHeight === lead.offsetHeight;
if (kept && clipped && oneLine) document.querySelector('h1').textContent = 'Only the title is ellipsized';
</script>"#;

pub(super) fn a_narrow_status_line_ellipsizes_only_the_title(
    steps: &mut Vec<Step>,
    setup: &mut Setup<'_>,
    stories: &mut Stories,
) {
    // Use the shipped stylesheet in isolation from account, model and clock changes.
    let css = std::fs::read(MAIN_CSS).expect("read the shipped temper.css");
    let origin = u32::try_from(setup.origins.len()).expect("origin number fits");
    setup.origins.push(Origin {
        host: b"localhost".as_slice().into(),
        pages: vec![
            Page {
                path: b"/status-line".as_slice().into(),
                kind: b"text/html".as_slice().into(),
                body: HTML.as_bytes().into(),
                headers: vec![],
            },
            Page {
                path: b"/temper.css".as_slice().into(),
                kind: b"text/css".as_slice().into(),
                body: css.into_boxed_slice(),
                headers: vec![],
            },
        ],
    });
    stories.begin("a narrow status line ellipsizes only the title", steps);
    steps.extend([
        Step::Visit { origin, path: b"/status-line".as_slice().into() },
        see(Find::exactly_named(Role::Heading { level: 1 }, b"Only the title is ellipsized")),
        see(Find::exactly_named(
            Role::Status,
            "Waiting on a milestone: Agents judge; mechanics wait and prove · Running · 2 min".as_bytes(),
        )),
    ]);
}
