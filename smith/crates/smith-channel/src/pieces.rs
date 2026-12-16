//! The channel pieces a host keeps across builds, laid out as the channel's
//! declarations (smith/docs/design/protocol/README.md, 8). No separate codec or
//! runtime state is kept: readers and writers use the channel's record types.

/// The kept pieces' family, version and layout.
pub mod wire {
    /// The family named by the current schema's header.
    pub const FAMILY: &str = "smith-pieces";

    /// The version named by the current schema's header.
    pub const VERSION: u16 = 1;

    /// The embedded current schema text.
    pub const TEXT: &str = crate::PIECES_SCHEMA;

    /// The current schema's family fingerprint.
    #[must_use]
    pub fn layout(prepared: &[skein_codec::schema::Schema]) -> [u8; 32] {
        if let Some(schema) = skein_codec::schema::prepared(prepared, TEXT.as_bytes()) {
            return schema.family_fingerprint().digest();
        }
        skein_codec::schema::parse(TEXT.as_bytes())
            .expect("the embedded current schema is valid")
            .family_fingerprint()
            .digest()
    }

    #[cfg(test)]
    mod tests {
        use super::{FAMILY, TEXT, VERSION, layout};
        use skein_codec::schema::{DeclIx, parse};

        #[test]
        fn identity_tracks_schema() {
            let schema = parse(TEXT.as_bytes()).expect("pieces schema");
            assert_eq!(FAMILY, "smith-pieces");
            assert_eq!(FAMILY.as_bytes(), schema.spelled(schema.family()));
            assert_eq!(VERSION, schema.version());
            assert_eq!(VERSION, 1);
            assert_eq!(layout(&[]), schema.fingerprints().family().digest());
            let prepared = skein_codec::schema::prepare(&[TEXT]);
            assert_eq!(layout(&prepared), schema.fingerprints().family().digest());
        }

        #[test]
        fn every_piece_has_the_channels_layout() {
            let pieces = parse(TEXT.as_bytes()).expect("pieces schema");
            let channel = parse(crate::wire::TEXT.as_bytes()).expect("channel schema");
            let pieces_layouts = pieces.fingerprints();
            let channel_layouts = channel.fingerprints();
            for index in 0..pieces.declarations() {
                let piece = DeclIx::new(index);
                let name = pieces.spelled(pieces.declaration(piece).name);
                let original = channel.find(name).expect("each piece is a channel declaration");
                assert_eq!(pieces_layouts.declaration(piece), channel_layouts.declaration(original), "{name:?}");
            }
        }
    }
}
