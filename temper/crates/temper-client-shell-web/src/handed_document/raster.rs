//! Static PNG admission. Only a checked PNG is rebuilt into an `img` source. Neither MIME
//! sniffing nor any part of the uncompressed image is delegated to the browser for admission.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use skein_lib::List;

use super::Projection;

#[cfg(test)]
mod tests;

const PREFIX: &str = "data:image/png;base64,";
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_IMAGE_BYTES: usize = 256 * 1024;
const MAX_SIDE: u32 = 2048;
const MAX_PIXELS: u32 = 2 * 1024 * 1024;
const MAX_IMAGES: usize = 64;
const MAX_CHUNKS: usize = 128;

pub(super) struct Budget {
    pixels_left: u32,
    images_left: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self { pixels_left: MAX_PIXELS, images_left: MAX_IMAGES }
    }
}

impl Budget {
    // Unsupported sources are omitted. An invalid PNG or a bound failure refuses the document.
    pub(super) fn image(&mut self, source: &str) -> Option<Projection<String>> {
        let Some(encoded) = source.strip_prefix(PREFIX) else {
            return Some(Projection::Omit);
        };
        self.images_left = self.images_left.checked_sub(1)?;
        if encoded.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
            return None;
        }
        let png = STANDARD.decode(encoded).ok()?;
        if png.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let Projection::Keep(rebuilt) = self.png(&png)? else {
            return Some(Projection::Omit);
        };
        let mut out = String::from(PREFIX);
        STANDARD.encode_string(rebuilt, &mut out);
        Some(Projection::Keep(out))
    }

    fn png(&mut self, data: &[u8]) -> Option<Projection<Vec<u8>>> {
        let (header, mut rest) = Chunk::take(data.strip_prefix(SIGNATURE)?)?;
        if header.name != *b"IHDR" {
            return None;
        }
        let Projection::Keep(shape) = Shape::read(header.body)? else {
            return Some(Projection::Omit);
        };
        self.pixels_left = self.pixels_left.checked_sub(shape.width * shape.height)?;

        let mut out = SIGNATURE.to_vec();
        out.extend_from_slice(header.whole);
        let mut idat = Vec::new();
        let mut idat_started = false;
        let mut idat_closed = false;
        let mut transparent = false;
        let mut palette = false;
        // IHDR has already been consumed; the limit includes IEND.
        for _ in 1..MAX_CHUNKS {
            let (chunk, tail) = Chunk::take(rest)?;
            rest = tail;
            match &chunk.name {
                b"IDAT" if !idat_closed => {
                    idat_started = true;
                    idat.extend_from_slice(chunk.body);
                }
                b"IEND" if chunk.body.is_empty() && rest.is_empty() => {
                    shape.check_pixels(&idat)?;
                    // The checked stream has no dictionary. Canonicalize the zlib header to
                    // advertise the decoder's window (32 KiB) and emit a single IDAT.
                    idat.get_mut(..2)?.copy_from_slice(&[0x78, 0x01]);
                    append_chunk(&mut out, *b"IDAT", &idat)?;
                    out.extend_from_slice(chunk.whole);
                    return Some(Projection::Keep(out));
                }
                b"IHDR" | b"IDAT" | b"IEND" => return None,
                b"PLTE" => {
                    if palette
                        || transparent
                        || idat_started
                        || !matches!(shape.channels, 3 | 4)
                        || chunk.body.is_empty()
                        || chunk.body.len() > 3 * 256
                        || !chunk.body.len().is_multiple_of(3)
                    {
                        return None;
                    }
                    palette = true; // Optional in true-colour PNG; it is not needed for display.
                }
                b"tRNS" => {
                    if transparent
                        || idat_started
                        || !matches!(shape.channels, 1 | 3)
                        || chunk.body.len() != 2 * shape.channels as usize
                        || chunk.body.as_chunks::<2>().0.iter().any(|s| s[0] != 0)
                    {
                        return None;
                    }
                    transparent = true;
                    out.extend_from_slice(chunk.whole);
                }
                // Animation and unknown critical chunks are not in the static subset.
                b"acTL" | b"fcTL" | b"fdAT" | [b'A'..=b'Z', ..] => return Some(Projection::Omit),
                _ => {
                    // No metadata chunks reach the browser's image decoder.
                    idat_closed |= idat_started;
                }
            }
        }
        None
    }
}

struct Shape {
    width: u32,
    height: u32,
    channels: u32,
}

impl Shape {
    fn read(body: &[u8]) -> Option<Projection<Self>> {
        let [w0, w1, w2, w3, h0, h1, h2, h3, depth, colour, compress, filter, interlace] = *body else {
            return None;
        };
        let width = u32::from_be_bytes([w0, w1, w2, w3]);
        let height = u32::from_be_bytes([h0, h1, h2, h3]);
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) || compress != 0 || filter != 0 {
            return None;
        }
        if depth != 8 || interlace != 0 {
            return Some(Projection::Omit);
        }
        let channels = match colour {
            0 => 1,
            2 => 3,
            4 => 2,
            6 => 4,
            3 => return Some(Projection::Omit), // Indexed colour is outside the subset.
            _ => return None,
        };
        Some(Projection::Keep(Self { width, height, channels }))
    }

    fn check_pixels(&self, stream: &[u8]) -> Option<()> {
        let ([cmf, flags], compressed) = stream.split_first_chunk::<2>()?;
        let (compressed, adler) = compressed.split_last_chunk::<4>()?;
        if cmf & 0x0f != 8
            || cmf >> 4 > 7
            || flags & 0x20 != 0
            || !u16::from_be_bytes([*cmf, *flags]).is_multiple_of(31)
        {
            return None;
        }
        let row = self.width * self.channels + 1; // A filter byte per scanline.
        let mut pixels = List::with_capacity(row * self.height);
        skein_deflate::decode(compressed, &mut pixels)?;
        if pixels.len() != row * self.height
            || pixels.as_slice().chunks_exact(row as usize).any(|row| row[0] > 4)
            || adler32(pixels.as_slice()) != u32::from_be_bytes(*adler)
        {
            return None;
        }
        Some(())
    }
}

struct Chunk<'a> {
    name: [u8; 4],
    body: &'a [u8],
    whole: &'a [u8],
}

impl<'a> Chunk<'a> {
    fn take(data: &'a [u8]) -> Option<(Self, &'a [u8])> {
        let (size, chunk) = data.split_first_chunk::<4>()?;
        let size = usize::try_from(u32::from_be_bytes(*size)).ok()?;
        let (protected, rest) = chunk.split_at_checked(size.checked_add(4)?)?;
        let (check, rest) = rest.split_first_chunk::<4>()?;
        let (name, body) = protected.split_first_chunk::<4>()?;
        if !name.iter().all(u8::is_ascii_alphabetic)
            || !name[2].is_ascii_uppercase()
            || crc32(protected) != u32::from_be_bytes(*check)
        {
            return None;
        }
        Some((Self { name: *name, body, whole: &data[..data.len() - rest.len()] }, rest))
    }
}

fn append_chunk(out: &mut Vec<u8>, name: [u8; 4], bytes: &[u8]) -> Option<()> {
    out.extend_from_slice(&u32::try_from(bytes.len()).ok()?.to_be_bytes());
    let at = out.len();
    out.extend_from_slice(&name);
    out.extend_from_slice(bytes);
    out.extend_from_slice(&crc32(&out[at..]).to_be_bytes());
    Some(())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}
