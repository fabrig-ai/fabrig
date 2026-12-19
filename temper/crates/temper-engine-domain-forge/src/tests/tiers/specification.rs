//! A tier task's first words name its repository and the execution about to be dispatched.
use super::*;

#[test]
fn a_tier_tasks_words_name_its_repository_and_the_branch_and_commit_it_dispatches() {
    let d = configured(None);
    let words = d.tier_specification(REPO, TIER, 1, NEXT_TIP).expect("a configured repository");
    let commit = String::from_utf8(commit_text(&NEXT_TIP).into_vec()).expect("hex commit");
    let expected = format!(
        "Tier browser run 1\nRepository: org/repo\nJudged run: commit {commit}, branch temper/tier/browser.1\n"
    );
    assert_eq!(String::from_utf8(words.into_vec()).expect("UTF-8 words"), expected);
    let later = d.tier_specification(REPO, TIER, 7, LAST_TIP).expect("a configured repository");
    let commit = String::from_utf8(commit_text(&LAST_TIP).into_vec()).expect("hex commit");
    let expected = format!(
        "Tier browser run 7\nRepository: org/repo\nJudged run: commit {commit}, branch temper/tier/browser.7\n"
    );
    assert_eq!(String::from_utf8(later.into_vec()).expect("UTF-8 words"), expected);
    assert_eq!(d.tier_specification(api::Repository { forge: 9, repository: 9 }, TIER, 1, NEXT_TIP), None);
}
