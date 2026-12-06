//! Claims on a change's row (temper/docs/design/domain/finding-proofs.md, 3, 4 and 6).
use crate::{ChangeClaim, ChangeRow, ClaimTest, Domain, EFFECT_ACCOUNT_BYTES, FindingProof, Request, Stored};
use alloc::boxed::Box;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Buffer, Decimal, List, Map, Queue, Set, bytes, usize_of};
use temper_engine_domain_forge_tiers::Format;
use temper_protocol_member_message::{ClaimLineRead, claim_line, valid_test_id};

const CLAIMS: u32 = 8;
const PREFIX: &[u8] = b"the change's claims: ";

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct AdmitClaims {
    pub lines: Box<[ClaimLine]>,
    pub reverts: Box<[Commit]>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct ClaimLine {
    pub finding: u32,
    pub test: Option<Box<[u8]>>,
}

#[derive(Debug)]
pub struct CheckedClaims {
    task: u64,
    claims: Box<[ChangeClaim]>,
    reverts: Box<[Commit]>,
}

struct Lines {
    fixes: Set<u32>,
    tests: Map<u32, Tests>,
    test_bytes: usize,
}

#[derive(Debug)]
struct Tests {
    first: ClaimTest,
    other: Option<ClaimTest>,
}

impl Lines {
    fn body(&mut self, repository: Repository, body: &[u8]) {
        let mut start = 0;
        for (end, byte) in body.iter().chain(b"\n").enumerate() {
            if *byte != b'\n' {
                continue;
            }
            let line = body.get(start..end).expect("body line between separators");
            start = end.checked_add(1).expect("line offset after LF");
            match claim_line(line) {
                Some(ClaimLineRead::Fixes(finding)) => {
                    // Registration keeps the first eight; an admission counts all of them.
                    if self.fixes.len() < self.fixes.capacity() {
                        self.fixes.insert(finding).expect("body claim room checked");
                    }
                }
                Some(ClaimLineRead::Test { finding, test }) => self.test(finding, repository, test),
                Some(ClaimLineRead::Reverts(_)) | None => {}
            }
        }
    }

    fn test(&mut self, finding: u32, repository: Repository, id: Box<[u8]>) {
        if id.len() > self.test_bytes {
            return;
        }
        let test = ClaimTest { repository, id };
        if let Some(tests) = self.tests.get_mut(&finding) {
            if tests.first != test && tests.other.is_none() {
                tests.other = Some(test);
            }
            return;
        }
        self.tests.insert(finding, Tests { first: test, other: None }).expect("at most one entry per line");
    }

    fn rows(&mut self, domain: &Domain, project: u32) -> Box<[ChangeClaim]> {
        let mut claims = List::with_capacity(CLAIMS);
        for finding in &self.fixes {
            let test = if needs_test(domain, project, *finding) {
                match self.tests.remove(finding) {
                    Some(tests) => Some(tests.first),
                    None => None,
                }
            } else {
                None
            };
            claims.push(ChangeClaim { finding: *finding, test }).expect("claim count checked");
        }
        claims.into_boxed()
    }
}

impl Domain {
    /// A registration is not a checked delivery. Keep its first eight distinct body claims.
    #[must_use]
    pub fn body_claims(&self, project: u32, repository: Repository, body: &[u8]) -> Box<[ChangeClaim]> {
        let mut lines = Lines {
            fixes: Set::with_capacity(CLAIMS),
            tests: Map::uncapped(),
            test_bytes: usize_of(self.landing.limits.tiers.test_id_bytes),
        };
        lines.body(repository, body);
        lines.rows(self, project)
    }

    /// Check all six rules in order, even when a lower-priority error names a lower finding.
    pub fn check_change_claims(
        &self,
        project: u32,
        change: &ChangeRow,
        repository: Repository,
        sent: AdmitClaims,
    ) -> Result<CheckedClaims, Box<[u8]>> {
        let mut lines = Lines {
            fixes: Set::with_capacity(
                u32::try_from(change.body.len().saturating_add(sent.lines.len())).expect("bounded body and sent lines"),
            ),
            tests: Map::uncapped(),
            test_bytes: usize_of(self.landing.limits.tiers.test_id_bytes),
        };
        lines.body(change.repository, &change.body);
        let AdmitClaims { lines: sent, reverts } = sent;
        for ClaimLine { finding, test } in sent {
            match test {
                Some(test) => {
                    if valid_test_id(&test) {
                        lines.test(finding, repository, test);
                    }
                }
                None => {
                    lines.fixes.insert(finding).expect("one finding per line");
                }
            }
        }
        lines.judge(self, project)?;
        Ok(CheckedClaims { task: change.task, claims: lines.rows(self, project), reverts })
    }

    /// Keep a checked replacement in the same decision that admits the push.
    pub fn keep_change_claims(&mut self, checked: CheckedClaims, out: &mut Queue<Request>) {
        let CheckedClaims { task, claims, reverts } = checked;
        let row = self.changes.get_mut(&task).expect("admission retains the checked change");
        if row.claims == claims && row.reverts == reverts {
            return;
        }
        let cold = self.change_cold.get_mut(&task).expect("a registered change has its cold part");
        row.claims.clone_from(&claims);
        row.reverts.clone_from(&reverts);
        cold.claims = claims;
        cold.reverts = reverts;
        out.push(Request::Save {
            record: Stored::ChangeCold(Box::new(cold.clone())),
            read_afresh: None,
            release: None,
        });
    }
}

impl Lines {
    fn judge(&self, domain: &Domain, project: u32) -> Result<(), Box<[u8]>> {
        for (finding, _) in &self.tests {
            if !self.fixes.contains(finding) {
                let number = Decimal::of(u64::from(*finding));
                return Err(refusal(&[
                    b"Finding-test names finding ",
                    number.as_bytes(),
                    b", which no Fixes-finding line claims",
                ]));
            }
        }
        if self.fixes.len() > CLAIMS {
            return Err(too_many(&self.fixes));
        }
        for finding in &self.fixes {
            if domain.finding(project, *finding).is_none() {
                return Err(finding_refusal(project, *finding, &[b" does not exist"]));
            }
        }
        for (finding, tests) in &self.tests {
            if let Some(other) = &tests.other {
                return Err(finding_refusal(
                    project,
                    *finding,
                    &[b" is named with two tests: ", &tests.first.id, b" and ", &other.id],
                ));
            }
        }
        for finding in &self.fixes {
            if needs_test(domain, project, *finding) && self.tests.get(finding).is_none() {
                let number = Decimal::of(u64::from(*finding));
                return Err(finding_refusal(
                    project,
                    *finding,
                    &[b" is proved by a test: name it in a line Finding-test: ", number.as_bytes(), b" TEST"],
                ));
            }
        }
        for (finding, tests) in &self.tests {
            let repository = tests.first.repository;
            if !enumerates(domain, project, repository) {
                let repo = domain.repository(repository).expect("the test names an adopted repository");
                return Err(finding_refusal(
                    project,
                    *finding,
                    &[b"'s test: no gate or tier of ", &repo.owner, b"/", &repo.name, b" lists the tests it runs"],
                ));
            }
        }
        Ok(())
    }
}

fn needs_test(domain: &Domain, project: u32, number: u32) -> bool {
    match domain.finding(project, number) {
        Some(finding) => finding.proof() == FindingProof::Test,
        None => false,
    }
}

fn enumerates(domain: &Domain, project: u32, repository: Repository) -> bool {
    let Some(checks) = domain.repository_gates(project, repository) else { return false };
    for gate in &checks.gates {
        if let Some(report) = &gate.report
            && report.format == Format::Junit
        {
            return true;
        }
    }
    for tier in &checks.tiers {
        if tier.format == Format::Junit {
            return true;
        }
    }
    false
}

fn finding_refusal(project: u32, finding: u32, rest: &[&[u8]]) -> Box<[u8]> {
    let project = Decimal::of(u64::from(project));
    let finding = Decimal::of(u64::from(finding));
    let name = bytes::concat(&[b"finding ", project.as_bytes(), b"/", finding.as_bytes()]);
    let rest = bytes::concat(rest);
    refusal(&[&name, &rest])
}

fn refusal(words: &[&[u8]]) -> Box<[u8]> {
    let words = bytes::concat(words);
    let words = bytes::concat(&[PREFIX, &words]);
    crate::text::fit(&words, usize_of(EFFECT_ACCOUNT_BYTES), b"...")
}

fn too_many(fixes: &Set<u32>) -> Box<[u8]> {
    let count = Decimal::of(u64::from(fixes.len()));
    let mut out = Buffer::with_capacity(EFFECT_ACCOUNT_BYTES);
    out.put(PREFIX).expect("claim refusal prefix fits");
    out.put(b"a change claims at most 8 findings; this one claims ").expect("claim refusal fits");
    out.put(count.as_bytes()).expect("claim count fits");
    let mut separator = b": ";
    for number in fixes {
        let digits = Decimal::of(u64::from(*number));
        if usize_of(out.room()) < separator.len().saturating_add(digits.as_bytes().len()) {
            break;
        }
        out.put(separator).expect("room for separator checked");
        out.put(digits.as_bytes()).expect("room for finding checked");
        separator = b", ";
    }
    out.to_boxed()
}
