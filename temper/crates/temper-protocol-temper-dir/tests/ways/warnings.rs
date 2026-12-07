use super::*;
use temper_protocol_temper_dir::STOCK_LAND;

const LAND: &str = ".temper/ways/land.toml";
const OFFER: &str = "offer = ['land']\n[defaults]\ngates = { base = [] }\n";
const LEGACY: &str = "questions = 'up'\n";

pub(super) fn retired(path: &str, line: u32) -> Fault {
    Fault {
        path: path.as_bytes().into(),
        line,
        why: b"`questions`: questions always go up; read and ignored".as_slice().into(),
    }
}

fn land_with(member: &str) -> String {
    let text = str::from_utf8(STOCK_LAND.text).unwrap();
    text.replace("[tasks.land]\n", &format!("[tasks.land]\n{member}"))
}

#[test]
fn legacy_up_warns_once_per_member_in_judgement_order() {
    for (member, warnings) in [("", vec![]), (LEGACY, vec![retired(OFFERS, 4), retired(LAND, 9)])] {
        let offers = format!("{OFFER}{member}");
        let way = land_with(member);
        let files = [(LAND.as_bytes(), way.as_bytes()), (OFFERS.as_bytes(), offers.as_bytes())];
        let verdict = judge_files(&files, &deployment(), &LANDING_BOUNDS, &[]);
        assert_eq!(
            verdict,
            Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: warnings.into_boxed_slice() }
        );
    }
}

#[test]
fn warnings_are_capped_separately_from_faults() {
    const KEPT: usize = 16; // protocol/temper-dir.md, 8, the number of retained warnings.
    let warning = land_with(LEGACY);
    let ways = (0..KEPT).map(|i| (format!(".temper/ways/land-{i:02}.toml"), warning.as_str())).collect::<Vec<_>>();
    let offers = "offer = ['land-00']\nunknown = true\n[defaults]\nquestions = 'up'\n";
    let files = ways
        .iter()
        .map(|(path, text)| (path.as_bytes(), text.as_bytes()))
        .chain([(OFFERS.as_bytes(), offers.as_bytes())])
        .collect::<Vec<_>>();
    let verdict = judge_files(&files, &deployment(), &LANDING_BOUNDS, &[]);
    let kept: Vec<_> =
        [retired(OFFERS, 4)].into_iter().chain(ways.iter().take(KEPT - 1).map(|(path, _)| retired(path, 9))).collect();
    assert_eq!(verdict.warnings.as_ref(), kept);
    assert_eq!(verdict.more, 0);
    assert_eq!(verdict.faults.iter().map(shown).collect::<Vec<_>>(), [".temper/ways.toml:2: unknown key `unknown`"]);
}
