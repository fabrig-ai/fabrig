//! Findings (temper/docs/design/domain/findings.md, 2, 6, 9; domain/areas.md, 3 to 7;
//! temper/docs/design/domain/escalations.md, 4–5).
use crate::{
    Domain, Key, Limits, Request, Stored,
    settings::{AreaOwner, ProjectAreas},
};
use alloc::boxed::Box;
use skein_lib::{List, Map, Queue, Wall};
pub use temper_engine_domain_forge_vocabulary::findings::*;
pub(crate) mod acceptance;
pub use acceptance::GoalAcceptance;
pub(crate) mod backstop;
pub(crate) mod claims;
mod escalating;
pub(crate) mod judging;
mod person;
pub use person::ask_owners;
mod proof;
mod repairing;
pub(crate) mod run_proofs;
mod trials;
pub use proof::{check_triage_proof, check_unclaimed, proof_why_fits};
pub use trials::live_trials;
static NO_FINDINGS: Map<(u32, u32), Finding> = Map::with_capacity(0);

fn return_refusal(row: &Finding, clause: &[u8], argument: &[u8], end: &[u8]) -> FindingRefusal {
    FindingRefusal::Words(crate::tiers::joined(&[
        b"finding ",
        skein_lib::Decimal::of(u64::from(row.project)).as_bytes(),
        b"/",
        skein_lib::Decimal::of(u64::from(row.number)).as_bytes(),
        clause,
        argument,
        end,
    ]))
}

impl Domain {
    pub(crate) fn finding_rows(&self) -> &Map<(u32, u32), Finding> {
        match &self.findings {
            Some(rows) => rows,
            None => &NO_FINDINGS,
        }
    }
    pub(crate) fn finding_rows_mut(&mut self, limits: &Limits) -> &mut Map<(u32, u32), Finding> {
        if self.findings.is_none() {
            self.findings = Some(Box::new(Map::with_capacity(limits.findings())));
        }
        self.findings.as_deref_mut().expect("finding table opened")
    }
    pub(crate) fn keep_finding_row(&mut self, limits: &Limits, row: Finding) {
        let key = (row.project, row.number);
        let due = backstop::key(&row);
        let previous = self.finding_rows_mut(limits).insert(key, row).expect("admitted finding room");
        let previous = match &previous {
            Some(row) => backstop::key(row),
            None => None,
        };
        backstop::replace(self, previous, due);
    }

    fn remove_finding_row(&mut self, project: u32, number: u32) -> Option<Finding> {
        let row = self.findings.as_mut()?.remove(&(project, number))?;
        backstop::replace(self, backstop::key(&row), None);
        Some(row)
    }

    /// The areas used by every finding decision and read (domain/areas.md, 2).
    #[must_use]
    pub fn project_areas(&self, project: u32) -> AreasInForce {
        let revision = match self.temper_in_force(project) {
            crate::InForce::Revision(row) => Some(row),
            crate::InForce::Unread | crate::InForce::Stock(_) => None,
        };
        self.areas_at(project, revision)
    }

    pub(crate) fn areas_at(&self, project: u32, revision: Option<&crate::DotTemperRevision>) -> AreasInForce {
        let stored = self.project_area_owners(project);
        let mut areas = List::with_capacity(16);
        if let Some(revision) = revision
            && let Some(home) = self.home(project)
            && home.provider == revision.home
            && revision.number != 0
            && let Some(commit) = revision.commit
            && let Some(file) = areas_bytes(revision)
            && let Ok(file) = temper_protocol_temper_dir::read_areas(file)
        {
            for area in file.areas {
                let mut owner = None;
                for entry in stored {
                    if entry.name == area.name {
                        owner = Some(entry.owner.clone());
                        break;
                    }
                }
                areas.push(AreaInForce { name: area.name, words: area.words, owner }).expect("judged area count");
            }
            let revision = AreaRevision { number: revision.number, commit };
            return AreasInForce {
                areas: areas.into_boxed(),
                source: Some(AreasSource { home: home.provider, revision }),
            };
        }
        for entry in stored {
            areas
                .push(AreaInForce {
                    name: entry.name.clone(),
                    words: entry.words.clone(),
                    owner: Some(entry.owner.clone()),
                })
                .expect("judged area count");
        }
        AreasInForce { areas: areas.into_boxed(), source: None }
    }

