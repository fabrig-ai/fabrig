//! Delivery values on the channel (smith/docs/design/domain/run-delivery.md, 1.2).

#[cfg(test)]
mod delivery {
    use skein_lib::Reader;
    use smith_channel::{CEILINGS, Delivery, DeliveryReply, NothingWhy, Record};

    #[test]
    fn nothing_keeps_its_tag_and_explained_nothing_round_trips_at_the_cap() {
        let explanation = "é".repeat(256).into_bytes().into_boxed_slice();
        let cases = [
            (Delivery::Nothing, [1].as_slice(), 1),
            (Delivery::NothingExplained(NothingWhy { explanation }), &[5, 0, 0, 2, 0], 517),
        ];
        for (value, prefix, length) in cases {
            let reply = DeliveryReply { value };
            let bytes = reply.encode(&CEILINGS).expect("bounded delivery");
            assert_eq!(bytes.len(), length);
            assert!(bytes.starts_with(prefix));
            let mut reader = Reader::new(&bytes);
            assert_eq!(DeliveryReply::decode(&CEILINGS, &mut reader).expect("valid delivery"), reply);
            assert!(reader.is_empty());
        }
    }
}
