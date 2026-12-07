//! Stop-word spacing (temper/docs/design/client/web/look-settings.md, 1).
use super::{layout, paths, topology::Band};
use skein_lib::{List, usize_of};
use skein_ui::scene::Anchor;
use temper_client_protocol_wire::v1 as wire;

// A centred label of odd width has half-pixel edges.
const CLEAR: u16 = 2 * 18;
const BAND_CLEAR: u16 = 2 * 10;
const BAND_PAD: u16 = 16;

#[derive(Clone, Copy)]
struct Span {
    left: u16,
    right: u16,
}

impl Span {
    fn at(x: u16, anchor: Anchor, words: &[u8]) -> Option<Self> {
        let width = width(words)?;
        let left = x.checked_mul(2)?.checked_sub(before(anchor, width)?)?;
        let right = left.checked_add(width.checked_mul(2)?)?;
        Some(Self { left, right })
    }
}

fn width(words: &[u8]) -> Option<u16> {
    u16::try_from(words.len()).ok()?.checked_mul(7)
}

fn before(anchor: Anchor, width: u16) -> Option<u16> {
    match anchor {
        Anchor::Start => Some(0),
        Anchor::Middle => Some(width),
        Anchor::End => width.checked_mul(2),
    }
}

pub(super) fn authority_end(words: &[u8]) -> Option<u16> {
    Span::at(layout::FINAL, Anchor::End, words)?.left.checked_sub(BAND_CLEAR)?.checked_div(2)
}

pub(super) struct Placement {
    pub positions: List<u16>,
    pub band: [u16; 2],
}

struct Measure<'a> {
    stops: &'a [wire::Stop],
    band: Option<&'a Band<'a>>,
    judgement: u16,
    mechanics: u16,
    band_limit: u16,
}

impl Placement {
    pub(super) fn of(path: &wire::BranchPath, band: Option<&Band<'_>>, axis: [&[u8]; 3]) -> Option<Self> {
        let stops = path.stops.as_slice();
        if stops.is_empty() || stops.len() > usize_of(paths::STOPS) {
            return None;
        }
        let [judgement, authority, mechanics] = axis;
        let judgement = Span::at(layout::FINAL, Anchor::End, judgement)?.left;
        let mechanics = Span::at(layout::FINAL, Anchor::End, mechanics)?.left;
        let authority = Span::at(layout::FINAL, Anchor::End, authority)?.left;
        let measure = Measure {
            stops,
            band,
            judgement: judgement.checked_sub(CLEAR)?,
            mechanics: mechanics.checked_sub(CLEAR)?,
            band_limit: judgement.min(mechanics).min(authority).checked_sub(BAND_CLEAR)?.checked_div(2)?,
        };
        let mut positions = List::with_capacity(u32::try_from(stops.len()).ok()?);
        let mut low = 0;
        let gaps = u16::try_from(stops.len()).ok()?.saturating_sub(1).max(1);
        let mut high = layout::FINAL.checked_sub(first_x(stops.first()?)?)?.checked_div(gaps)?;
        // Packing greedily gives the earliest positions for a share. A
        // larger share can only move positions and right edges to the right.
        for _ in 0..u16::BITS {
            if low == high {
                break;
            }
            let share = low.checked_add(high.checked_sub(low)?.div_ceil(2))?;
            if measure.place(share, &mut positions).is_some() {
                low = share;
            } else {
                high = share.checked_sub(1)?;
            }
        }
        let band = measure.place(low, &mut positions)?;
        Some(Self { positions, band })
    }
}

fn first_x(stop: &wire::Stop) -> Option<u16> {
    let inset = width(&stop.words)?.div_ceil(2).max(layout::FIRST);
    if stop.actor == wire::Actor::Agent && stop.step == wire::PathStep::ProduceMany {
        Some(inset.max(layout::FAN_OFFSET.checked_add(layout::FAN_RADIUS)?))
    } else {
        Some(inset)
    }
}

impl Measure<'_> {
    fn place(&self, share: u16, positions: &mut List<u16>) -> Option<[u16; 2]> {
        positions.clear();
        let mut previous: Option<Span> = None;
        let mut previous_x = layout::FIRST;
        let mut previous_top = false;
        let mut judgement: Option<u16> = None;
        let mut mechanics: Option<u16> = None;
        let mut band_left = 0;
        let mut band_right = 0;
        for (index, stop) in self.stops.iter().enumerate() {
            let end = stop.actor == wire::Actor::Bar && index.checked_add(1)? == self.stops.len();
            let top = stop.actor == wire::Actor::Agent || stop.actor == wire::Actor::Person;
            let (last, limit) = if top { (&mut judgement, self.judgement) } else { (&mut mechanics, self.mechanics) };
            let x = if index == 0 {
                first_x(stop)?
            } else {
                let gap = if previous_top && top { 64 } else { 48 };
                let mut x = previous_x.checked_add(share.max(gap))?;
                if !end {
                    let left = if let Some(right) = *last { right.checked_add(CLEAR)? } else { 0 };
                    x = x.max(left.checked_add(width(&stop.words)?)?.div_ceil(2));
                }
                x
            };
            if x > layout::FINAL {
                return None;
            }
            let x = if end { layout::FINAL } else { x };
            let (label_x, anchor) = layout::label_x(x, end);
            let span = Span::at(label_x, anchor, &stop.words)?;
            if !end {
                if span.right > limit {
                    return None;
                }
                *last = Some(span.right);
            }
            if let Some(band) = self.band {
                if index == band.first {
                    band_left = if let Some(previous) = previous {
                        // Both edges are in half pixels: round the midpoint
                        // to a whole pixel, with ties to the right.
                        previous
                            .right
                            .checked_add(span.left)?
                            .checked_add(2)?
                            .checked_div(4)?
                            .min(x.saturating_sub(BAND_PAD))
                    } else {
                        0
                    };
                }
                if index.checked_add(1)? == band.end {
                    band_right = span.right.div_ceil(2).checked_add(12)?.max(x.checked_add(BAND_PAD)?);
                    if band_right > self.band_limit {
                        return None;
                    }
                }
            }
            positions.push(x).ok()?;
            previous = Some(span);
            previous_x = x;
            previous_top = top;
        }
        Some([band_left, band_right])
    }
}
