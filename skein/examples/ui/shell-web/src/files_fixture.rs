//! The test page for browser files (skein/docs/design/ui/web/testing.md, section 3).
use skein_lib::Token;
use skein_ui::{Binding, Builder, Owner, Role, Run};
use skein_ui_web::{Look, files, inbox::Inbox};

const BOUND: files::Bound = files::Bound { files: 2, bytes: 16 };
const BUTTON: &[u8] = b"Pick files";

#[derive(Default)]
struct Reports {
    rows: Vec<String>,
}

impl Reports {
    fn add(&mut self, report: files::Report) {
        let (title, files, more) = match report {
            files::Report::Picked { token, files, more } => (format!("Picked {token}"), files, more),
            files::Report::Refused { token } => {
                self.rows.push(format!("Refused {token}"));
                return;
            }
            files::Report::Dropped { files, more } => (String::from("Dropped"), files, more),
            files::Report::Pasted { files, more } => (String::from("Pasted"), files, more),
        };
        self.rows.push(title);
        for file in files {
            let name = String::from_utf8_lossy(&file.name);
            let kind = String::from_utf8_lossy(&file.kind);
            let kind = if kind.is_empty() { "(no type)" } else { &kind };
            let read = match file.read {
                files::Read::Whole(_) => "Whole",
                files::Read::Past => "Past",
                files::Read::Unread => "Unread",
            };
            self.rows.push(format!("{name} · {kind} · {} bytes · {read}", file.size));
        }
        self.rows.push(format!("More: {more}"));
    }

    fn build(&self, builder: &mut Builder) {
        builder.open(Role::Page);
        builder.open(Role::Main);
        builder.open(Role::Button);
        builder.name(BUTTON);
        builder.bind(Binding { owner: Owner { number: 1 }, token: Token::new(1) });
        builder.close();
        if self.rows.is_empty() {
            line(builder, Role::Status, b"Ready");
        }
        for row in &self.rows {
            line(builder, Role::Paragraph, row.as_bytes());
        }
        builder.close();
        builder.close();
    }
}

fn line(builder: &mut Builder, role: Role, text: &[u8]) {
    builder.open(role);
    builder.text(Run::Plain, text);
    builder.close();
}

fn look() -> Look<'static> {
    Look {
        names: &[],
        pictures: &[],
        components: &[],
        elements: &[],
        decorative_text: &[],
        button_labels: &[],
        wrapped_disclosure_names: &[],
        draw: skein_ui_example_view::draw::draw,
    }
}

fn pick<R>(inbox: &Inbox<R>, wrap: fn(files::Report) -> R, token: u32, part: Option<impl FnOnce(u32, files::Bound)>) {
    if let Some(part) = part {
        part(token, BOUND);
    } else {
        inbox.raise(wrap(files::Report::Refused { token }));
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use web::start;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{BOUND, Inbox, Reports, files, look, pick};
    use skein_lib::Queue;
    use skein_ui::{Act, NodeId, View};
    use skein_ui_web::{
        files::web::Files,
        mapping::Primary,
        page::{Page, web::Dom},
    };
    use std::{cell::RefCell, rc::Rc};

    enum Report {
        Start,
        Act(NodeId, Act),
        Files(files::Report),
    }

    pub(crate) fn start(mount: web_sys::Element, primary: Primary, path: &str) {
        let query = path.split_once('?').map(|(_, query)| query);
        let at_start = query == Some("at-start");
        let limits = skein_ui_example_view::limits::limits();
        let page = Rc::new(RefCell::new(Page::new(look(), &limits, b"files", primary)));
        let inbox = Inbox::new();
        let part = (query != Some("no-files")).then(|| Files::new(Rc::clone(&inbox), Report::Files, BOUND));
        let dom = Dom::new(mount, &page, &inbox, Report::Act, &[]);
        let mut view = View::new(&limits);
        let mut patches = Queue::with_capacity(limits.patches);
        let mut token = 0_u32;
        let mut reports = Reports::default();
        inbox.start(Box::new(move |inbox| {
            while let Some(report) = inbox.next() {
                let requested = match report {
                    Report::Start => at_start,
                    Report::Act(node, act) => view.act(node, act).is_some(),
                    Report::Files(report) => {
                        reports.add(report);
                        false
                    }
                };
                if requested {
                    token = token.checked_add(1).expect("fixture token fits");
                    pick(
                        inbox,
                        Report::Files,
                        token,
                        part.as_ref().map(|files| |token, bound| files.pick(token, bound)),
                    );
                }
            }
            let revision = skein_lib::len_u64(reports.rows.len());
            if view.stale(revision) {
                let mut builder = view.builder();
                reports.build(&mut builder);
                view.finish(builder, revision, &mut patches);
                let patches: Vec<_> = std::iter::from_fn(|| patches.pop()).collect();
                let mut ops = Vec::new();
                page.borrow_mut().apply(&patches, &mut ops);
                dom.apply(&ops);
            }
        }));
        inbox.raise(Report::Start);
    }
}

#[cfg(test)]
mod tests {
    use super::{Inbox, Reports, files, look, pick};
    use skein_lib::Queue;
    use skein_ui::View;
    use skein_ui_web::{mapping::Primary, page::Page};

    #[test]
    fn without_the_part_each_pick_is_refused_at_once() {
        let inbox = Inbox::new();
        for token in [1, 2] {
            pick(&inbox, std::convert::identity, token, None::<fn(u32, files::Bound)>);
            assert_eq!(inbox.next(), Some(files::Report::Refused { token }));
            assert_eq!(inbox.next(), None);
        }
    }

    #[test]
    fn the_files_view_lists_reports_in_order_with_their_metadata_and_outcomes() {
        let file =
            |name: &[u8], kind: &[u8], size, read| files::File { name: name.into(), kind: kind.into(), size, read };
        let mut reports = Reports::default();
        reports.add(files::Report::Picked {
            token: 1,
            files: [
                file(b"first.txt", b"text/plain", 5, files::Read::Whole(b"hello".as_slice().into())),
                file(b"large", b"", 17, files::Read::Past),
            ]
            .into(),
            more: 1,
        });
        reports.add(files::Report::Refused { token: 2 });
        reports.add(files::Report::Dropped {
            files: [file(b"lost.png", b"image/png", 4, files::Read::Unread)].into(),
            more: 0,
        });
        reports.add(files::Report::Pasted {
            files: [file(b"shot.png", b"image/png", 1, files::Read::Whole([9].into()))].into(),
            more: 0,
        });
        let limits = skein_ui_example_view::limits::limits();
        let mut view = View::new(&limits);
        let mut built = view.builder();
        reports.build(&mut built);
        let mut patches = Queue::with_capacity(limits.patches);
        view.finish(built, 1, &mut patches);
        let patches: Vec<_> = std::iter::from_fn(|| patches.pop()).collect();
        let mut page = Page::new(look(), &limits, b"files", Primary::Control);
        page.apply(&patches, &mut Vec::new());
        let html = page.html();
        let mut tail = html.as_str();
        for words in [
            "Pick files",
            "Picked 1",
            "first.txt · text/plain · 5 bytes · Whole",
            "large · (no type) · 17 bytes · Past",
            "More: 1",
            "Refused 2",
            "Dropped",
            "lost.png · image/png · 4 bytes · Unread",
            "More: 0",
            "Pasted",
            "shot.png · image/png · 1 bytes · Whole",
            "More: 0",
        ] {
            tail = tail.split_once(words).unwrap_or_else(|| panic!("expected {words:?} in {tail}")).1;
        }
    }
}
