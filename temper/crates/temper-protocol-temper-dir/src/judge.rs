//! Ordering and wording the tree's faults (temper/docs/design/protocol/temper-dir.md, 8).
use crate::reading::{Format, Held, Kept, Reading};
use crate::{
    AREAS_TOML, CI_TOML, DeploymentCharters, Fault, Home, LANDING_TOML, METHOD, READER, ROLES, ROOT, Verdict, charter,
    landing_file_checks, read_areas, read_ci, read_landing_file, role, way_judgement,
};
use alloc::boxed::Box;
use skein_lib::{Set, bytes};
use temper_engine_domain_forge_vocabulary::settings::Bounds;
use temper_protocol_hooks as hooks;
pub(crate) use temper_protocol_ways::judgement::Report;

/// Judge a retained revision as regular files in the project's home, with no hooks.
/// Way faults derived from the project's floor enter at their file as in a forge read.
#[must_use]
pub fn judge_files(
    files: &[(&[u8], &[u8])],
    deployment: &DeploymentCharters,
    bounds: &Bounds,
    way_faults: &[Fault],
) -> Verdict {
    let reading = Reading::from_files(files);
    reading.judge_with_way_faults(Home::Here, deployment, bounds, way_faults, Some(&reading))
}

/// Judge a candidate tree against the reading it is laid on, also noting fault paths past the report cap.
#[must_use]
pub fn judge_files_with_omissions(
    files: &[(&[u8], &[u8])],
    deployment: &DeploymentCharters,
    bounds: &Bounds,
    way_faults: &[Fault],
    laid_on: &[(&[u8], &[u8])],
) -> (Verdict, Set<Box<[u8]>>) {
    let reading = Reading::from_files(files);
    let below = Reading::from_files(laid_on);
    reading.judge_with_omissions(Home::Here, deployment, bounds, way_faults, reading.ci_format_faults(), Some(&below))
}

impl Reading {
    /// Judge the completed reading, including a reading stopped at a bound.
    /// A way's line bound and person-start offer rule are held unless its file reads byte for byte in `laid_on`.
    #[must_use]
    pub fn judge(
        &self,
        home: Home,
        deployment: &DeploymentCharters,
        bounds: &Bounds,
        laid_on: Option<&Reading>,
    ) -> Verdict {
        self.judge_with_way_faults(home, deployment, bounds, &[], laid_on)
    }

    /// Keep any caller-supplied faults just after their way's file, in the same report bound.
    #[must_use]
    pub fn judge_with_way_faults(
        &self,
        home: Home,
        deployment: &DeploymentCharters,
        bounds: &Bounds,
        faults: &[Fault],
        laid_on: Option<&Reading>,
    ) -> Verdict {
        self.judge_with_ci_faults(home, deployment, bounds, faults, self.ci_format_faults(), laid_on)
    }

    /// Format faults for a whole CI file that did not parse.
    #[must_use]
    pub fn ci_format_faults(&self) -> Box<[Fault]> {
        let ci = if self.ci_tree.is_none() { self.ci() } else { None };
        match ci {
            Some(bytes) => read_ci(bytes).err().unwrap_or_default(),
            None => Box::default(),
        }
    }

    /// Judge with CI faults already gathered by the caller: either the file's
    /// form faults or, when it reads, the faults of the forge's checks.
    #[must_use]
    pub fn judge_with_ci_faults(
        &self,
        home: Home,
        deployment: &DeploymentCharters,
        bounds: &Bounds,
        faults: &[Fault],
        ci_faults: Box<[Fault]>,
        laid_on: Option<&Reading>,
    ) -> Verdict {
        self.judge_report(home, deployment, bounds, faults, ci_faults, laid_on, Report::bounded()).0
    }

    /// Give the same verdict, also naming the paths of faults beyond its first sixteen.
    #[must_use]
    pub fn judge_with_omissions(
        &self,
        home: Home,
        deployment: &DeploymentCharters,
        bounds: &Bounds,
        faults: &[Fault],
        ci_faults: Box<[Fault]>,
        laid_on: Option<&Reading>,
    ) -> (Verdict, Set<Box<[u8]>>) {
        let (verdict, omitted) =
            self.judge_report(home, deployment, bounds, faults, ci_faults, laid_on, Report::tracking_omissions());
        (verdict, omitted.expect("this report tracks omitted fault paths"))
    }

