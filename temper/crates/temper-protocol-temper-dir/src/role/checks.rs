//! Links and the deployment's budget ceiling (temper/docs/design/protocol/role-file.md, 3–4).
use super::{Faults, RoleFile, read_role_file};
use crate::{CHARTERS, DeploymentCharters, Name, Reading, WAYS_TOML, judge::Report, read_charter_file, stock_ways};
use alloc::boxed::Box;
use skein_lib::{Decimal, bytes};
use temper_engine_domain_forge_vocabulary::settings::Bounds;
use temper_protocol_ways::judgement::{File, offer_names};

pub(crate) enum Offers {
    Unknown,
    Stock,
    Written(Box<[Name]>),
}

impl Offers {
    pub(crate) fn read(tree: &Reading) -> Self {
        if let Some(body) = tree.method_file(WAYS_TOML)
            && let Ok(mut file) = File::open(body, true)
        {
            let names = offer_names(&mut file);
            if !names.is_empty() {
                return Self::Written(names);
            }
        }
        if tree.ways_toml_present() == Some(false) { Self::Stock } else { Self::Unknown }
    }

    fn excludes(&self, name: &Name) -> bool {
        match self {
            Self::Unknown => false, // An unreadable or cut catalogue has its own fault.
            Self::Written(offered) => !offered.contains(name),
            Self::Stock => {
                for way in stock_ways() {
                    if way.name == name.as_ref() {
                        return false;
                    }
                }
                true
            }
        }
    }
}

pub(crate) fn judge(
    tree: &Reading,
    path: &[u8],
    body: &[u8],
    deployment: &DeploymentCharters,
    bounds: &Bounds,
    offers: &Offers,
    report: &mut Report,
) {
    let name = path
        .strip_prefix(b".temper/roles/")
        .expect("a role is under roles/")
        .strip_suffix(b".toml")
        .expect("the listing kept only NAME.toml");
    let faults = match read_role_file(name, body) {
        Ok(role) => {
            let faults = checks(&role, tree, deployment, bounds, offers);
            for warning in role.warnings {
                report.warn(path, warning.line, warning.why);
            }
            faults.finish(path)
        }
        Err(faults) => faults,
    };
    for fault in faults {
        report.add(path, fault.line, fault.why);
    }
}

fn checks(
    role: &RoleFile,
    tree: &Reading,
    deployment: &DeploymentCharters,
    bounds: &Bounds,
    offers: &Offers,
) -> Faults {
    let mut faults = Faults::new();
    let charter = bytes::concat(&[CHARTERS, b"/", &role.charter, b".md"]);
    if crate::way_judgement::missing(tree, CHARTERS, &charter) {
        faults.add(role.lines.charter, bytes::concat(&[b"`charter`: `", &role.charter, b"` has no file: ", &charter]));
    } else if let Some(body) = tree.method_file(&charter)
        && charter_needs_settings(body, deployment, &role.charter)
    {
        faults.add(
            role.lines.charter,
            bytes::concat(&[
                b"`charter`: ",
                &charter,
                b" names no settings, and the deployment has no charter ",
                &role.charter,
                b": write settings = \"standing-role\"",
            ]),
        );
    }
    if let Some(grant) = &role.grant {
        for name in &grant.ways {
            if offers.excludes(name) {
                faults.add(
                    role.lines.ways,
                    bytes::concat(&[b"`ways` names `", name, b"`, which the project doesn't offer"]),
                );
            }
        }
    }
    if role.budget > bounds.role_budget {
        faults.add(
            role.lines.budget,
            bytes::concat(&[
                b"`budget`: ",
                &amount(role.budget),
                b" is past this deployment's forge.role_budget, ",
                &amount(bounds.role_budget),
            ]),
        );
    }
    faults
}

#[expect(clippy::disallowed_methods, reason = "the charter reader takes UTF-8 charter text")]
fn charter_needs_settings(body: &[u8], deployment: &DeploymentCharters, name: &[u8]) -> bool {
    if let Ok(text) = core::str::from_utf8(body)
        && let Ok(file) = read_charter_file(text)
    {
        file.settings.is_none() && !crate::way_judgement::offered(deployment, name)
    } else {
        false // The charter's shape and explicit settings value have their own faults.
    }
}

fn amount(spend: u64) -> Box<[u8]> {
    let whole = Decimal::of(spend.checked_div(100).expect("nonzero spend unit divisor"));
    let fraction = spend.checked_rem(100).expect("nonzero spend unit divisor");
    if fraction == 0 {
        return bytes::copy_of(whole.as_bytes());
    }
    let digits = Decimal::of(100_u64.saturating_add(fraction));
    let (_, hundredths) = digits.as_bytes().split_first().expect("three digits, including a leading one");
    bytes::concat(&[whole.as_bytes(), b".", hundredths])
}
