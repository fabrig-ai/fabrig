//! Seeded lines tile into spans for every language (skein/docs/design/ui/highlight.md, 2).

use skein_lib::Rng;
use skein_ui::highlight::{Language, Lexer};

#[test]
fn seeded_lines_tile_for_every_language() {
    const SEEDS: [u64; 2] = [0, 0x8db0_b7e3_3b2a_2d26];
    // Two short, independently seeded blocks per language, including empty lines.
    const LINES_PER_BLOCK: usize = 64;
    const MAX_LINE_BYTES: usize = 48;
    const ALPHABET: &[u8] = b"\"'`\\/*#+-anf_5 \t";
    for language in [
        Language::Rust,
        Language::Python,
        Language::JavaScript,
        Language::TypeScript,
        Language::Go,
        Language::C,
        Language::Cpp,
        Language::Java,
        Language::Shell,
        Language::Json,
        Language::Toml,
        Language::Yaml,
        Language::Diff,
    ] {
        for seed in SEEDS {
            let mut rng = Rng::new(seed);
            let mut lexer = Lexer::new(language);
            let mut buffer = [0_u8; MAX_LINE_BYTES];
            for row in 0..LINES_PER_BLOCK {
                let size = draw(&mut rng, buffer.len() + 1);
                let line = &mut buffer[..size];
                for byte in &mut *line {
                    *byte = ALPHABET[draw(&mut rng, ALPHABET.len())];
                }
                let mut at = 0;
                while at < line.len() {
                    let end = lexer.span(line, at).end;
                    assert!(end > at && end <= line.len(), "{language:?}/{seed}/{row}: {line:?}, {at}..{end}");
                    at = end;
                }
            }
        }
    }
}

fn draw(rng: &mut Rng, bound: usize) -> usize {
    let bound = u64::try_from(bound).expect("small fixture bounds fit u64");
    usize::try_from(rng.below(bound)).expect("the draw is below the original usize bound")
}
