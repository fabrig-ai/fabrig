//! Brief's Progress list (temper/docs/design/client/pages/home.md, 1.1, Progress).
use super::{Shell, Status, TimeForm, Times, Word, Words, look, open_section_head, text};
use skein_lib::Wall;
use skein_ui::{Builder, Role, phrases::Hole};

pub(super) fn draw(b: &mut Builder, w: &Words, status: &Status, times: &mut Times) {
    let heading = w.say(Word::HomeProgress, &[]);
    b.open(Role::Region);
    b.style(look::HOME_PROGRESS);
    b.name(&heading);
    open_section_head(b, &heading);
    if let Status::Shown(status) = status
        && let Some(brief) = &status.brief
    {
        let at = times.say(w, TimeForm::Clock, Wall::from_nanos(brief.at));
        text(b, Role::Text, &w.say(Word::HomeGrouped, &[Hole::Name(at)]), None);
    }
    b.close();
    if w.shell == Shell::Browser {
        for _row in 0_u8..4 {
            b.open(Role::Slot);
            b.style(look::HOME_EMPTY_ROW);
            b.close();
        }
    }
    b.close();
}
