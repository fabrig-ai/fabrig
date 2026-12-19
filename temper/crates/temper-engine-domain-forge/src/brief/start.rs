//! Ways and Recipes in a brief.
use super::{BriefWords, append, bounds, brief_part};
use crate::{BriefGrant, BriefRead, BriefRecipe, Domain};
use skein_lib::Decimal;
use temper_engine_domain_ways::work::{Refusal, offers};
use temper_protocol_temper_dir::Way;

pub(super) fn ways(domain: &Domain, project: u32, grant: &BriefGrant, parts: u32, bytes: u32) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    if way_lines(domain, project, grant, &mut words).is_err() {
        words = BriefWords::with_capacity(bytes, false);
        append(&mut words, b"- Ways unavailable: this project's `.temper/` could not be read.");
    }
    brief_part(&words, 1, bytes)
}

fn way_lines(domain: &Domain, project: u32, grant: &BriefGrant, words: &mut BriefWords) -> Result<(), Refusal> {
    if let BriefGrant::Fault(why) = grant {
        append(words, b"- None: your grant doesn't read: ");
        append(words, why);
        append(words, b"; ask your person.");
        return Ok(());
    }
    let catalog = offers::catalog(domain.home(project), domain.temper_in_force(project))?;
    match grant {
        BriefGrant::ProjectDefault => {
            if let Some(way) = offers::default(&catalog)? {
                way_line(words, &way, true);
            } else {
                append(words, b"- None: this project offers no way a start can name; ask your person.");
            }
        }
        BriefGrant::Named(names) => {
            let offered = offers::names(&catalog);
            let mut first = true;
            for name in names {
                if let Some(way) = offers::granted_way(&catalog, &offered, name)? {
                    if !first {
                        append(words, b"\n");
                    }
                    way_line(words, &way, first);
                    first = false;
                }
            }
            if first {
                append(words, b"- None: no way your grant names is offered here; ask your person.");
            }
        }
        BriefGrant::Fault(_) => unreachable!("grant faults are reported before the catalogue is read"),
    }
    Ok(())
}

fn way_line(words: &mut BriefWords, way: &Way, default: bool) {
    append(words, b"- `");
    append(words, &way.name);
    append(words, if default { b"`, your default: " } else { b"`: " });
    append(words, &way.headline);
    append(words, b". ");
    if let Some(line) = &way.line {
        append(words, line);
        append(words, b" ");
    }
    append(words, b"Starts with ");
    let recipe = offers::start_recipe(way);
    let executor = offers::start_executor(recipe);
    append(words, executor.subject());
    if executor == offers::StartExecutor::Gathering {
        append(words, b", which start proposes to your person");
    }
    for (index, input) in offers::start_inputs(recipe).iter().enumerate() {
        append(words, if index == 0 { b"; takes " } else { b", " });
        append(words, input);
    }
    append(words, b".");
}

pub(super) fn recipes(delegates: &[BriefRecipe], parts: u32, bytes: u32) -> BriefRead {
    if parts == 0 {
        return BriefRead::Failed(bounds());
    }
    let mut words = BriefWords::with_capacity(bytes, false);
    if delegates.is_empty() {
        append(&mut words, b"- None: your recipe delegates no recipe.");
    }
    for (index, delegate) in delegates.iter().enumerate() {
        if index != 0 {
            append(&mut words, b"\n");
        }
        append(&mut words, b"- `");
        append(&mut words, &delegate.name);
        append(&mut words, b"`, ");
        append(&mut words, delegate.subject);
        if let Some(cap) = delegate.at_most {
            append(&mut words, b", at most ");
            append(&mut words, Decimal::of(u64::from(cap)).as_bytes());
        }
        append(&mut words, b".");
    }
    brief_part(&words, 1, bytes)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build fixtures and compare texts with iterators, strings and vectors"
)]
mod tests {
    use super::{recipes, ways};
    use crate::tests::{LIMITS, adopted, domain, outputs};
    use crate::{
        BriefGrant, BriefRead, BriefRecipe, Domain, DotTemperFile, DotTemperRefusal, DotTemperRevision, Event, Stored,
    };

    const PROJECT: u32 = 5; // The forge tests' adopted home.
    const CHANGE: &str = "Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Starts with a change; takes repository, priority.";
    const GOAL: &str = "Goal. Build one goal on its own branch and land it when done. Starts with an agent; takes repository, priority.";

