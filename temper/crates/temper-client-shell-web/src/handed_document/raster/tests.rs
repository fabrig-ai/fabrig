use super::super::Projection;
use super::{
    Budget, MAX_CHUNKS, MAX_IMAGE_BYTES, MAX_IMAGES, MAX_SIDE, PREFIX, SIGNATURE, STANDARD, adler32, append_chunk,
};
use base64::Engine as _;

// A non-interlaced, eight-bit grayscale swatch with one filter byte per row.
const WIDTH: u32 = 1;
const HEIGHT: u32 = 1;
const FILTER_BYTE: usize = 1;
const PIXEL_ROW: &[u8] = &[0, 0x80];
const CHUNK_FRAMING: usize = 12;
const PNG_CORE_CHUNKS: usize = 3;
const TEXT_CHUNK: &[u8] = b"note\0swatch";

fn png(width: u32, rows: &[u8], ancillary: &[&[u8]]) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&HEIGHT.to_be_bytes());
    header.extend_from_slice(&[8, 0, 0, 0, 0]);
    append_chunk(&mut out, *b"IHDR", &header).unwrap();
    for chunk in ancillary {
        append_chunk(&mut out, *b"tEXt", chunk).unwrap();
    }
    let mut compressed = vec![0; skein_deflate::bound(rows.len()).unwrap()];
    let len = skein_deflate::encode(rows, &mut compressed).unwrap();
    let mut stream = vec![0x78, 0x01];
    stream.extend_from_slice(&compressed[..len]);
    stream.extend_from_slice(&adler32(rows).to_be_bytes());
    append_chunk(&mut out, *b"IDAT", &stream).unwrap();
    append_chunk(&mut out, *b"IEND", b"").unwrap();
    out
}

fn source(png: &[u8]) -> String {
    let mut source = String::from(PREFIX);
    STANDARD.encode_string(png, &mut source);
    source
}

#[test]
fn bounds_png_size_chunk_work_and_side_before_admission() {
    let baseline = png(WIDTH, PIXEL_ROW, &[]);
    let payload_room = MAX_IMAGE_BYTES - baseline.len() - CHUNK_FRAMING;
    let wide_row = vec![0; MAX_SIDE as usize + FILTER_BYTE];
    let one_wider = vec![0; wide_row.len() + 1];
    let ancillary_room = MAX_CHUNKS - PNG_CORE_CHUNKS;
    for (name, exact, excess) in [
        (
            "bytes",
            png(WIDTH, PIXEL_ROW, &[&vec![b'x'; payload_room]]),
            png(WIDTH, PIXEL_ROW, &[&vec![b'x'; payload_room + 1]]),
        ),
        (
            "chunks",
            png(WIDTH, PIXEL_ROW, &vec![TEXT_CHUNK; ancillary_room]),
            png(WIDTH, PIXEL_ROW, &vec![TEXT_CHUNK; ancillary_room + 1]),
        ),
        ("side", png(MAX_SIDE, &wide_row, &[]), png(MAX_SIDE + 1, &one_wider, &[])),
    ] {
        assert!(
            Budget::default().image(&source(&exact)).is_some_and(|image| matches!(image, Projection::Keep(_))),
            "{name} at the bound"
        );
        assert_eq!(Budget::default().image(&source(&excess)), None, "{name} past the bound");
    }
}

#[test]
fn checks_inflation_to_scanlines_not_just_png_headers() {
    let source_for = |row| source(&png(WIDTH, row, &[]));
    for (name, row, admitted) in [
        ("exact", PIXEL_ROW, true),
        ("short", &[0][..], false),
        ("expansion", &[0, 0x80, 0x80][..], false),
        ("filter", &[5, 0x80][..], false),
    ] {
        let result = Budget::default().image(&source_for(row));
        assert_eq!(result.map(|image| matches!(image, Projection::Keep(_))), admitted.then_some(true), "{name}");
    }
}

#[test]
fn charges_each_repeated_png_to_the_document_budget() {
    const PIXEL_ROOM: u32 = 3 * WIDTH * HEIGHT;
    let png = source(&png(WIDTH, PIXEL_ROW, &[]));
    for (name, mut budget, room) in [
        ("images", Budget::default(), MAX_IMAGES),
        ("pixels", Budget { pixels_left: PIXEL_ROOM, ..Budget::default() }, (PIXEL_ROOM / (WIDTH * HEIGHT)) as usize),
    ] {
        for _ in 0..room {
            assert_eq!(budget.image(&png), Some(Projection::Keep(png.clone())), "{name} within the bound");
        }
        assert_eq!(budget.image(&png), None, "{name} past the bound");
    }
}

#[test]
fn removes_png_metadata_from_the_rebuilt_image() {
    let annotated = source(&png(WIDTH, PIXEL_ROW, &[b"Comment\0A swatch"]));
    let plain = source(&png(WIDTH, PIXEL_ROW, &[]));
    assert_eq!(Budget::default().image(&annotated), Some(Projection::Keep(plain)));
}

#[test]
fn refuses_pngs_with_bad_chunk_framing() {
    let plain = png(WIDTH, PIXEL_ROW, &[]);
    let mut trailing = plain.clone();
    trailing.push(0);
    let mut checksum = plain;
    *checksum.last_mut().unwrap() ^= 1;
    for (name, data) in [("trailing", trailing), ("CRC", checksum)] {
        assert_eq!(Budget::default().image(&source(&data)), None, "{name}");
    }
}