    /// Kind 14 as stored, used for judging edits, not for finding routing.
    #[must_use]
    pub fn project_area_owners(&self, project: u32) -> &[crate::settings::Area] {
        if let Some(crate::settings::SizedValue {
            value: crate::settings::Value::ProjectAreas(ProjectAreas { areas }),
            ..
        }) = self.setting(14, project, 1)
        {
            return areas;
        }
        &[]
    }
    #[must_use]
    pub fn project_triager(&self, project: u32) -> Option<&AreaOwner> {
        if let Some(crate::settings::SizedValue { value: crate::settings::Value::ProjectTriager(triager), .. }) =
            self.setting(15, project, 1)
        {
            return Some(&triager.owner);
        }
        None
    }
    #[must_use]
    pub fn finding(&self, project: u32, number: u32) -> Option<&Finding> {
        self.finding_rows().get(&(project, number))
    }
    pub fn findings(&self, project: u32) -> impl DoubleEndedIterator<Item = (&(u32, u32), &Finding)> {
        self.finding_rows().range((project, 0)..=(project, u32::MAX))
    }
    /// The project of a finding currently routed to this goal or capped by its repair.
    #[must_use]
    pub fn finding_goal_project(&self, goal: u64) -> Option<u32> {
        for (_, finding) in self.finding_rows() {
            if finding.goal == Some(goal)
                || (if let Some(repair) = &finding.repair {
                    repair.goal == goal && repair.until.is_some()
                } else {
                    false
                })
            {
                return Some(finding.project);
            }
        }
        None
    }

    /// Project the finding against the tiers in force (after-landing-runs.md, 1).
    #[must_use]
    pub fn finding_row(&self, finding: &Finding, holder: Holder) -> FindingRow {
        let mut row = finding.row(holder);
        if row.cleared.is_none()
            && let Some(signature) = &finding.signature
            && crate::tiers::filing::filed_by_tier(finding, signature)
            && crate::tiers::setting(self, signature.repository, &signature.source).is_none()
        {
            row.no_longer_run = Some(signature.source.clone());
        }
        row
    }
    /// Count uncleared reds once per finding, whatever its triage state (red-findings.md, 10).
    #[must_use]
    pub fn reds_owed(&self, project: u32, milestone: u64) -> u32 {
        self.reds_owed_by(project, FindingsFilter::Milestone(milestone))
    }

    /// The same count for a goal, using all the landing's blames (red-findings.md, 10).
    #[must_use]
    pub fn goal_reds_owed(&self, project: u32, goal: u64) -> u32 {
        self.reds_owed_by(project, FindingsFilter::Goal(goal))
    }

