//! Codec owners' largest-root memory checks (skein/docs/design/data/codec/golden.md, 1).
//! Each caller installs its own counting allocator.

#[doc(hidden)]
pub use {skein_codegen, skein_heap, skein_lib};

/// Find the largest common clamp that fits, bisecting the remaining interval.
pub fn select<L>(
    family: &str,
    root: &str,
    cap: u64,
    ceilings: L,
    lower: impl Fn(u32) -> L,
    encoded_bound: impl Fn(&L) -> u64,
) -> (L, Option<u32>) {
    if encoded_bound(&ceilings) <= cap {
        return (ceilings, None);
    }
    assert!(encoded_bound(&lower(0)) <= cap, "{family}/{root}: even zero limits exceed cap {cap}");
    let mut low = 0;
    let mut high = u32::MAX;
    while low < high {
        let middle =
            low.checked_add(high.checked_sub(low).expect("ordered interval").div_ceil(2)).expect("midpoint fits");
        if encoded_bound(&lower(middle)) <= cap {
            low = middle;
        } else {
            high = middle.checked_sub(1).expect("middle is above low");
        }
    }
    (lower(low), Some(low))
}

/// Check that a decoded value measures and encodes back to the same bytes.
#[macro_export]
macro_rules! round_trip {
    ($value:ident, $limits:ident, $bytes:ident, $label:ident) => {{
        let length = $value.measure(&$limits).unwrap_or_else(|why| panic!("{}: measure: {why:?}", $label));
        assert_eq!(usize::try_from(length).expect("u32 fits usize"), $bytes.len(), "{}: measure", $label);
        let encoded = $value.encode(&$limits).unwrap_or_else(|why| panic!("{}: encode: {why:?}", $label));
        assert_eq!(encoded.as_ref(), $bytes, "{}: round trip", $label);
    }};
}

/// The type list dispatches every schema root through its generated decoder.
/// The family's drift test pins the ceiling bounds.
#[macro_export]
macro_rules! family {
    ($cap:expr, $text:expr, $module:path, roots [$($root:ident),+ $(,)?]) => {{
        use $module as codec;
        let schema = &$crate::skein_codegen::values($text).schema;
        let lower = |k| codec::CEILINGS.at_most(k);
        let roots = $crate::skein_codegen::roots(schema);
        let largest = $crate::skein_codegen::Largest::new(schema);
        let expected = [$(stringify!($root)),+];
        assert_eq!(roots, expected, "{}: generated decoder coverage", schema.family);
        for root in roots {
            let label = format!("{}/{}", schema.family, root);
            match root.as_str() {
                $(stringify!($root) => {
                    let (limits, k) = $crate::select(
                        &schema.family, &root, $cap, codec::CEILINGS,
                        lower,
                        |limits| codec::$root::encoded_bound(limits).expect("valid encoded limits"),
                    );
                    let values = limits.values();
                    let variants = largest.variants(&root, values.as_slice())
                        .unwrap_or_else(|why| panic!("{label}: largest variants: {why:?}"));
                    let encoded = codec::$root::encoded_bound(&limits).expect("encoded bound");
                    let bound = codec::$root::decoded_bound(&limits).expect("decoded bound");
                    let longest = variants.iter().map(|bytes| u64::try_from(bytes.len()).expect("length fits")).max();
                    assert_eq!(longest, Some(encoded), "{label}: largest");
                    assert!(encoded <= $cap, "{label}: cap");
                    for (index, bytes) in variants.into_iter().enumerate() {
                        let label = format!("{label} variant {index}");
                        let encoded = bytes.len();
                        let mut reader = $crate::skein_lib::Reader::new(&bytes);
                        let meter = $crate::skein_heap::Meter::new();
                        let measured = {
                            meter.start();
                            let value = codec::$root::decode(&limits, &mut reader);
                            let measured = meter.end();
                            let value = value.unwrap_or_else(|why| panic!("{label}: decode at k={k:?}: {why:?}"));
                            assert!(reader.is_empty(), "{label}: whole encoding consumed");
                            assert!(measured.peak() <= bound,
                                "{label}: k={k:?}, limits={:?}, peak={}, bound={bound}",
                                values.as_slice(), measured.peak());
                            $crate::round_trip!(value, limits, bytes, label);
                            measured
                        };
                        assert_eq!(meter.held(), 0, "{label}: decoded allocations released");
                        eprintln!("{label}: k={k:?}, cap={}, encoded={encoded}, decoded={bound}, peak={}, ceilings=({}, {})",
                            $cap, measured.peak(),
                            codec::$root::encoded_bound(&codec::CEILINGS).expect("ceiling encoded bound"),
                            codec::$root::decoded_bound(&codec::CEILINGS).expect("ceiling decoded bound"));
                    }
                }),+
                _ => panic!("{label}: missing generated decoder"),
            }
        }
    }};
}
