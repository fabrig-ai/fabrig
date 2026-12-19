use super::*;

const PREFIX: &[u8] = b"the goal's routed findings are neither claimed nor returned: ";
const END: &[u8] =
    b". Claim each with a change that names it, and its test where its proof needs one, or return it with why.";

fn held_on(left: &[u32]) -> c::Closer {
    let mut closer = c::Closer::new();
    closer.acceptance.stands = c::AcceptanceStands::Held;
    closer.acceptance.left = left.into();
    closer
}

#[test]
fn the_acceptance_hold_names_each_finding_left_by_its_project_and_number() {
    for (project, left, named) in [
        (1, &[1][..], b"finding 1/1".as_slice()),
        (1, &[1, 3], b"finding 1/1, finding 1/3"),
        (12, &[7, 8, 9], b"finding 12/7, finding 12/8, finding 12/9"),
    ] {
        assert_eq!(
            acceptance_hold_words(project, &held_on(left)),
            skein_lib::bytes::concat(&[PREFIX, named, END]),
            "findings {left:?} of project {project}"
        );
    }
}

#[test]
fn a_long_acceptance_hold_counts_the_findings_it_cuts_within_its_bound() {
    const MANY: u32 = 100;
    let bound = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).expect("hold words bound");
    let mut left = List::uncapped();
    for number in 1..=MANY {
        left.push(number).expect("a hundred findings");
    }
    let words = acceptance_hold_words(1, &held_on(left.as_slice()));
    assert!(words.len() <= bound, "{} bytes", words.len());
    let cut = skein_lib::bytes::find(&words, b", and ").expect("the cut is counted");
    let named = skein_lib::bytes::count(&words[..cut], b"finding 1/", MANY);
    assert!(named > 1 && named < MANY, "{named} findings are named");
    let more = decimal(u64::from(MANY - named));
    assert_eq!(&words[cut..], skein_lib::bytes::concat(&[b", and ", &more, b" more", END]).as_ref());
    // The cut leaves no room for one more finding with its count: it is the last that fits.
    let next = decimal(u64::from(named + 1));
    let fewer = decimal(u64::from(MANY - named - 1));
    let longer = skein_lib::bytes::concat(&[&words[..cut], b", finding 1/", &next, b", and ", &fewer, b" more", END]);
    assert!(longer.len() > bound, "one more finding would fit: {} bytes", longer.len());
}