    /// A domain whose project adopted these method files, as its home's `.temper/` has them.
    fn method(files: &[(&[u8], &[u8])]) -> Domain {
        let mut d = domain();
        drop(outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) }));
        observe(&mut d, 1, files, None);
        d.give_deployment_charters(crate::DeploymentCharters {
            reviewer: None,
            offered: Box::new([crate::CharterRoom {
                name: b"goal".as_slice().into(),
                bytes: Some(100),
                parts: 0,
                wakes: crate::WakeRoom::UNBOUNDED,
            }]),
            limit: 1,
        });
        crate::temper_revision::restore(&mut d, skein_lib::Wall::EPOCH, &mut skein_lib::Queue::uncapped());
        d
    }

    /// The home's `.temper/` is observed again as revision `number`, read or refused, and judged in force.
    fn observe(d: &mut Domain, number: u64, files: &[(&[u8], &[u8])], refused: Option<DotTemperRefusal>) {
        let home = adopted().provider;
        let files =
            files.iter().map(|(path, bytes)| DotTemperFile { path: (*path).into(), bytes: (*bytes).into() }).collect();
        let read = refused.is_none();
        let record = Stored::DotTemperRevision(DotTemperRevision {
            project: PROJECT,
            home,
            number,
            commit: read.then_some([1; 32]),
            roles: Box::default(),
            observed: number,
            method: read,
            delivery_hook: false,
            files,
            refused,
        });
        drop(outputs(d, Event::Restore { record }));
        crate::temper_revision::restore(d, skein_lib::Wall::EPOCH, &mut skein_lib::Queue::uncapped());
    }

    const GOAL_CHARTER: (&[u8], &[u8]) = (b".temper/charters/goal.md", b"Build the goal.\n");
    const GIVE: &[u8] = b"headline = 'Give it'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'goal' }\ncontract = 'change'\n";

    const LAND: (&[u8], &[u8]) = (b".temper/ways/land.toml", temper_protocol_temper_dir::STOCK_LAND.text);
    const GATHER: (&[u8], &[u8]) = (
        b".temper/ways/gather.toml",
        b"headline = 'Bring the pieces together'\nstart = 'gather'\ntakes = ['words']\n[tasks.gather]\nexecutor = 'gathering'\ngathers = 'piece'\n[tasks.piece]\nexecutor = { agent = 'goal' }\n",
    );

    #[test]
    fn a_roles_ways_in_a_project_say_what_a_start_can_name() {
        for (what, files, grant, expected) in [
            (
                "only a landing exit offered: no default",
                vec![(b".temper/ways.toml".as_slice(), b"offer = ['land']".as_slice()), LAND],
                BriefGrant::ProjectDefault,
                "- None: this project offers no way a start can name; ask your person.",
            ),
            (
                "a granted landing exit is no way",
                vec![(b".temper/ways.toml".as_slice(), b"offer = ['land']".as_slice()), LAND],
                grant(&["land"]),
                "- None: no way your grant names is offered here; ask your person.",
            ),
            (
                "the project names its default among the ways it offers",
                vec![
                    (
                        b".temper/ways.toml".as_slice(),
                        b"offer = ['land', 'gather', 'give']\ndefault = 'give'".as_slice(),
                    ),
                    LAND,
                    GATHER,
                    GOAL_CHARTER,
                    (b".temper/ways/give.toml", GIVE),
                ],
                BriefGrant::ProjectDefault,
                "- `give`, your default: Give it. Starts with a change; takes repository, priority.",
            ),
            (
                "a gathering goes to the person",
                vec![
                    (b".temper/ways.toml".as_slice(), b"offer = ['land', 'gather']".as_slice()),
                    LAND,
                    GATHER,
                    GOAL_CHARTER,
                ],
                grant(&["land", "gather"]),
                "- `gather`, your default: Bring the pieces together. Starts with a gathering, which start proposes to your person; takes priority.",
            ),
        ] {
            let d = method(&files);
            assert_eq!(got(ways(&d, PROJECT, &grant, 1, LIMITS.brief_bytes)), (expected.to_owned(), 0), "{what}");
        }
    }

    #[test]
    fn a_roles_ways_follow_the_revision_in_force_at_each_read() {
        const OFFERS: &[u8] = b".temper/ways.toml";
        let mut d = method(&[
            (OFFERS, b"offer = ['land', 'gather', 'give']"),
            LAND,
            GATHER,
            GOAL_CHARTER,
            (b".temper/ways/give.toml", GIVE),
        ]);
        let grant = grant(&["land", "missing", "gather", "give"]);
        assert_eq!(
            got(ways(&d, PROJECT, &grant, 1, LIMITS.brief_bytes)).0,
            "- `gather`, your default: Bring the pieces together. Starts with a gathering, which start proposes to your person; takes priority.\n- `give`: Give it. Starts with a change; takes repository, priority."
        );
        let later =
            [(OFFERS, b"offer = ['land', 'give']".as_slice()), LAND, GOAL_CHARTER, (b".temper/ways/give.toml", GIVE)];
        observe(&mut d, 2, &later, None);
        assert_eq!(
            got(ways(&d, PROJECT, &grant, 1, LIMITS.brief_bytes)).0,
            "- `give`, your default: Give it. Starts with a change; takes repository, priority.",
            "the next read takes the latest revision"
        );
    }

    #[test]
    fn a_roles_ways_say_when_temper_is_unread() {
        const UNAVAILABLE: &str = "- Ways unavailable: this project's `.temper/` could not be read.";
        let refused =
            DotTemperRefusal { commit: None, observed: 1, words: b"the forge refused the read".as_slice().into() };
        let mut unread = domain();
        drop(outputs(&mut unread, Event::Restore { record: Stored::Repository(adopted()) }));
        let mut refusing = domain();
        drop(outputs(&mut refusing, Event::Restore { record: Stored::Repository(adopted()) }));
        observe(&mut refusing, 1, &[], Some(refused));
        for (what, d) in [("no revision taken", &unread), ("a read the forge refused", &refusing)] {
            for grant in [BriefGrant::ProjectDefault, grant(&["goal"])] {
                assert_eq!(got(ways(d, PROJECT, &grant, 1, LIMITS.brief_bytes)), (UNAVAILABLE.to_owned(), 0), "{what}");
            }
        }
    }

    fn grant(names: &[&str]) -> BriefGrant {
        BriefGrant::Named(names.iter().map(|name| Box::from(name.as_bytes())).collect())
    }

    fn got(read: BriefRead) -> (String, u64) {
        let BriefRead::Got { bytes, left } = read else { panic!("expected the section's words: {read:?}") };
        (String::from_utf8_lossy(&bytes).into_owned(), left)
    }

    #[test]
    fn a_roles_ways_follow_grant_order_or_list_the_default_alone() {
        let d = domain();
        for (what, grant, expected) in [
            ("a grant's order", grant(&["goal", "change"]), format!("- `goal`, your default: {GOAL}\n- `change`: {CHANGE}")),
            ("the first of a grant is its default", grant(&["change", "goal"]), format!("- `change`, your default: {CHANGE}\n- `goal`: {GOAL}")),
            ("no grant", BriefGrant::ProjectDefault, format!("- `change`, your default: {CHANGE}")),
            ("a landing exit and an unoffered way", grant(&["land", "absent", "goal"]), format!("- `goal`, your default: {GOAL}")),
            (
                "nothing offered",
                grant(&["land", "absent"]),
                "- None: no way your grant names is offered here; ask your person.".to_owned(),
            ),
            (
                "a grant that does not read",
                BriefGrant::Fault(b"line 4: `May tighten:` names `llm`, which only `May set:` gives".as_slice().into()),
                "- None: your grant doesn't read: line 4: `May tighten:` names `llm`, which only `May set:` gives; ask your person."
                    .to_owned(),
            ),
        ] {
            assert_eq!(got(ways(&d, PROJECT, &grant, 1, LIMITS.brief_bytes)), (expected, 0), "{what}");
        }
        assert!(matches!(ways(&d, PROJECT, &BriefGrant::ProjectDefault, 0, LIMITS.brief_bytes), BriefRead::Failed(_)));
    }

    #[test]
    fn a_ways_section_is_cut_at_its_bound() {
        const BOUND: u32 = 64;
        let d = domain();
        let (text, left) = got(ways(&d, PROJECT, &grant(&["goal", "change"]), 1, BOUND));
        assert!(text.starts_with("- `goal`, your default: Goal."), "{text}");
        assert_eq!((text.len(), left > 0), (usize::try_from(BOUND).expect("a small bound"), true));
    }

    fn edge(name: &str, subject: &'static str, at_most: Option<u32>) -> BriefRecipe {
        BriefRecipe { name: name.as_bytes().into(), subject: subject.as_bytes(), at_most }
    }

    #[test]
    fn a_works_recipes_list_each_edge_with_its_cap_or_say_there_are_none() {
        let edges =
            [edge("inner", "an agent", None), edge("change", "a change", Some(2)), edge("consult", "a person", None)];
        assert_eq!(
            got(recipes(&edges, 1, LIMITS.brief_bytes)),
            ("- `inner`, an agent.\n- `change`, a change, at most 2.\n- `consult`, a person.".to_owned(), 0)
        );
        assert_eq!(
            got(recipes(&[], 1, LIMITS.brief_bytes)),
            ("- None: your recipe delegates no recipe.".to_owned(), 0)
        );
        assert!(matches!(recipes(&edges, 0, LIMITS.brief_bytes), BriefRead::Failed(_)));
        let (text, left) = got(recipes(&edges, 1, 40));
        assert!(text.starts_with("- `inner`, an agent.\n- `change`"), "{text}");
        assert_eq!((text.len(), left > 0), (40, true));
    }
}