    fn reds_owed_by(&self, project: u32, filter: FindingsFilter) -> u32 {
        let mut count = 0u32;
        for (_, finding) in self.findings(project) {
            if finding.uncleared_red() && finding.blamed_on(filter) {
                count = count.saturating_add(1);
            }
        }
        count
    }
    /// One open flake per test suffices; count each chosen finding once (landing-regate.md, 2).
    pub(crate) fn gate_flakes(
        &self,
        project: u32,
        repository: skein_forge::api::Repository,
        gate: &[u8],
        tests: &[crate::ReceiptTest],
    ) -> Option<Box<[u32]>> {
        if tests.is_empty() || tests.len() > 64 {
            return None;
        }
        let mut numbers = List::with_capacity(64);
        for test in tests {
            let mut matched = None;
            for (_, row) in self.findings(project) {
                if row.kind != FindingKind::Flake || row.state == FindingState::Dropped {
                    continue;
                }
                let Some(signature) = &row.signature else { continue };
                if signature.repository == repository
                    && (signature.source.as_ref() == gate || signature.source.as_ref() == b"check")
                    && signature.ids.contains(&test.key)
                {
                    matched = Some(row.number);
                    break;
                }
            }
            let number = matched?;
            if !numbers.as_slice().contains(&number) {
                numbers.push(number).expect("one finding per test");
            }
        }
        Some(numbers.into_boxed())
    }
    fn finding_area(&self, project: u32, name: &[u8]) -> Result<(), FindingRefusal> {
        let areas = self.project_areas(project);
        let mut names = List::with_capacity(16);
        for area in areas.areas {
            if area.name.as_ref() == name {
                return Ok(());
            }
            names.push(area.name).expect("bounded areas");
        }
        Err(FindingRefusal::NoArea(names.into_boxed()))
    }
    pub fn prepare_file_finding(
        &self,
        limits: &Limits,
        at: Wall,
        filer: Filer,
        call: FileFinding,
    ) -> Result<FindingWrite, FindingRefusal> {
        if !crate::settings::words_fit(&call.title, 200) {
            return Err(FindingRefusal::Words(b"title".as_slice().into()));
        }
        if !body_fits(&call.body) {
            return Err(FindingRefusal::Words(b"body".as_slice().into()));
        }
        if let Some(area) = &call.area {
            self.finding_area(call.project, area)?;
        }
        let proof = proof::filing(call.kind, call.proof, call.proof_why)?;
        let mut highest = 0_u32;
        let mut count = 0_u32;
        let mut new = 0_u32;
        let mut oldest = None;
        for (_, row) in self.findings(call.project) {
            highest = row.number;
            count = count.saturating_add(1);
            if row.state == FindingState::New {
                new = new.saturating_add(1);
            }
            if row.erasable() {
                match oldest {
                    Some((at, _)) if at <= row.at => {}
                    Some(_) | None => oldest = Some((row.at, row.number)),
                }
            }
        }
        let erase = if count >= limits.findings_per_project {
            let Some((_, number)) = oldest else {
                return Err(FindingRefusal::Full(new));
            };
            Some(number)
        } else {
            None
        };
        if erase.is_none() && self.finding_rows().len() >= limits.findings() {
            return Err(FindingRefusal::Full(new));
        }
        let Some(number) = highest.checked_add(1) else {
            return Err(FindingRefusal::Words(b"finding number exhausted".as_slice().into()));
        };
        Ok(FindingWrite {
            row: Finding {
                project: call.project,
                number,
                kind: call.kind,
                severity: call.severity,
                area: call.area,
                state: FindingState::New,
                title: call.title,
                body: call.body,
                filer,
                at,
                why: None,
                hander: None,
                goal: None,
                reason: None,
                signature: None,
                filed_tests: None,
                proof: Some(proof),
                claims: 0,
                claim: None,
                rate: if call.kind == FindingKind::Flake {
                    Some(FlakeRate { failed: 1, opportunities: 1, frozen: false })
                } else {
                    None
                },
                trials: None,
                ask: None,
                proved: None,
                seen: None,
                blame: None,
                repair: None,
                escalation: None,
                holding: Some(FindingHolding::unassigned(at)),
                cleared: None,
            },
            erase,
        })
    }
    /// Free slots followed by erasable rows, matching `prepare_file_finding`'s admission.
    pub(crate) fn verdict_room(&self, limits: &Limits, project: u32) -> u32 {
        let mut count = 0_u32;
        let mut erasable = 0_u32;
        for (_, finding) in self.findings(project) {
            count = count.saturating_add(1);
            erasable = erasable.saturating_add(u32::from(finding.erasable()));
        }
        let free = limits.findings_per_project.saturating_sub(count);
        let global = limits.findings().saturating_sub(self.finding_rows().len());
        // Replacement is admitted only once the project's own bound is reached.
        if global < free { global } else { free.saturating_add(erasable) }
    }
    /// A landing tier supplies its signature and blame (domain/red-findings.md, 9).
    pub fn prepare_verdict_filing(
        &self,
        limits: &Limits,
        wall: Wall,
        filer: Filer,
        filing: &VerdictFiling,
    ) -> Result<FindingWrite, FindingRefusal> {
        if !filing.signature.fits() {
            return Err(FindingRefusal::Words(b"signature".as_slice().into()));
        }
        let mut write = self.prepare_file_finding(
            limits,
            wall,
            filer,
            FileFinding {
                project: filing.project,
                kind: filing.kind,
                severity: filing.severity,
                area: None,
                title: filing.title.clone(),
                body: filing.body.clone(),
                proof: None,
                proof_why: None,
            },
        )?;
        if filing.kind == FindingKind::Red && !filing.signature.many {
            write.row.filed_tests = u32::try_from(filing.signature.ids.len()).ok();
        }
        write.row.signature = Some(filing.signature.clone());
        write.row.blame.clone_from(&filing.blame);
        if filing.kind == FindingKind::Flake {
            write.row.seen = Some(1);
        }
        Ok(write)
    }
    /// A delivery check counts only an equal, non-dropped flake of this project (findings.md, 4).
    #[expect(clippy::too_many_arguments, reason = "the check report supplies its filing identity and words")]
    pub fn prepare_check_flake(
        &self,
        limits: &Limits,
        at: Wall,
        filer: Filer,
        project: u32,
        signature: FindingSignature,
        title: Box<[u8]>,
        body: Box<[u8]>,
    ) -> Result<CheckFlake, FindingRefusal> {
        if !signature.fits() {
            return Err(FindingRefusal::Words(b"signature".as_slice().into()));
        }
        for (_, row) in self.findings(project) {
            if row.kind == FindingKind::Flake
                && row.state != FindingState::Dropped
                && row.signature.as_ref() == Some(&signature)
            {
                let mut row = row.clone();
                row.seen = Some(row.seen.unwrap_or(0).saturating_add(1));
                if crate::domain::reds::check_flake_key(&row).is_some()
                    && let Some(rate) = &mut row.rate
                {
                    let _counted = rate.count_opportunity(true);
                }
                return Ok(CheckFlake::Counted(FindingWrite { row, erase: None }));
            }
        }
        let mut write = self.prepare_file_finding(
            limits,
            at,
            filer,
            FileFinding {
                project,
                kind: FindingKind::Flake,
                severity: Severity::Low,
                area: None,
                title,
                body,
                proof: None,
                proof_why: None,
            },
        )?;
        write.row.signature = Some(signature);
        write.row.seen = Some(1);
        Ok(CheckFlake::Filed(write))
    }
    pub fn prepare_hand_finding(&self, filer: Filer, call: HandFinding) -> Result<FindingWrite, FindingRefusal> {
        let row = self.finding(call.project, call.number).ok_or(FindingRefusal::NoFinding)?;
        check_unclaimed(row)?;
        if row.state.ended() {
            return Err(FindingRefusal::Ended);
        }
        self.finding_area(call.project, &call.area)?;
        if !crate::settings::words_fit(&call.why, 200) {
            return Err(FindingRefusal::Words(b"why".as_slice().into()));
        }
        let mut row = row.clone();
        row.area = Some(call.area);
        row.why = Some(call.why);
        row.hander = Some(filer);
        row.escalation = None;
        row.state = FindingState::New;
        Ok(FindingWrite { row, erase: None })
    }
    /// Only the routed task can return a finding (temper/docs/design/domain/finding-acceptance.md, 4).
    pub fn prepare_return_finding(&self, task: u64, call: ReturnFinding) -> Result<FindingWrite, FindingRefusal> {
        let row = self.finding(call.project, call.number).ok_or(FindingRefusal::NoFinding)?;
        if row.state != FindingState::Routed {
            return Err(return_refusal(row, b" is not routed to you: it is ", row.state.word(), b""));
        }
        let goal = row.goal.ok_or(FindingRefusal::NoGoal)?;
        if goal != task {
            return Err(return_refusal(
                row,
                b" is routed to task ",
                skein_lib::Decimal::of(goal).as_bytes(),
                b", not to you",
            ));
        }
        if !crate::settings::words_fit(&call.why, 200) {
            return Err(FindingRefusal::Words(b"why".as_slice().into()));
        }
        let mut row = row.clone();
        row.state = FindingState::New;
        row.goal = None;
        row.why = Some(call.why);
        row.hander = Some(Filer::Task(task));
        row.escalation = None;
        if let Some(repair) = &mut row.repair
            && repair.goal == task
        {
            // Release this repair's cap without replacing its last judgement.
            repair.until = None;
            repair.judging = None;
        }
        Ok(FindingWrite { row, erase: None })
    }

