//! Dashboard's Latest list (temper/docs/design/client/pages/home.md, 1.1, Latest).
use super::{Address, Bindings, Shell, Word, Words, WorkFilter, go, look, open_section_head};
use skein_ui::{Builder, Role};

pub(super) fn draw(b: &mut Builder, w: &Words, bindings: &mut Bindings, project: u32) {
    let heading = w.say(Word::HomeLatest, &[]);
    b.open(Role::Region);
    b.style(look::HOME_LATEST);
    b.name(&heading);
    open_section_head(b, &heading);
    go(b, bindings, &w.say(Word::RailWork, &[]), Address::Work { project, filter: WorkFilter::All }, None);
    b.close();
    if w.shell == Shell::Browser {
        for _row in 0_u8..5 {
            b.open(Role::Slot);
            b.style(look::HOME_EMPTY_ROW);
            b.close();
        }
    }
    b.close();
}
