//! Keep a semantic node's viewport box (ui/web/patches.md, section 1).
use crate::BrowserFace;
use skein_fake_person::{Find, Found};

pub(super) struct KeepBox {
    find: Find,
    name: Box<[u8]>,
    full: bool,
}
impl KeepBox {
    pub(super) fn new(find: Find, name: Box<[u8]>, full: bool) -> Self {
        Self { find, name, full }
    }
    pub(super) fn next(&self, face: &mut BrowserFace<'_>) -> bool {
        match face.find_boxed(&self.find) {
            Found::Pending => return false,
            Found::Absent => face.fail(format!("missing box {:?}", self.find)),
            Found::Node(node) => {
                if let Some(rect) = face.rect(node) {
                    let value = if self.full {
                        format!("{} {} {} {}", rect.x, rect.y, rect.width, rect.height)
                    } else {
                        format!("{} {}", rect.y, rect.height)
                    };
                    face.keep_value(self.name.clone(), value.into_bytes().into());
                } else {
                    face.fail(format!("node {:?} has no box", self.find));
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::KeepBox;
    use crate::tests::{face, found, seen};
    use skein_browser::boundary::{Rect, Request};
    use skein_fake_person::Find;
    use skein_ui::Role;

    fn step(full: bool) -> KeepBox {
        KeepBox::new(Find::exactly_named(Role::TextArea, b"Title"), b"line".as_slice().into(), full)
    }
    #[test]
    fn keep_box_requests_viewport_boxes_and_keeps_css_pixels() {
        let mut observer = face();
        assert!(!step(false).next(&mut observer));
        let Request::Find { query, .. } = observer.requests().next().expect("box query") else { panic!("find") };
        assert!(query.boxes);
        for (full, expected) in [(false, b"-123 56".as_slice()), (true, b"10 -123 400 56")] {
            let (mut face, step) = (face(), step(full));
            assert!(!step.next(&mut face));
            let mut target = seen(b"");
            target.rect = Some(Rect { x: 10, y: -123, width: 400, height: 56 });
            found(&mut face, Some(target));
            assert!(step.next(&mut face));
            assert_eq!(face.kept(), Some((b"line".as_slice().into(), expected.into())));
        }
    }
    #[test]
    fn keep_box_fails_when_the_find_is_absent() {
        let (mut face, step) = (face(), step(false));
        step.next(&mut face);
        found(&mut face, None);
        assert!(step.next(&mut face));
        assert!(face.failure().expect("missing find").contains("missing box"));
    }
    #[test]
    fn keep_box_fails_when_the_node_has_no_box() {
        let (mut face, step) = (face(), step(false));
        step.next(&mut face);
        found(&mut face, Some(seen(b"")));
        assert!(step.next(&mut face));
        assert!(face.failure().expect("missing box").contains("has no box"));
    }
}