    /// Single-finding acts; a repair's batch is admitted by `prepare_repair_findings` and made by the root.
    pub fn prepare_triage_finding(&self, by: Filer, call: TriageFinding) -> Result<FindingWrite, FindingRefusal> {
        let mut row = self.finding(call.project, call.number).ok_or(FindingRefusal::NoFinding)?.clone();
        check_triage_proof(&row, &call.act)?;
        match &call.act {
            Triage::Route(_) | Triage::Backlog | Triage::Drop(_) => {
                // A route settles the holding, but its owner may still change the triage.
                if row.state == FindingState::Dropped {
                    return Err(FindingRefusal::Ended);
                }
            }
            Triage::Repair(_) | Triage::Blame(_) | Triage::Escalate(_) | Triage::Proof(_) => {}
        }
        let mut escalation = None;
        match call.act {
            Triage::Route(goal) => {
                row.state = FindingState::Routed;
                row.goal = Some(goal);
            }
            Triage::Backlog => row.state = FindingState::Backlog,
            Triage::Drop(reason) => {
                if !reason_fits(&reason) {
                    return Err(FindingRefusal::Words(b"reason".as_slice().into()));
                }
                row.state = FindingState::Dropped;
                row.ask = None;
                row.reason = Some(reason);
            }
            Triage::Repair(_) | Triage::Escalate(_) => return Err(FindingRefusal::NoGoal),
            Triage::Proof(act) => {
                proof::change(&mut row, act)?;
                return Ok(FindingWrite { row, erase: None });
            }
            Triage::Blame(act) => {
                let moved = self.moved_blame(&row, by, act)?;
                escalation = self.reconfirmed_escalation(&row, by, &moved);
                row.blame = Some(moved);
            }
        }
        row.escalation = escalation;
        Ok(FindingWrite { row, erase: None })
    }