    #[expect(clippy::too_many_arguments, reason = "the tree report takes the same evidence for either fault collector")]
    fn judge_report(
        &self,
        home: Home,
        deployment: &DeploymentCharters,
        bounds: &Bounds,
        faults: &[Fault],
        ci_faults: Box<[Fault]>,
        laid_on: Option<&Reading>,
        mut report: Report,
    ) -> (Verdict, Option<Set<Box<[u8]>>>) {
        let mut ci_faults = ci_faults.into_iter();
        if self.root_cut {
            report.add(ROOT, 0, cut_words());
        }
        let mut charters = 0_u32;
        for (path, entry) in &self.entries {
            match entry {
                Kept::File { held: Held::Missing, .. } => {}
                Kept::File { kind: Format::Charter, .. } => charters = charters.saturating_add(1),
                Kept::Fault(why) => report.add(path, 0, why.clone()),
                Kept::Directory { cut: true, .. } => report.add(path, 0, cut_words()),
                Kept::Directory { cut: false, .. } | Kept::File { .. } => {}
            }
        }
        if self.exceeded() {
            report.add(b".temper/", 0, bytes::copy_of(b"past what temper reads: 64 files"));
        }
        // In byte order `.temper/ways.toml` precedes `.temper/ways/`; without it the stock offers `land`.
        let mut missing_landing = false;
        let role_ways =
            if self.has_entry(ROLES) { role::checks::Offers::read(self) } else { role::checks::Offers::Unknown };
        for (path, entry) in &self.entries {
            match entry {
                Kept::File { held: Held::Cut(_), .. } => report.add(path, 0, cut_words()),
                Kept::File { kind, held: Held::Bytes(body) } => match kind {
                    Format::Offers => missing_landing = way_judgement::check_ways(self, body, deployment, &mut report),
                    Format::Way => {
                        way_judgement::check_way(self, path, body, deployment, &mut report, laid_on, missing_landing);
                        for fault in faults {
                            if fault.path.as_ref() == path.as_ref() {
                                report.add(path, fault.line, fault.why.clone());
                            }
                        }
                    }
                    Format::Charter => charter::check(path, body, deployment, &mut report),
                    Format::Hooks => hooks_config(path, body, &mut report),
                    Format::Areas => {
                        if let Err(faults) = read_areas(body) {
                            for fault in faults {
                                report.add(path, fault.line, fault.why);
                            }
                        }
                    }
                    Format::Landing => {
                        let faults = match read_landing_file(body) {
                            Ok(file) => landing_file_checks(&file, bounds),
                            Err(faults) => faults,
                        };
                        for fault in faults {
                            report.add(path, fault.line, fault.why);
                        }
                    }
                    Format::Role => role::checks::judge(self, path, body, deployment, bounds, &role_ways, &mut report),
                    Format::Ci => {
                        for fault in &mut ci_faults {
                            report.add(path, fault.line, fault.why);
                        }
                        if let Some(tree) = &self.ci_tree {
                            tree.check(&mut report);
                        }
                    }
                },
                Kept::File { held: Held::Pending | Held::OverBudget | Held::Missing, .. }
                | Kept::Directory { .. }
                | Kept::Fault(_) => {}
            }
        }
        charter::check_count(charters, deployment, &mut report);
        for path in METHOD {
            if self.has_entry(path)
                && let Some(why) = home_words(&home, path)
            {
                report.add(path, 0, why);
            }
        }
        let omitted = report.take_omissions();
        let warnings = report.take_warnings();
        let (faults, more) = report.into_parts();
        (Verdict { method: self.has_method(), ci: self.has_entry(CI_TOML), faults, more, warnings }, omitted)
    }
}

pub(crate) fn cut_words() -> Box<[u8]> {
    bytes::copy_of(b"past what temper reads, 65,536 bytes")
}

fn home_words(home: &Home, path: &[u8]) -> Option<Box<[u8]>> {
    let name: &[u8] = match home {
        Home::Here => return None,
        Home::Elsewhere { name } => name,
        Home::None => b"and it has none",
    };
    let subject: &[u8] = match path {
        LANDING_TOML => b"landing lives",
        AREAS_TOML => b"areas live",
        ROLES => b"roles live",
        _ => b"ways live",
    };
    Some(bytes::concat(&[b"a project's ", subject, b" in its home repository, ", name]))
}

fn hooks_config(path: &[u8], body: &[u8], report: &mut Report) {
    if let Err(fault) = hooks::times(body) {
        report.add(path, fault.line(), fault.why(READER));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharterRoom, stock_ways};
    use alloc::boxed::Box;

    #[test]
    fn stock_mode_links_agents_to_deployment_charters() {
        let deployment = DeploymentCharters {
            reviewer: None,
            offered: Box::new([
                CharterRoom {
                    name: b"implementer".as_slice().into(),
                    bytes: Some(512),
                    parts: 2,
                    wakes: crate::WakeRoom::UNBOUNDED,
                },
                CharterRoom {
                    name: b"reviewer".as_slice().into(),
                    bytes: Some(512),
                    parts: 2,
                    wakes: crate::WakeRoom::UNBOUNDED,
                },
                CharterRoom {
                    name: b"goal".as_slice().into(),
                    bytes: Some(512),
                    parts: 2,
                    wakes: crate::WakeRoom::UNBOUNDED,
                },
                CharterRoom {
                    name: b"chat".as_slice().into(),
                    bytes: Some(512),
                    parts: 2,
                    wakes: crate::WakeRoom::UNBOUNDED,
                },
            ]),
            limit: 32,
        };
        for stock in stock_ways() {
            let mut report = Report::bounded();
            let mut file = temper_protocol_ways::judgement::File::open(stock.text, true).expect("stock way reads");
            way_judgement::judge_way(&mut file, stock.name, None, &deployment, true, false);
            file.report(&temper_protocol_ways::judgement::way_path(stock.name), &mut report);
            let (faults, more) = report.into_parts();
            assert_eq!(faults.as_ref(), [], "{:?}", stock.name);
            assert_eq!(more, 0);
        }
    }
}
