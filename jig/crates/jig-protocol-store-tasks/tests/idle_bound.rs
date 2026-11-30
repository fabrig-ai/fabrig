//! An older write holding gets the schema's default for its missing bound.
#![cfg(test)]

use jig_protocol_store_tasks::{SCHEMA, tasks_v13 as wire};
use skein_codec::{
    Record,
    layout::{Plan, Workspace},
    schema,
};
use skein_lib::{Buffer, Reader};

#[test]
fn a_pre_bound_write_holding_reads_with_no_idle_bound() {
    let old_text = SCHEMA.replace(" idle_bound: option IdleBound = none", "");
    let old = schema::parse(old_text.as_bytes()).expect("prior tasks schema");
    let new = schema::parse(SCHEMA.as_bytes()).expect("current tasks schema");
    let root = b"WriteHolding";
    let plan = Plan::derive(&old, old.root(root, None).unwrap(), &[], &new, new.root(root, None).unwrap(), &[])
        .expect("the missing field has a default");
    let mut work = Workspace::new();
    assert!(work.fit(&plan));
    let mut current = Buffer::with_capacity(16);
    // Name: connector 2, empty path; kind 1. No option tag followed kind.
    let prior = [0, 2, 0, 0, 0, 0, 0, 1];
    plan.convert(&prior, &mut current, &mut work).expect("read old holding through the layout plan");
    let mut reader = Reader::new(current.as_slice());
    let holding = wire::WriteHolding::read(&wire::CEILINGS, &mut reader).expect("current holding");
    assert_eq!((holding.resource.connector, holding.kind, holding.idle_bound), (2, 1, None));
    assert!(reader.is_empty());
}
