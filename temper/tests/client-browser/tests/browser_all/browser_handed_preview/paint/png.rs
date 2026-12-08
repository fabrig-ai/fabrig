//! Read Chromium's own noninterlaced 8-bit RGB(A) screenshots, not the handed image.
//! Dimensions come from the story, before allocating for the scanlines.
use skein_lib::List;

pub(super) struct Pixels {
    scanlines: Box<[u8]>,
    stride: usize,
    channels: usize,
}

impl Pixels {
    pub(super) fn read(png: &[u8], width: u32, height: u32) -> Option<Self> {
        let mut chunks = png.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
        let (header, rest) = chunk(chunks, b"IHDR")?;
        chunks = rest;
        if be_u32(header.get(..4)?)? != width || be_u32(header.get(4..8)?)? != height {
            return None;
        }
        let channels = match header.get(8..)? {
            [8, 2, 0, 0, 0] => 3,
            [8, 6, 0, 0, 0] => 4,
            _ => return None,
        };
        let mut compressed = Vec::new();
        loop {
            let kind = chunks.get(4..8)?;
            let (body, rest) = chunk(chunks, kind)?;
            match kind {
                b"IDAT" => compressed.extend_from_slice(body),
                b"IEND" => break,
                _ => {}
            }
            chunks = rest;
        }
        let stride = usize::try_from(width).ok()?.checked_mul(channels)?.checked_add(1)?;
        let bytes = stride.checked_mul(usize::try_from(height).ok()?)?;
        let mut scanlines = List::allocated(u32::try_from(bytes).ok()?);
        // CDP supplies the PNG; the checks need its samples, not PNG admission.
        let deflate = compressed.get(2..compressed.len().checked_sub(4)?)?;
        skein_deflate::decode(deflate, &mut scanlines)?;
        if scanlines.as_slice().len() != bytes {
            return None;
        }
        let mut scanlines = scanlines.into_boxed();
        unfilter(&mut scanlines, stride, channels)?;
        Some(Self { scanlines, stride, channels })
    }

    pub(super) fn rgb(&self, x: u32, y: u32) -> u32 {
        let (x, y) = (usize::try_from(x).expect("viewport x"), usize::try_from(y).expect("viewport y"));
        let from = y * self.stride + 1 + x * self.channels;
        let [red, green, blue] = self.scanlines[from..from + 3].try_into().expect("three colour channels");
        u32::from_be_bytes([0, red, green, blue])
    }
}

fn chunk<'a>(png: &'a [u8], kind: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let body_length = usize::try_from(be_u32(png.get(..4)?)?).ok()?;
    if png.get(4..8)? != kind {
        return None;
    }
    let end = 8_usize.checked_add(body_length)?;
    Some((png.get(8..end)?, png.get(end.checked_add(4)?..)?))
}

fn be_u32(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn unfilter(scanlines: &mut [u8], stride: usize, channels: usize) -> Option<()> {
    for from in (0..scanlines.len()).step_by(stride) {
        let (done, rest) = scanlines.split_at_mut(from);
        let previous = from.checked_sub(stride).and_then(|at| done.get(at..));
        let (&mut filter, row) = rest.get_mut(..stride)?.split_first_mut()?;
        for i in 0..row.len() {
            let left = i.checked_sub(channels).map_or(0, |col| row[col]);
            let above = previous.map_or(0, |prev| prev[i + 1]);
            let corner = i.checked_sub(channels).and_then(|col| previous.map(|prev| prev[col + 1])).unwrap_or(0);
            let delta = match filter {
                0 => 0,
                1 => left,
                2 => above,
                3 => u8::midpoint(left, above),
                4 => paeth(left, above, corner),
                _ => return None,
            };
            row[i] = row[i].wrapping_add(delta);
        }
    }
    Some(())
}

fn paeth(left: u8, above: u8, corner: u8) -> u8 {
    let (a, b, c) = (i16::from(left), i16::from(above), i16::from(corner));
    let p = a + b - c;
    let (da, db, dc) = (p.abs_diff(a), p.abs_diff(b), p.abs_diff(c));
    if da <= db && da <= dc {
        left
    } else if db <= dc {
        above
    } else {
        corner
    }
}
