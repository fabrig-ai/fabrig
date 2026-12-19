//! Names and byte budgets for forge brief sections and document titles.
use alloc::boxed::Box;
use jig_domain_contract::parts;
use skein_lib::Writer;
use temper_engine_domain_boundary::ForgeBriefKind;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::BriefLimits;
pub mod planning;

pub const DOCUMENT_KINDS: u16 = 16;

#[must_use]
pub fn document_source(document: &parts::Document) -> Option<forge::BriefDocument> {
    let [prefix, host, owner, name, branch, segments @ ..] = document.name.segments.as_ref() else { return None };
    if prefix.as_ref() != b"forge" || branch.as_ref() != b"branch" || segments.is_empty() {
        return None;
    }
    let mut bytes = segments.len().checked_sub(1).expect("branch has a segment");
    for segment in segments {
        bytes = bytes.checked_add(segment.len()).expect("bounded branch name");
    }
    let mut branch = Writer::new(bytes);
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 {
            branch.put(b"/").expect("branch separator counted");
        }
        branch.put(segment).expect("branch segment counted");
    }
    Some(forge::BriefDocument {
        host: host.clone(),
        owner: owner.clone(),
        name: name.clone(),
        branch: branch.finish(),
        path: document.path.clone(),
        heading: document.heading.clone(),
    })
}

#[must_use]
pub fn document_title(document: &parts::Document, source: Option<&forge::BriefDocument>) -> Box<[u8]> {
    let mut bytes = document.path.len();
    if let Some(source) = source {
        bytes = bytes
            .checked_add(source.owner.len())
            .expect("bounded owner")
            .checked_add(source.name.len())
            .expect("bounded repository")
            .checked_add(2)
            .expect("title separators");
        if let Some(heading) = &document.heading {
            bytes =
                bytes.checked_add(heading.len()).expect("bounded heading").checked_add(4).expect("heading punctuation");
        }
    }
    let mut title = Writer::new(bytes);
    if let Some(source) = source {
        title.put(&source.owner).expect("owner counted");
        title.put(b"/").expect("separator counted");
        title.put(&source.name).expect("repository counted");
        title.put(b" ").expect("separator counted");
    }
    title.put(&document.path).expect("path counted");
    if source.is_some()
        && let Some(heading) = &document.heading
    {
        title.put(b", \"").expect("heading punctuation counted");
        title.put(heading).expect("heading counted");
        title.put(b"\"").expect("heading punctuation counted");
    }
    title.finish()
}

#[must_use]
pub fn forge_brief_kind(source: &forge::BriefSource) -> ForgeBriefKind {
    match source {
        forge::BriefSource::Document => unreachable!("documents are planned by PlanDocument"),
        forge::BriefSource::Home { .. } => ForgeBriefKind::Home,
        forge::BriefSource::Exits { .. } => ForgeBriefKind::Exits,
        forge::BriefSource::Ways { .. } => ForgeBriefKind::Ways,
        forge::BriefSource::Recipes { .. } => ForgeBriefKind::Recipes,
        forge::BriefSource::Findings { .. } => ForgeBriefKind::Findings,
        forge::BriefSource::DecidedItems { .. } => ForgeBriefKind::DecidedItems,
        forge::BriefSource::Documents { .. } | forge::BriefSource::ChatFiles { .. } => ForgeBriefKind::Documents,
        forge::BriefSource::Ci { .. }
        | forge::BriefSource::CopyLandingRepair { .. }
        | forge::BriefSource::ChangeLandingFailure { .. } => ForgeBriefKind::Ci,
        forge::BriefSource::Reviews { .. }
        | forge::BriefSource::Request { .. }
        | forge::BriefSource::ChangeReviews { .. } => ForgeBriefKind::Reviews,
        forge::BriefSource::Pull { .. } => ForgeBriefKind::Pull,
        forge::BriefSource::Change { .. } => ForgeBriefKind::Change,
    }
}

#[must_use]
pub fn forge_brief_name(kind: u16) -> &'static [u8] {
    match kind {
        1 => b"ci",
        2 => b"reviews",
        3 => b"pull",
        4 => b"home",
        5 => b"exits",
        6 => b"documents",
        7 => b"ways",
        8 => b"recipes",
        9 => b"findings",
        10 => b"decided items",
        11 => b"change",
        _ => {
            assert!(kind >= DOCUMENT_KINDS, "forge brief kind");
            b"document"
        }
    }
}

