//! Only generated code implements codec traits (skein/docs/design/data/codec/README.md, 4, and skein/docs/design/data/codec/golden.md, 1).

use std::path::Path;

use crate::codec_implementation_lines;

/// Report handwritten codec trait implementations outside the codec crate.
#[must_use]
pub fn findings(path: &str, source: &str) -> Vec<String> {
    if Path::new(path).starts_with("skein/crates/skein-codec")
        || source.lines().next().is_some_and(|line| line.starts_with("// Generated "))
    {
        return Vec::new();
    }
    codec_implementation_lines(source)
        .into_iter()
        .map(|line| format!("{path}:{line}: only generated code may implement Record or Field"))
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::{codec_implementation_lines, scan_codec_implementation_lines};

    #[test]
    fn codec_prefilter_agrees_with_the_full_tokenizer() {
        for source in [
            "fn example() {}",
            "impl Example {}",
            "fn example(_: Record) {}",
            "// impl Record for Example {}",
            r##"r#"impl Field for Example {}"#"##,
            r#""\"impl Record for Example {}\"""#,
            "impl codec::Record for Example {}",
            "macro_rules! example { () => { impl<T> codec::Field<T> for Example {} }; }",
        ] {
            assert_eq!(codec_implementation_lines(source), scan_codec_implementation_lines(source), "{source:?}");
        }
    }
}