    /// An answered question survives its maker confirming the attribution.
    fn reconfirmed_escalation(&self, row: &Finding, by: Filer, moved: &FindingBlame) -> Option<u64> {
        let task = row.escalation?;
        let held = self.escalation(task)?;
        if !held.answered || held.by != by || held.project != row.project || !held.findings.contains(&row.number) {
            return None;
        }
        let before = row.blame.as_ref()?;
        let unchanged = match moved.landings.as_ref() {
            [] => before.landings.is_empty(),
            // The escalation confirms the landing and its goal attribution, not added piece provenance.
            [landing] => match confirmed_landing(before, landing.commit) {
                Some(confirmed) => confirmed.goals == landing.goals,
                None => false,
            },
            [_, _, ..] => false,
        };
        unchanged.then_some(task)
    }
    /// A move uses the followed branch and retained log, or the finding's confirmed attribution (domain/red-repairs.md, 3).
    fn moved_blame(&self, row: &Finding, by: Filer, act: BlameAct) -> Result<FindingBlame, FindingRefusal> {
        let address = crate::tiers::joined(&[
            b"finding ",
            skein_lib::Decimal::of(u64::from(row.project)).as_bytes(),
            b"/",
            skein_lib::Decimal::of(u64::from(row.number)).as_bytes(),
        ]);
        if row.kind != FindingKind::Red || row.blame.is_none() {
            return Err(FindingRefusal::Words(crate::tiers::joined(&[
                &address,
                b" has no blame: it is no red filed under landed",
            ])));
        }
        if row.cleared.is_some() {
            return Err(FindingRefusal::Words(crate::tiers::joined(&[&address, b" is cleared"])));
        }
        if !crate::settings::words_fit(&act.why, 200) {
            return Err(FindingRefusal::Words(b"why".as_slice().into()));
        }
        let landings: Box<[BlamedLanding]> = match act.landing {
            None => Box::default(),
            Some(commit) => {
                let signature = row.signature.as_ref().expect("landed finding signature");
                let mut branch = None;
                for tier in crate::tiers::configured_all(self, signature.repository) {
                    if tier.name == signature.source {
                        branch = crate::tiers::followed(self, signature.repository, tier);
                        break;
                    }
                }
                let Some(branch) = branch else {
                    return Err(FindingRefusal::Words(crate::tiers::joined(&[
                        &address,
                        b"'s tier ",
                        &signature.source,
                        b" has no followed branch",
                    ])));
                };
                let mut found = None;
                let mut logged = false;
                if let Some(log) = self.landing_log(signature.repository) {
                    for landing in &log.landings {
                        if landing.commit == commit {
                            logged = true;
                            if landing.branch == branch {
                                found =
                                    Some(blamed_landing(commit, &landing.changes, self.landing.limits.landing_members));
                                break;
                            }
                        }
                    }
                }
                if !logged {
                    found = confirmed_landing(row.blame.as_ref().expect("checked blame"), commit).cloned();
                }
                let Some(landing) = found else {
                    let digits = crate::commit_text(&commit);
                    return Err(FindingRefusal::Words(crate::tiers::joined(&[
                        b"landing ",
                        digits.get(..12).expect("commit digits"),
                        b" is not one the landing log holds on ",
                        &branch,
                    ])));
                };
                Box::new([landing])
            }
        };
        Ok(FindingBlame { strength: BlameStrength::Moved, landings, moved: Some(BlameMove { by, why: act.why }) })
    }
    /// Store the finding's current connector holding, without changing its triage or blame.
    pub fn keep_finding_holding(
        &mut self,
        limits: &Limits,
        project: u32,
        number: u32,
        holding: FindingHolding,
        out: &mut Queue<Request>,
    ) {
        let row = self.finding_rows_mut(limits).get_mut(&(project, number)).expect("holding's finding is kept");
        let previous = backstop::key(row);
        row.holding = Some(holding);
        let due = backstop::key(row);
        let mut subjects = Map::uncapped();
        piece_marks(row, &mut subjects);
        out.push(Request::Save { record: Stored::Finding(row.clone()), release: None, read_afresh: None });
        backstop::replace(self, previous, due);
        mark_findings(project, out);
        mark_blame_subjects(&subjects, out);
    }