#[must_use]
pub fn forge_kind_number(kind: &ForgeBriefKind) -> u16 {
    match kind {
        ForgeBriefKind::Document(_) => unreachable!("document kinds carry their charter index"),
        ForgeBriefKind::Home => 4,
        ForgeBriefKind::Exits => 5,
        ForgeBriefKind::Documents => 6,
        ForgeBriefKind::Ways => 7,
        ForgeBriefKind::Recipes => 8,
        ForgeBriefKind::Findings => 9,
        ForgeBriefKind::DecidedItems => 10,
        ForgeBriefKind::Ci => 1,
        ForgeBriefKind::Reviews => 2,
        ForgeBriefKind::Pull => 3,
        ForgeBriefKind::Change => 11,
    }
}

#[must_use]
pub fn forge_brief_budget(kind: &ForgeBriefKind, brief: &BriefLimits) -> u32 {
    match kind {
        ForgeBriefKind::Document(_) => brief.budgets.document,
        ForgeBriefKind::Home => forge::HOME_SECTION_BYTES,
        ForgeBriefKind::Exits
        | ForgeBriefKind::Ways
        | ForgeBriefKind::Recipes
        | ForgeBriefKind::Findings
        | ForgeBriefKind::DecidedItems => brief.read_bytes,
        ForgeBriefKind::Documents => forge::DOCUMENTS_SECTION_BYTES,
        ForgeBriefKind::Ci => brief.budgets.ci,
        ForgeBriefKind::Reviews => brief.budgets.reviews,
        ForgeBriefKind::Pull | ForgeBriefKind::Change => brief.budgets.pull,
    }
}

#[cfg(test)]
mod tests {
    use super::{ForgeBriefKind, forge_brief_budget, forge_brief_name, forge_kind_number};
    use temper_engine_domain_forge as forge;

    #[test]
    fn the_home_section_has_the_adoption_holds_exact_words() {
        let expected = b"This chat began before org/repo was adopted, so you can read org/repo but not push to it. Tell the person, in your next reply: \"This chat began before org/repo was adopted, so I can read it but not push. Start a new chat to push.\"";
        assert_eq!(
            forge::home_access_reason(b"org", b"repo", forge::HOME_SECTION_BYTES),
            forge::BriefRead::Got { bytes: expected.as_slice().into(), left: 0 },
        );
    }

    #[test]
    fn the_home_section_constant_fits_the_longest_admitted_names() {
        let mut names = skein_lib::List::with_capacity(forge::PANEL_NAME_BYTES);
        for _ in 0..forge::PANEL_NAME_BYTES {
            names.push(b'x').expect("name bound");
        }
        let names = names.into_boxed();
        let forge::BriefRead::Got { bytes, left } =
            forge::home_access_reason(&names, &names, forge::HOME_SECTION_BYTES)
        else {
            panic!("home reason")
        };
        assert_eq!(left, 0);
        assert_eq!(bytes.len(), usize::try_from(forge::HOME_SECTION_BYTES).expect("section bytes"));
        let brief = temper_engine_step_kit::start::limits().brief;
        assert_eq!(forge_brief_budget(&ForgeBriefKind::Home, &brief), forge::HOME_SECTION_BYTES);
    }

    #[test]
    fn a_forge_sections_failure_is_named_by_its_kind() {
        for (kind, name) in [
            (ForgeBriefKind::Ci, b"ci".as_slice()),
            (ForgeBriefKind::Reviews, b"reviews"),
            (ForgeBriefKind::Pull, b"pull"),
            (ForgeBriefKind::Home, b"home"),
            (ForgeBriefKind::Exits, b"exits"),
            (ForgeBriefKind::Documents, b"documents"),
            (ForgeBriefKind::Ways, b"ways"),
            (ForgeBriefKind::Recipes, b"recipes"),
            (ForgeBriefKind::Findings, b"findings"),
            (ForgeBriefKind::DecidedItems, b"decided items"),
            (ForgeBriefKind::Change, b"change"),
        ] {
            assert_eq!(forge_brief_name(forge_kind_number(&kind)), name, "{kind:?}");
        }
    }
}
