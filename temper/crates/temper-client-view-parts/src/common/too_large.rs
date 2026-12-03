//! A page part refused at its receiving bound (temper/docs/design/client/view.md, 4).
use crate::{
    cards::text,
    shared::too_large_details,
    words::{Shell, Word, Words},
};
use jig_client::TooLarge;
use skein_ui::{Builder, Role};

pub fn part(b: &mut Builder, w: &Words, subject: &[u8], too_large: TooLarge) {
    let role = match w.shell {
        Shell::Browser => Role::Status,
        Shell::Terminal => Role::Paragraph,
    };
    text(b, role, &w.say(Word::PartTooLarge, &[]));
    let details = too_large_details(w, subject, too_large);
    match w.shell {
        Shell::Browser => {
            b.open(Role::Disclosure);
            b.name(&w.say(Word::PartTooLargeDetails, &[]));
            text(b, Role::Paragraph, &details);
            b.close();
        }
        Shell::Terminal => text(b, Role::Paragraph, &details),
    }
}
