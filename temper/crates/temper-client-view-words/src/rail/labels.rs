//! Stop-word spacing shared by the ways that can draw (temper/docs/design/client/web/look-settings.md, 1).
use super::{layout, paths};
use skein_lib::{List, usize_of};
use skein_ui::scene::Anchor;
use temper_client_protocol_wire::v1 as wire;

pub(super) const HEIGHT: u8 = 186;
pub(super) const TALL: u8 = 196;
pub(super) const JUDGEMENT: u8 = 35;
pub(super) const JUDGEMENT_MARGIN: u8 = 58;
pub(super) const MECHANICS: u8 = 174;

// Measure in half pixels: a centred label of odd width has half-pixel edges.
const GAP: u16 = 2 * 6;

#[derive(Clone, Copy)]
struct Span {
    left: u16,
    right: u16,
}

impl Span {
    fn at(x: u16, anchor: Anchor, words: &[u8]) -> Option<Self> {
        let width = u16::try_from(words.len()).ok()?.checked_mul(7)?;
        let centre = x.checked_mul(2)?;
        let before = match anchor {
            Anchor::Start => 0,
            Anchor::Middle => width,
            Anchor::End => width.checked_mul(2)?,
        };
        let left = centre.checked_sub(before)?;
        let right = left.checked_add(width.checked_mul(2)?)?;
        (right <= 2 * layout::WIDTH).then_some(Self { left, right })
    }

    fn clears(self, other: Self) -> bool {
        self.left >= other.right.saturating_add(GAP) || other.left >= self.right.saturating_add(GAP)
    }
}

struct Rows {
    primary: Option<u16>,
    alternate: Option<u16>,
}

impl Rows {
    const fn new() -> Self {
        Self { primary: None, alternate: None }
    }

    // Only the words that stay on a row constrain the next label on it.
    fn place(&mut self, words: Span, over: &[Span]) -> Option<bool> {
        if append(&mut self.primary, words) {
            return Some(false);
        }
        for previous in over {
            if !words.clears(*previous) {
                return None;
            }
        }
        append(&mut self.alternate, words).then_some(true)
    }
}

fn append(last: &mut Option<u16>, words: Span) -> bool {
    if let Some(last) = *last
        && words.left < last.saturating_add(GAP)
    {
        return false;
    }
    *last = Some(words.right);
    true
}

#[derive(Clone, Copy)]
pub(super) struct Extent {
    judgement: u16,
    mechanics: u16,
    tall: bool,
}

impl Extent {
    pub(super) fn include(&mut self, other: Self) {
        self.judgement = self.judgement.max(other.judgement);
        self.mechanics = self.mechanics.max(other.mechanics);
        self.tall |= other.tall;
    }

    pub(super) fn margins(self, judgement: &[u8], mechanics: &[u8]) -> Option<[u8; 3]> {
        Some([
            if self.tall { TALL } else { HEIGHT },
            if margin_clears(self.judgement, judgement)? { JUDGEMENT } else { JUDGEMENT_MARGIN },
            if margin_clears(self.mechanics, mechanics)? { MECHANICS } else { 0 },
        ])
    }
}

fn margin_clears(right: u16, words: &[u8]) -> Option<bool> {
    let margin = Span::at(layout::FINAL, Anchor::End, words)?;
    Some(margin.left >= right.saturating_add(GAP))
}

pub(super) fn authority_end(words: &[u8]) -> Option<u16> {
    Span::at(layout::FINAL, Anchor::End, words)?.left.checked_div(2)?.checked_sub(10)
}

pub(super) struct Placement {
    pub(super) extent: Extent,
    alternate: u32,
}

impl Placement {
    pub(super) fn of(path: &wire::BranchPath) -> Option<Self> {
        let stops = path.stops.as_slice();
        if stops.is_empty() || stops.len() > usize_of(paths::STOPS) {
            return None;
        }
        let count = u16::try_from(stops.len()).ok()?;
        let final_bar = stops.last()?.actor == wire::Actor::Bar;
        let over = over_words(stops, count, final_bar)?;
        let mut judgement = Rows::new();
        let mut mechanics = Rows::new();
        let mut alternate = 0;
        for (index, stop) in stops.iter().enumerate() {
            let index = u16::try_from(index).ok()?;
            let end = final_bar && index.checked_add(1)? == count;
            let x = layout::x(index, count, final_bar)?;
            let words = Span::at(x, layout::anchor(index, end), &stop.words)?;
            if end || stop.words.is_empty() {
                continue;
            }
            let on_alternate = match stop.actor {
                wire::Actor::Agent | wire::Actor::Person => judgement.place(words, over.as_slice())?,
                wire::Actor::Code | wire::Actor::Bar => mechanics.place(words, &[])?,
            };
            if on_alternate {
                alternate |= 1_u32.checked_shl(u32::from(index))?;
            }
        }
        let extent = Extent {
            judgement: judgement.primary.unwrap_or(0),
            mechanics: mechanics.primary.unwrap_or(0),
            tall: mechanics.alternate.is_some(),
        };
        Some(Self { extent, alternate })
    }

    pub(super) fn alternate(&self, index: usize) -> Option<bool> {
        Some(self.alternate & 1_u32.checked_shl(u32::try_from(index).ok()?)? != 0)
    }
}

// Upper over-words share the alternate judgement line. Reserve them before
// placing any stop words so the alternate line clears later over-words too.
fn over_words(stops: &[wire::Stop], count: u16, final_bar: bool) -> Option<List<Span>> {
    let mut upper = List::with_capacity(u32::from(count));
    let mut last_upper = None;
    let mut last_lower = None;
    for (index, stop) in stops.iter().enumerate() {
        if stop.over.is_empty() {
            continue;
        }
        let index = u16::try_from(index).ok()?;
        let end = final_bar && index.checked_add(1)? == count;
        let x = layout::x(index, count, final_bar)?;
        let span = Span::at(x, layout::anchor(index, end), &stop.over)?;
        match stop.actor {
            wire::Actor::Agent | wire::Actor::Person => {
                if !append(&mut last_upper, span) {
                    return None;
                }
                upper.push(span).ok()?;
            }
            wire::Actor::Code | wire::Actor::Bar => {
                if !append(&mut last_lower, span) {
                    return None;
                }
            }
        }
    }
    Some(upper)
}