    pub fn commit_finding(&mut self, limits: &Limits, write: FindingWrite, out: &mut Queue<Request>) {
        let FindingWrite { mut row, erase } = write;
        acceptance::finding_write(self, row.project, row.number, Some(&row), out);
        if let Some(number) = erase {
            acceptance::finding_write(self, row.project, number, None, out);
        }
        if row.state == FindingState::Claimed || row.cleared.is_some() {
            retire_holding(&mut row, out);
        }
        if row.state != FindingState::New || row.cleared.is_some() {
            row.escalation = None;
        }
        if let Some(previous) = self.finding(row.project, row.number)
            && let Some(task) = previous.escalation
            && row.escalation != Some(task)
        {
            self.remove_escalation_member(task, row.number, out);
        }
        if let Some(number) = erase
            && let Some(previous) = self.finding(row.project, number)
            && let Some(task) = previous.escalation
        {
            self.remove_escalation_member(task, number, out);
        }
        let mut subjects = Map::uncapped();
        let mut part_tasks = Map::uncapped();
        if let Some(previous) = self.finding(row.project, row.number) {
            blame_marks(previous, &mut subjects, &mut part_tasks);
        }

        if let Some(number) = erase
            && let Some(previous) = self.finding(row.project, number)
        {
            blame_marks(previous, &mut subjects, &mut part_tasks);
        }

        blame_marks(&row, &mut subjects, &mut part_tasks);
        if let Some(number) = erase {
            if let Some(mut old) = self.remove_finding_row(row.project, number) {
                retire_holding(&mut old, out);
            }
            out.push(Request::Erase { key: Key::Finding { project: row.project, number } });
        }
        let project = row.project;
        self.keep_finding_row(limits, row.clone());
        out.push(Request::Save { record: Stored::Finding(row), release: None, read_afresh: None });
        mark_findings(project, out);
        mark_blame_subjects(&subjects, out);
        for (task, ()) in &part_tasks {
            out.push(Request::PartMarked { task: *task });
        }
    }
}

fn mark_blame_subjects(subjects: &Map<u64, ()>, out: &mut Queue<Request>) {
    let mut batch = List::with_capacity(crate::MARKED);
    for (subject, ()) in subjects {
        batch.push(*subject).expect("bounded marks batch");
        if batch.len() == crate::MARKED {
            out.push(Request::Marked { tasks: batch.into_boxed() });
            batch = List::with_capacity(crate::MARKED);
        }
    }
    if !batch.is_empty() {
        out.push(Request::Marked { tasks: batch.into_boxed() });
    }
}

