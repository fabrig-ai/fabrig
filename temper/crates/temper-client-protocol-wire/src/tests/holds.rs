//! Hold tags and plans to and from the layout without the new causes (temper/docs/design/protocol/wires.md, 9).
use crate::{CLIENT_SCHEMA, PUBLIC_SCHEMA, public_v1 as public, v1 as w};
use skein_codec::{
    Record,
    layout::{Misconverted, Mode, Plan, Refused, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader};

const ADDED: &str = ", runner, red_stands, close_refused, copy, goal_base }";
const LAST_KEPT_TAG: u8 = 13;

#[test]
fn new_hold_tags_are_append_only_and_cannot_be_sent_at_the_older_layout() {
    use public::PublicHold as P;
    use w::Hold as H;
    let rows = [
        (0, "stalled", H::Stalled, P::Stalled),
        (1, "repairs", H::Repairs, P::Repairs),
        (2, "resolutions", H::Resolutions, P::Resolutions),
        (3, "updates", H::Updates, P::Updates),
        (4, "moved", H::Moved, P::Moved),
        (5, "missing", H::Missing, P::Missing),
        (6, "closed", H::Closed, P::Closed),
        (7, "retargeted", H::Retargeted, P::Retargeted),
        (8, "failed", H::Failed, P::Failed),
        (9, "rejected", H::Rejected, P::Rejected),
        (
            10,
            "authority",
            H::Authority(w::AuthorityHold { reason: b"needs more tasks".as_slice().into() }),
            P::Authority,
        ),
        (11, "questions", H::Questions, P::Questions),
        (12, "flake", H::Flake, P::Flake),
        (13, "no_test", H::NoTest, P::NoTest),
        (14, "runner", H::Runner, P::Runner),
        (15, "red_stands", H::RedStands, P::RedStands),
        (16, "close_refused", H::CloseRefused, P::CloseRefused),
        (17, "copy", H::Copy, P::Copy),
        (18, "goal_base", H::GoalBase, P::GoalBase),
    ];
    let encoded = rows.map(|(tag, name, client, public)| {
        let c = client.encode(&w::CEILINGS).expect("client hold");
        let p = public.encode(&public::CEILINGS).expect("public hold");
        assert_eq!(c.first(), Some(&tag), "client {name}");
        assert_eq!(p.as_ref(), &[tag], "public {name} has no payload");
        assert_eq!(H::decode(&w::CEILINGS, &mut Reader::new(&c)), Ok(client));
        assert_eq!(P::decode(&public::CEILINGS, &mut Reader::new(&p)), Ok(public));
        (tag, name, c, p)
    });
    for (decl, source) in [("Hold", CLIENT_SCHEMA), ("PublicHold", PUBLIC_SCHEMA)] {
        let prior = source.replace(ADDED, " }");
        let older = schema::parse(prior.as_bytes()).expect("previous hold layout");
        let newer = schema::parse(source.as_bytes()).expect("current hold layout");
        let old = older.root(decl.as_bytes(), None).expect("previous enum");
        let new = newer.root(decl.as_bytes(), None).expect("current enum");
        assert_ne!(older.layout(old, &[]).unwrap(), newer.layout(new, &[]).unwrap(), "{decl} has a new layout");
        let to_new = Plan::between(Mode::Read, &older, old, &[], &newer, new, &[]).expect("old holds can be read");
        let mut work = Workspace::new();
        let mut out = Buffer::with_capacity(64);
        assert!(work.fit(&to_new));
        for (tag, _, client, public) in &encoded {
            if *tag <= LAST_KEPT_TAG {
                let bytes = if decl == "Hold" { client } else { public };
                to_new.convert(bytes, &mut out, &mut work).expect("kept hold read unchanged");
                assert_eq!(out.as_slice(), bytes.as_ref());
            }
        }
        for mode in [Mode::Read, Mode::Keep] {
            let to_old = Plan::between(mode, &newer, new, &[], &older, old, &[]).expect("a per-value plan");
            assert!(work.fit(&to_old));
            for (tag, name, client, public) in &encoded {
                let bytes = if decl == "Hold" { client } else { public };
                let converted = to_old.convert(bytes, &mut out, &mut work);
                if *tag <= LAST_KEPT_TAG {
                    converted.expect("kept hold written unchanged");
                    assert_eq!(out.as_slice(), bytes.as_ref());
                } else {
                    let Err(Misconverted::Refused(index)) = converted else {
                        panic!("the older {decl} must refuse {name}, got {converted:?}")
                    };
                    assert_eq!(to_old.refusal(index), Some((Refused::Variant, decl, *name)));
                }
            }
        }
    }
}
