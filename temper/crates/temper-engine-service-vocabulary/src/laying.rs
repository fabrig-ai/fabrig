//! The service and host’s playground laying handoff (temper/docs/design/protocol/setup/playground-laying.md, 5.2).
use alloc::boxed::Box;
use jig_protocol_config::{Path, Segment};
use skein_lib::{Decimal, Wall, Writer};
use temper_engine_domain::{Deployment, Record};

#[derive(Debug)]
pub struct Lay {
    pub deployment: Deployment,
    pub site: Box<temper_engine_domain_boundary::Site>,
    pub now: Wall,
}

#[derive(Debug)]
pub struct Laid {
    pub rows: Box<[Record]>,
    pub deployment: Deployment,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    pub path: Path,
    pub words: &'static [u8],
}
impl Refusal {
    #[must_use]
    pub fn line(&self) -> Box<[u8]> {
        let mut size = self.words.len().checked_add(3).expect("diagnostic suffix");
        let mut member = false;
        for segment in &self.path.segments {
            let extra = match segment {
                Segment::Member(name) => {
                    let extra = name.len().checked_add(usize::from(member)).expect("document member");
                    member = true;
                    extra
                }
                Segment::Index(n) => Decimal::of(u64::from(*n)).as_bytes().len().checked_add(2).expect("index text"),
            };
            size = size.checked_add(extra).expect("document path fits memory");
        }
        if self.path.segments.is_empty() {
            size = size.checked_add(8).expect("root label");
        }
        let mut out = Writer::new(size);
        if self.path.segments.is_empty() {
            out.put(b"document").expect("root label measured");
        }
        let mut member = false;
        for segment in &self.path.segments {
            match segment {
                Segment::Member(name) => {
                    if member {
                        out.put(b".").expect("measured dot");
                    }
                    out.put(name).expect("measured member");
                    member = true;
                }
                Segment::Index(n) => {
                    out.put(b"[").expect("measured bracket");
                    out.put(Decimal::of(u64::from(*n)).as_bytes()).expect("measured index");
                    out.put(b"]").expect("measured bracket");
                }
            }
        }
        out.put(b": ").expect("measured separator");
        out.put(self.words).expect("measured words");
        out.put(b"\n").expect("measured newline");
        out.finish()
    }
}
