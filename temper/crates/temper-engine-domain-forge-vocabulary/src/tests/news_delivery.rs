use super::REPO;
use crate::{Class, Topic};
use jig_domain_core_vocabulary::tasks::NewsClass;

#[test]
fn news_delivery_uses_topic_and_class() {
    assert!(Topic::Pull { repository: REPO, number: 1 }.delivers_each());
    assert!(!Topic::Landings { repository: REPO, branch: b"main".as_slice().into() }.delivers_each());
    assert!(!Topic::Findings { project: 1 }.delivers_each());

    assert_eq!(Class::Wakes.news_class(), NewsClass::Wakes);
    assert_eq!(Class::Kept.news_class(), NewsClass::Kept);
    assert_eq!(Class::Dropped.news_class(), NewsClass::Dropped);
}
