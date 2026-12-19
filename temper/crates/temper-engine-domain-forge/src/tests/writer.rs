//! A forge's writer is given once the access is known.
use super::*;
use skein_forge_client::Writer;

fn writerless() -> Domain {
    Domain::new(
        &LIMITS,
        4,
        Config { push: None, namespace: Box::from(&b"test"[..]), writers: Box::new([]) },
        &[GitIdentity { forge: 1, credential: 1 }],
        &configured()[..1],
        false,
    )
    .expect("valid connector")
}

fn given(d: &mut Domain, writer: Writer) -> (bool, Box<[Request]>) {
    let mut out = Queue::uncapped();
    let accepted = crate::writer(d, &env(), writer, &mut out);
    (accepted, collected(out))
}

#[test]
fn a_runtime_writer_is_kept_once_and_refused_writers_keep_nothing() {
    let mut d = writerless();
    let writer = Writer { forge: REPO.forge, author: 1 };
    // An author of 0 is refused; the first good writer is kept once; the same writer again is
    // accepted without a second save; another author for the same forge is refused.
    for (offered, accepted, saves, kept) in [
        (Writer { author: 0, ..writer }, false, 0_u32, None::<u64>),
        (writer, true, 1_u32, Some(1_u64)),
        (writer, true, 0_u32, Some(1_u64)),
        (Writer { author: 2, ..writer }, false, 0_u32, Some(1_u64)),
        (Writer { author: 0, ..writer }, false, 0_u32, Some(1_u64)),
    ] {
        let (got, out) = given(&mut d, offered);
        assert_eq!(got, accepted, "{offered:?}");
        let mut saved = 0_u32;
        for request in &out {
            if let Request::Save { record, .. } = request {
                saved = saved.saturating_add(1);
                assert_eq!(record, &Stored::Writer(writer), "only the good writer is saved");
                assert_eq!(stored_key(record), Key::Writer(writer.forge), "kept under its forge");
            }
        }
        assert_eq!(saved, saves, "{offered:?}: {out:?}");
        assert_eq!(d.writers.get(&writer.forge).copied(), kept, "{offered:?}");
    }
}