fn confirmed_landing(blame: &FindingBlame, commit: skein_forge::api::Commit) -> Option<&BlamedLanding> {
    match blame.strength {
        BlameStrength::Owned | BlameStrength::Moved => {
            let landing = blame.landings.first()?;
            if blame.landings.len() == 1 && landing.commit == commit { Some(landing) } else { None }
        }
        BlameStrength::Suspected | BlameStrength::Unblamed => None,
    }
}

/// Filing and moves retain the landing members and each goal once in member order (domain/red-findings.md, 3 and 10).
#[expect(clippy::manual_map, reason = "retain only the named work piece, not its enclosure")]
pub(crate) fn blamed_landing(
    commit: skein_forge::api::Commit,
    members: &[crate::LoggedChange],
    bound: u32,
) -> BlamedLanding {
    let mut goals = List::with_capacity(bound);
    for member in members {
        let Some(goal) = member.goal else { continue };
        let mut seen = false;
        for kept in &goals {
            let kept: &BlamedGoal = kept;
            seen |= kept.goal == goal;
        }
        if !seen && goals.room() > 0 {
            goals.push(BlamedGoal { goal, milestone: member.milestone, person: member.person }).expect("goal room");
        }
    }
    let mut blamed_members = List::with_capacity(64);
    for member in members.iter().take(64) {
        blamed_members
            .push(BlamedMember {
                change: member.task,
                piece: match &member.work {
                    Some(work) => Some(work.piece.task),
                    None => None,
                },
            })
            .expect("bounded landing members");
    }
    BlamedLanding { commit, goals: goals.into_boxed(), members: blamed_members.into_boxed() }
}
fn piece_marks(row: &Finding, subjects: &mut Map<u64, ()>) {
    let Some(blame) = &row.blame else { return };
    for landing in &blame.landings {
        for member in &landing.members {
            for task in [Some(member.change), member.piece].into_iter().flatten() {
                if let Some(subject) = findings_subject(row.project, FindingsFilter::Piece(task)) {
                    subjects.insert(subject, ()).expect("piece blame subjects");
                }
            }
        }
    }
}

/// Union the old, written and evicted blames; one finding can name a subject more than once.
fn blame_marks(row: &Finding, subjects: &mut Map<u64, ()>, part_tasks: &mut Map<u64, ()>) {
    piece_marks(row, subjects);
    let Some(blame) = &row.blame else { return };
    for landing in &blame.landings {
        for goal in &landing.goals {
            part_tasks.insert(goal.goal, ()).expect("blamed goal");
            if let Some(subject) = findings_subject(row.project, FindingsFilter::Goal(goal.goal)) {
                subjects.insert(subject, ()).expect("blame subjects");
            }
            if let Some(milestone) = goal.milestone {
                part_tasks.insert(milestone, ()).expect("blamed milestone");
                if let Some(subject) = findings_subject(row.project, FindingsFilter::Milestone(milestone)) {
                    subjects.insert(subject, ()).expect("blame subjects");
                }
            }
        }
    }
}

fn retire_holding(row: &mut Finding, out: &mut Queue<Request>) {
    let holding = row.holding.get_or_insert(FindingHolding::unassigned(row.at));
    if let Some((task, generation)) = holding.settle() {
        out.push(Request::SettleFindingHolding { project: row.project, number: row.number, task, generation });
    }
}

pub(crate) fn erase_project(d: &mut Domain, project: u32, out: &mut Queue<Request>) {
    d.erase_project_escalations(project, out);
    let mut numbers = List::with_capacity(d.finding_rows().len());
    for (_, row) in d.findings(project) {
        numbers.push(row.number).expect("bounded findings");
    }
    if numbers.is_empty() {
        return;
    }
    let mut subjects = Map::uncapped();
    for number in numbers.into_boxed() {
        if let Some(mut row) = d.remove_finding_row(project, number) {
            piece_marks(&row, &mut subjects);
            retire_holding(&mut row, out);
        }
        out.push(Request::Erase { key: Key::Finding { project, number } });
    }
    if d.finding_rows().is_empty() {
        d.findings = None;
    }
    mark_findings(project, out);
    mark_blame_subjects(&subjects, out);
}

pub(crate) fn areas_bytes(revision: &crate::DotTemperRevision) -> Option<&[u8]> {
    for file in &revision.files {
        if file.path.as_ref() == temper_protocol_temper_dir::AREAS_TOML {
            return Some(&file.bytes);
        }
    }
    None
}
