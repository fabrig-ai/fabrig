//! A brief section whose forge read fails: words beside its partner, or the section's failure when it has none.
use super::ci_brief::{HEAD, SECTION, planned_read_partner, take};
use super::*;
use skein_forge::api::Error;
use temper_engine_domain_forge_change as change;

const PARTNER: Token = Token::new(100);

/// What a failed read leaves of its section.
enum Left {
    /// The section stands on its partner, with these words in its place.
    Words(&'static str),
    /// The section fails, in this class and these words.
    Failed(BriefFate, &'static str),
}

/// A repair's pull or checks section, planned beside its partner when it has one, waiting on its first read.
fn gathering(checks: bool, partner: bool) -> (Domain, Token) {
    let mut config = configured()[0].clone();
    config.git = b"https://forge.example".as_slice().into();
    let mut d = setup_domain(&[config], false);
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    let mut row = fixtures::opening_row();
    row.pull = Some(1);
    row.change.last_head = Some(HEAD);
    row.change.clean = Box::new([HEAD]);
    row.change.state = change::State::Repairing { requested: true, why: change::Repair::Ci };
    outputs(&mut d, Event::Change { row });
    let item = BriefItem { repository: REPO.repository, number: 1 };
    let pull = BriefSource::Pull { item, head: BriefCommit(HEAD) };
    let ci = BriefSource::Ci { item, head: BriefCommit(HEAD) };
    let (own, other) = if checks { (ci, pull) } else { (pull, ci) };
    let partner = partner.then_some(PARTNER);
    if partner.is_some() {
        outputs(&mut d, Event::PlanBrief { section: PARTNER, source: other, partner: None });
    }
    let owner = planned_read_partner(&mut d, own, 4608, partner);
    (d, owner)
}

#[test]
fn a_section_that_cannot_be_read_stands_on_its_partner_in_words_or_fails_by_its_error() {
    use BriefFate::{Capacity, Permanent};
    let wrong = "the forge's answer did not match its read";
    let rows: [(&str, bool, bool, Error, &str, &str, Left); 7] = [
        (
            "a wrong pull answer beside the checks",
            false,
            true,
            Error::InvalidAnswer,
            "item",
            wrong,
            Left::Words("[the pull request could not be read: the forge's answer did not match its read]\n"),
        ),
        (
            "wrong checks beside the pull",
            true,
            true,
            Error::InvalidAnswer,
            "checks",
            wrong,
            Left::Words("[the failed checks could not be read: the forge's answer did not match its read]\n"),
        ),
        (
            "a forbidden pull beside the checks",
            false,
            true,
            Error::Forbidden,
            "item",
            "the forge forbids this read",
            Left::Words("[the pull request could not be read: the forge forbids this read]\n"),
        ),
        (
            "a wrong pull answer with no partner",
            false,
            false,
            Error::InvalidAnswer,
            "item",
            wrong,
            Left::Failed(Permanent, wrong),
        ),
        (
            "a forge not connected, whatever the partner",
            false,
            true,
            Error::NotConnected,
            "item",
            "the forge is not connected",
            Left::Failed(Capacity, "the forge is not connected"),
        ),
        (
            "a forge that cannot be reached",
            true,
            true,
            Error::Unavailable,
            "checks",
            "the forge could not be reached",
            Left::Failed(Capacity, "the forge could not be reached"),
        ),
        (
            "a forge that does not answer in time",
            false,
            false,
            Error::Timeout,
            "item",
            "the forge did not answer in time",
            Left::Failed(Capacity, "the forge did not answer in time"),
        ),
    ];
    for (name, checks, partner, error, stage, reason, left) in rows {
        let (mut d, owner) = gathering(checks, partner);
        let mut out = Queue::uncapped();
        assert!(brief::brief_answer(&mut d, owner, Err(error), LIMITS.client.rows, env().now, &mut out), "{name}");
        let refused = Request::BriefReadRefused { section: SECTION, stage, reason, heads: None, error: Some(error) };
        assert_eq!(out.pop(), Some(refused), "{name}");
        match left {
            Left::Words(words) => {
                let bytes = take(&mut d);
                assert!(bytes.ends_with(words.as_bytes()), "{name}");
                let size =
                    Request::BriefSized { section: SECTION, size: Ok(u32::try_from(bytes.len()).expect("small")) };
                assert_eq!(out.pop(), Some(size), "{name}");
            }
            Left::Failed(fate, words) => {
                let unread = BriefUnread { fate, words: Box::from(words.as_bytes()) };
                assert_eq!(out.pop(), Some(Request::BriefSized { section: SECTION, size: Err(unread) }), "{name}");
                assert!(d.take_brief(SECTION).is_none(), "{name}: a failed section keeps no words");
            }
        }
        assert!(out.is_empty(), "{name}");
    }
}
