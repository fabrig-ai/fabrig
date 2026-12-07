//! Finding answers in the tool's words (domain/agent/tools.md; client/ctl/tools.md).
use crate::{Problem, answers::Text};
use alloc::boxed::Box;
use skein_lib::{List, Writer, bytes};
use smith_domain_run::HostAnswer;
use temper_engine_domain::FindingToolAnswer;
use temper_engine_domain_forge::{
    self as f,
    findings::{DeferUntil, HoldingState},
    settings::AreaOwner,
};

pub(crate) fn render(answer: &FindingToolAnswer, cap: usize) -> HostAnswer {
    if let FindingToolAnswer::List(doc) = answer {
        return list(doc, cap);
    }
    let mut text = Text::new();
    let result = match answer {
        FindingToolAnswer::Write(reply) => write(&mut text, reply),
        FindingToolAnswer::Show { project, number, finding } => shown(&mut text, *project, *number, finding.as_deref()),
        FindingToolAnswer::List(_) => unreachable!("list uses whole rows"),
    };
    let result = match result {
        Ok(error) => text.finish(error),
        Err(why) => Err(why),
    };
    match result {
        Ok(answer) if answer.text().len() <= cap => answer,
        Ok(answer) if answer.error() => clipped(answer.text(), cap, true),
        Ok(_) | Err(_) => clipped(b"Finding answer exceeds the host answer limit; use finding list.", cap, true),
    }
}
fn shown(text: &mut Text, project: u32, number: u32, finding: Option<&f::FindingAnswer>) -> Result<bool, Problem> {
    match finding {
        Some(finding) => {
            show(text, project, finding)?;
            Ok(false)
        }
        None => {
            text.add(b"no finding ")?;
            identity(text, project, number)?;
            Ok(true)
        }
    }
}
fn clipped(text: &[u8], cap: usize, error: bool) -> HostAnswer {
    let mut end = text.len().min(cap);
    while end > 0
        && (match text.get(end) {
            Some(byte) => byte & 0xc0 == 0x80,
            None => false,
        })
    {
        end = end.saturating_sub(1);
    }
    HostAnswer::new(bytes::copy_of(text.get(..end).expect("bounded text prefix")), error)
        .expect("bounded finding answer")
}
fn identity(text: &mut Text, project: u32, number: u32) -> Result<(), Problem> {
    text.number(u64::from(project))?;
    text.add(b"/")?;
    text.number(u64::from(number))
}
fn holder(text: &mut Text, holder: f::Holder) -> Result<(), Problem> {
    let (kind, number): (&[u8], u64) = match holder {
        f::Holder::Task(n) => (b"task ", n),
        f::Holder::Party(n) => (b"party ", n),
        f::Holder::Role(n) => (b"role ", u64::from(n)),
    };
    text.add(kind)?;
    text.number(number)
}
pub(crate) fn owner(text: &mut Text, owner: Option<&AreaOwner>) -> Result<(), Problem> {
    match owner {
        Some(AreaOwner::Task(n)) => holder(text, f::Holder::Task(*n)),
        Some(AreaOwner::Party(n)) => holder(text, f::Holder::Party(*n)),
        Some(AreaOwner::Role(n)) => holder(text, f::Holder::Role(*n)),
        Some(AreaOwner::Charter(n)) => {
            text.add(b"charter ")?;
            text.number(u64::from(*n))
        }
        Some(AreaOwner::CharterNamed(name)) => {
            text.add(b"charter ")?;
            text.add(name)
        }
        None => text.add(b"-"),
    }
}
fn write(text: &mut Text, reply: &f::FindingReply) -> Result<bool, Problem> {
    let done = match &reply.result {
        Ok(done) => done,
        Err(why) => {
            text.literal(&why.words(reply.project, reply.number, reply.area.as_deref().unwrap_or(b"")))?;
            return Ok(true);
        }
    };
    match done {
        f::FindingDone::Filed(held) => {
            text.add(b"Filed finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b"; it is ")?;
            holder(text, *held)?;
            text.add(b"'s.")?;
        }
        f::FindingDone::Handed(held) => {
            text.add(b"Handed finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b" to area ")?;
            text.literal(reply.area.as_deref().unwrap_or(b"-"))?;
            text.add(b"; it is ")?;
            holder(text, *held)?;
            text.add(b"'s.")?;
        }
        f::FindingDone::Returned(held) => {
            text.add(b"Returned finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b"; it is ")?;
            holder(text, *held)?;
            text.add(b"'s.")?;
        }
        f::FindingDone::Routed(goal) => {
            text.add(b"Routed finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b" to task ")?;
            text.number(*goal)?;
            text.add(b".")?;
        }
        f::FindingDone::Backlog => {
            text.add(b"Finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b" is in the backlog.")?;
        }
        f::FindingDone::Dropped => {
            text.add(b"Dropped finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b".")?;
        }
        f::FindingDone::Repaired(goal) | f::FindingDone::Escalated(goal) => {
            let repaired = if let f::FindingDone::Repaired(_) = done {
                text.add(b"Repair started for findings ")?;
                true
            } else {
                text.add(b"Escalation ")?;
                text.number(*goal)?;
                text.add(b" made for findings ")?;
                false
            };
            identity(text, reply.project, reply.number)?;
            for &number in &reply.more {
                text.add(b", ")?;
                identity(text, reply.project, number)?;
            }
            if repaired {
                text.add(b": task ")?;
                text.number(*goal)?;
            }
            text.add(b".")?;
        }
        f::FindingDone::Deferred { until, words } => {
            text.add(b"Deferred finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b" until ")?;
            match until {
                DeferUntil::Answer { question } => {
                    text.add(b"the answer to question ")?;
                    text.number(*question)?;
                }
                DeferUntil::Task { task } => {
                    text.add(b"task ")?;
                    text.number(*task)?;
                    text.add(b" ends")?;
                }
                DeferUntil::At { at } => {
                    text.add(b"Unix-epoch ns ")?;
                    text.number(at.as_nanos())?;
                }
            }
            text.add(b": ")?;
            text.literal(words)?;
            text.add(b".")?;
        }
        f::FindingDone::ProofChanged => {
            text.add(b"Changed finding ")?;
            identity(text, reply.project, reply.number)?;
            text.add(b"'s proof.")?;
        }
        f::FindingDone::Blamed => blamed(text, reply)?,
    }
    Ok(false)
}
fn blamed(text: &mut Text, reply: &f::FindingReply) -> Result<(), Problem> {
    text.add(b"Moved finding ")?;
    identity(text, reply.project, reply.number)?;
    text.add(b"'s blame to ")?;
    match reply.landing {
        Some(commit) => {
            text.add(b"landing ")?;
            text.add(f::commit_text(&commit).get(..12).expect("commit digits"))?;
        }
        None => text.add(b"no landing")?,
    }
    text.add(b".")
}
fn row(text: &mut Text, project: u32, row: &f::FindingRow, list: bool) -> Result<(), Problem> {
    identity(text, project, row.number)?;
    text.add(b" ")?;
    text.add(row.state.word())?;
    text.add(b" ")?;
    text.add(match row.kind {
        f::FindingKind::Qa => b"qa",
        f::FindingKind::Flake => b"flake",
        f::FindingKind::Red => b"red",
        f::FindingKind::Review => b"review",
        f::FindingKind::Feedback => b"feedback",
    })?;
    text.add(b" ")?;
    text.add(match row.severity {
        f::Severity::Low => b"low",
        f::Severity::Medium => b"medium",
        f::Severity::High => b"high",
    })?;
    text.add(b" ")?;
    text.literal(row.area.as_deref().unwrap_or(b"-"))?;
    text.add(b" ")?;
    holder(text, row.holder)?;
    if list {
        text.add(b" ")?;
        match &row.delivery {
            None => text.add(b"-")?,
            Some(f::Delivery::Unknown) => text.add(b"delivery unknown")?,
            Some(f::Delivery::Held(f::HoldingView { state, .. })) => delivery_state(text, state)?,
        }
    }
    text.add(b": ")?;
    text.literal(&row.title)
}
fn delivery_state(text: &mut Text, state: &HoldingState) -> Result<(), Problem> {
    match state {
        HoldingState::Delivered => text.add(b"unheard"),
        HoldingState::Blocked => text.add(b"blocked"),
        HoldingState::Heard { .. } => text.add(b"owed"),
        HoldingState::Settled => text.add(b"settled"),
        HoldingState::Deferred { until, .. } => {
            text.add(b"deferred until ")?;
            match *until {
                DeferUntil::Answer { question } => {
                    text.add(b"the answer to question ")?;
                    text.number(question)
                }
                DeferUntil::Task { task } => {
                    text.add(b"task ")?;
                    text.number(task)?;
                    text.add(b" ends")
                }
                DeferUntil::At { at } => {
                    text.add(b"Unix-epoch ns ")?;
                    text.number(at.as_nanos())
                }
            }
        }
    }
}
fn holding(text: &mut Text, delivery: &f::Delivery) -> Result<(), Problem> {
    text.add(b"\nholding: ")?;
    let f::Delivery::Held(f::HoldingView { task, generation, since, state, raised }) = delivery else {
        return text.add(b"delivery unknown");
    };
    holder(text, f::Holder::Task(*task))?;
    text.add(b", generation ")?;
    text.number(*generation)?;
    text.add(b", ")?;
    delivery_state(text, state)?;
    match state {
        HoldingState::Delivered | HoldingState::Blocked => {
            text.add(b" since ")?;
            text.number(since.as_nanos())?;
            if *raised {
                text.add(b", raised to the project's owners")?;
            }
        }
        HoldingState::Heard { attempt, at } => {
            text.add(b": heard by attempt ")?;
            text.number(u64::from(*attempt))?;
            text.add(b" at ")?;
            text.number(at.as_nanos())?;
        }
        HoldingState::Deferred { words, .. } => {
            text.add(b", because ")?;
            text.literal(words)?;
        }
        HoldingState::Settled => {}
    }
    Ok(())
}
fn tier_no_longer_run(text: &mut Text, tier: &[u8]) -> Result<(), Problem> {
    text.add(b"tier ")?;
    text.literal(tier)?;
    text.add(b", no longer run")
}
fn current_blame(text: &mut Text, blame: &f::FindingBlame) -> Result<(), Problem> {
    text.add(b"\nblame: ")?;
    text.add(match blame.strength {
        f::BlameStrength::Owned => b"owned",
        f::BlameStrength::Suspected => b"suspected",
        f::BlameStrength::Unblamed => b"none",
        f::BlameStrength::Moved => b"moved",
    })?;
    if blame.landings.len() > 1 {
        text.add(b", ")?;
        text.number(skein_lib::len_u64(blame.landings.len()))?;
        text.add(b" landings")?;
    } else if let Some(landing) = blame.landings.first() {
        text.add(b", landing ")?;
        text.add(&f::commit_text(&landing.commit))?;
        let mut separator = b": goal ".as_slice();
        for goal in &landing.goals {
            text.add(separator)?;
            text.number(goal.goal)?;
            separator = b", goal ";
        }
        if landing.goals.is_empty() {
            text.add(b": no goal")?;
        }
    } else if blame.strength == f::BlameStrength::Moved {
        text.add(b", no landing")?;
    }
    Ok(())
}

fn show_claim(text: &mut Text, claim: &f::findings::FindingClaimRow) -> Result<(), Problem> {
    text.add(b"\nclaim: #")?;
    text.number(u64::from(claim.number))?;
    text.add(b" by change ")?;
    text.number(claim.change)?;
    match claim.pull {
        Some(pull) => {
            text.add(b", pull request #")?;
            text.number(pull)?;
        }
        None => text.add(b", no pull request")?,
    }
    if let Some(at) = claim.integrated {
        text.add(b", integrated at ")?;
        text.number(at.as_nanos())?;
    }
    if let Some(test) = &claim.test {
        text.add(b"\ntest: ")?;
        text.literal(test)?;
    }
    Ok(())
}

fn show(text: &mut Text, project: u32, finding: &f::FindingAnswer) -> Result<(), Problem> {
    row(text, project, &finding.row, false)?;
    text.add(b"\nproof: ")?;
    text.add(finding.row.proof.word())?;
    if let Some(why) = &finding.row.proof_why {
        text.add(b", because ")?;
        text.literal(why)?;
    }
    if let Some(claim) = &finding.row.claim {
        show_claim(text, claim)?;
    }
    if let Some(proved) = &finding.row.proved {
        match &proved.evidence {
            f::ProofEvidence::Run(run) => {
                text.add(b"\nproved: by ")?;
                text.literal(&run.source)?;
                text.add(b" run ")?;
                text.number(run.run)?;
                text.add(b", test ")?;
                text.literal(&run.test)?;
                text.add(b", at ")?;
                crate::red::date(text, proved.at.as_nanos())?;
            }
            f::ProofEvidence::Trials(_) | f::ProofEvidence::Person(_) => {}
        }
    }
    text.add(b"\nfiler: ")?;
    holder(
        text,
        match finding.filer {
            f::Filer::Task(n) => f::Holder::Task(n),
            f::Filer::Party(n) => f::Holder::Party(n),
        },
    )?;
    if let Some(delivery) = &finding.row.delivery {
        holding(text, delivery)?;
    }
    text.add(b"\nat: ")?;
    text.number(finding.row.at.as_nanos())?;
    if let Some(why) = &finding.row.why {
        text.add(b"\nwhy: ")?;
        text.literal(why)?;
    }
    if let Some(goal) = finding.row.goal {
        text.add(b"\ngoal: task ")?;
        text.number(goal)?;
    }
    if let Some(reason) = &finding.row.reason {
        text.add(b"\nreason: ")?;
        text.literal(reason)?;
    }
    if let Some(tier) = &finding.row.no_longer_run {
        text.add(b"\n")?;
        tier_no_longer_run(text, tier)?;
    }
    if let Some(blame) = &finding.blame {
        current_blame(text, blame)?;
    }
    text.add(b"\n\n")?;
    text.literal(&finding.body)?;
    if !finding.outlook.is_empty() {
        text.add(b"\n\n")?;
        text.literal(&finding.outlook)?;
    }
    Ok(())
}
fn list_lines(doc: &f::Findings) -> Result<List<Box<[u8]>>, Problem> {
    let mut lines = List::uncapped();
    if let Some(revision) = doc.areas_from {
        let mut text = Text::new();
        let commit = f::commit_text(&revision.commit);
        text.add(b"areas from .temper/areas.toml at ")?;
        text.add(commit.get(..12).expect("commit digits"))?;
        lines.push(text.finish(false)?.into_parts().0).expect("one areas source");
    }
    for area in &doc.areas {
        let mut text = Text::new();
        text.literal(&area.name)?;
        if let Some(area_owner) = &area.owner {
            text.add(b" (")?;
            owner(&mut text, Some(area_owner))?;
            text.add(b", ")?;
            match area.holder {
                Some(held) => holder(&mut text, held)?,
                None => text.add(b"-")?,
            }
            text.add(b"): ")?;
        } else {
            text.add(b" no owner: ")?;
        }
        text.literal(&area.words)?;
        lines.push(text.finish(false)?.into_parts().0).expect("bounded project entries");
    }
    let mut text = Text::new();
    text.add(b"triager (")?;
    owner(&mut text, doc.triager.as_ref())?;
    text.add(b", ")?;
    holder(&mut text, doc.holder)?;
    text.add(b")")?;
    lines.push(text.finish(false)?.into_parts().0).expect("one triager");
    for finding in &doc.rows {
        let mut text = Text::new();
        row(&mut text, doc.project, finding, true)?;
        if let Some(tier) = &finding.no_longer_run {
            text.literal(b" \xc2\xb7 ")?;
            tier_no_longer_run(&mut text, tier)?;
        }
        lines.push(text.finish(false)?.into_parts().0).expect("bounded project entries");
    }
    Ok(lines)
}
fn more(count: u32) -> Box<[u8]> {
    let mut text = Text::new();
    text.add(b"and ").expect("fixed cut marker");
    text.number(u64::from(count)).expect("bounded count");
    text.add(b" more").expect("fixed cut marker");
    text.finish(false).expect("cut marker").into_parts().0
}
fn list(doc: &f::Findings, cap: usize) -> HostAnswer {
    let Ok(lines) = list_lines(doc) else { return clipped(b"Finding list cannot be rendered.", cap, true) };
    let mut count = 0_u32;
    let mut length = 0_usize;
    for line in &lines {
        let next_count = count.saturating_add(1);
        let next = length.saturating_add(line.len()).saturating_add(usize::from(count != 0));
        let remaining = lines.len().saturating_sub(next_count);
        let reserved = if remaining == 0 { 0 } else { more(remaining).len().saturating_add(1) };
        if next.saturating_add(reserved) > cap {
            break;
        }
        length = next;
        count = next_count;
    }
    let remaining = lines.len().saturating_sub(count);
    let size = if remaining == 0 {
        length
    } else {
        length.saturating_add(usize::from(count != 0)).saturating_add(more(remaining).len()).min(cap)
    };
    let mut output = Writer::new(size);
    for (at, line) in lines.iter().take(skein_lib::usize_of(count)).enumerate() {
        if at != 0 {
            output.put(b"\n").expect("measured separator");
        }
        output.put(line).expect("measured finding line");
    }
    if remaining != 0 {
        if count != 0 {
            output.put(b"\n").expect("reserved separator");
        }
        let marker = more(remaining);
        let prefix = marker.get(..marker.len().min(output.room())).expect("bounded marker prefix");
        output.put(prefix).expect("reserved marker");
    }
    HostAnswer::new(output.finish(), false).expect("bounded finding list")
}
