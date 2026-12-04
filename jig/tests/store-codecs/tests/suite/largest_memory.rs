//! Largest values at the ceilings, or at the largest clamp under the cap.

use jig_protocol_store::tasks_v13::Record;
use skein_codec_memory::family;

const CAP: u64 = 64 * 1024 * 1024;

#[test]
fn largest_worker_opening_stays_within_its_codec_bounds() {
    use jig_protocol_store::openings_v3 as wire;
    assert_eq!(wire::WorkerOpening::encoded_bound(&wire::CEILINGS), Some(530_654));
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(1).expect("store family").current,
        jig_protocol_store::openings_v3,
        roots [
            WorkerOpening,
        ]
    );
}

#[expect(clippy::too_many_lines, reason = "one dispatch per schema root")]
#[test]
fn largest_roots_stay_within_decoded_bounds() {
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(3).expect("store family").current,
        jig_protocol_store::core_v6,
        roots [
            OutputRecord,
            Row,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(7).expect("store family").current,
        jig_protocol_store::accounts_v2,
        roots [
            Installation,
            Row,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.first().expect("store family").current,
        jig_protocol_store::component_v3,
        roots [
            Wires,
            Format,
            Manifest,
            Checkpoint,
            RestoreIntent,
            Transcript,
            Attempt,
            HistoryLog,
            TurnLog,
            LogAttempt,
            Floor,
            OutputPlace,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(6).expect("store family").current,
        jig_protocol_store::notes_v1,
        roots [
            Row,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(2).expect("store family").current,
        jig_protocol_store::registry_v1,
        roots [
            Layout,
            Text,
            Job,
            Order,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(9).expect("store family").current,
        jig_protocol_store::secrets_v1,
        roots [
            Digest,
            Source,
            Carried,
            NextCarried,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(5).expect("store family").current,
        jig_protocol_store::people_v17,
        roots [
            Segment,
            ResourceScope,
            Executor,
            PermissionRole,
            Parameter,
            Dependency,
            FieldRule,
            Verdict,
            Row,
        ]
    );
    // QuestionAnswerer now reaches Number64 as an ordinary record, so it
    // is not a schema root. Keep checking its standalone decoder's bound.
    let limits = jig_protocol_store::people_v17::CEILINGS;
    embedded::<jig_protocol_store::people_v17::Number64>(
        jig_protocol_store::STORE_FAMILIES[5].current,
        "Number64",
        &limits,
        limits.values().as_slice(),
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(8).expect("store family").current,
        jig_protocol_store::settings_v3,
        roots [
            FieldRule,
            RevisionItem,
            ApplicationState,
            Default,
            Changed,
            Revision,
            Extent,
            CharterVersion,
            ProjectCharters,
            Proposal,
        ]
    );
    family!(
        CAP,
        jig_protocol_store::STORE_FAMILIES.get(4).expect("store family").current,
        jig_protocol_store::tasks_v13,
        roots [
            PartSegment,
            FieldRule,
            Grant,
            ResourceScope,
            Segment,
            Creation,
            ResultField,
            Row,
            TaskProblem,
            EndRecord,
            PhaseRecord,
            ChangeRecord,
        ]
    );
    // Recipes now reach Parameter directly, but it is also decoded from pieces.
    let limits = jig_protocol_store::tasks_v13::CEILINGS;
    embedded::<jig_protocol_store::tasks_v13::Parameter>(
        jig_protocol_store::STORE_FAMILIES[4].current,
        "Parameter",
        &limits,
        limits.values().as_slice(),
    );
}

fn embedded<R: Record>(text: &'static str, root: &str, limits: &R::Limits, figures: &[u32]) {
    let schema = &skein_codegen::values(text).schema;
    let variants = skein_codegen::largest_variants(schema, root, figures).expect("largest embedded values");
    let longest = variants.iter().map(|bytes| u64::try_from(bytes.len()).expect("length fits")).max();
    assert_eq!(R::encoded_bound(limits), longest, "{root}");
    assert!(longest.expect("a value") <= CAP, "{root}");
    let bound = R::decoded_bound(limits).expect("decoded bound");
    for bytes in variants {
        let mut reader = skein_lib::Reader::new(&bytes);
        let meter = skein_heap::Meter::new();
        meter.start();
        let value = R::decode(limits, &mut reader);
        let measured = meter.end();
        let value = value.unwrap_or_else(|why| panic!("embedded {root} decodes: {why:?}"));
        assert!(reader.is_empty(), "{root}");
        assert!(measured.peak() <= bound, "{root}");
        let length = usize::try_from(value.measure(limits).expect("measured")).expect("u32 fits usize");
        assert_eq!(length, bytes.len(), "{root}");
        assert_eq!(value.encode(limits).expect("round trip").as_ref(), bytes.as_slice(), "{root}");
        drop(value);
        assert_eq!(meter.held(), 0, "{root}");
    }
}
