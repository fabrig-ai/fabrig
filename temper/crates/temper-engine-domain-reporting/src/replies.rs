//! Bounded host words before a rendered reply is settled.
use alloc::boxed::Box;
use jig_domain_core_vocabulary::authority::{Executor, ExecutorFinding};
use jig_domain_core_vocabulary::runs::conversation::{SettledAnswer, SettledCall};
use skein_lib::{Decimal, List, Writer};
use temper_engine_domain_limits::{Limits, core_limits};

#[must_use]
/// Name refused person roles before settlement so retries keep the same feedback.
pub fn person_refusal(limits: &Limits, executors: &[ExecutorFinding], answer: SettledAnswer) -> SettledAnswer {
    if executors.is_empty() {
        return answer;
    }
    let mut roles = List::with_capacity(u32::try_from(executors.len()).expect("bounded executor findings"));
    for finding in executors {
        if let Executor::Role(role) = finding.executor
            && !roles.as_slice().contains(&(finding.member, role))
        {
            roles.push((finding.member, role)).expect("one role per finding");
        }
    }
    if roles.is_empty() {
        return answer;
    }
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut capacity = body.len();
    for (_, role) in &roles {
        let digits = Decimal::of(u64::from(*role)).as_bytes().len();
        capacity = capacity
            .saturating_add(b"Person role  requires {\"role\":} in delegation.kinds; ".len())
            .saturating_add(digits.saturating_mul(2));
    }
    if capacity > skein_lib::usize_of(limits.call_answer_bytes) {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for (_, role) in &roles {
        let number = Decimal::of(u64::from(*role));
        if words.put(b"Person role ").is_err()
            || words.put(number.as_bytes()).is_err()
            || words.put(b" requires {\"role\":").is_err()
            || words.put(number.as_bytes()).is_err()
            || words.put(b"} in delegation.kinds; ").is_err()
        {
            return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
        }
    }
    finish_refusal(words, body)
}

fn finish_refusal(mut words: Writer, body: &[u8]) -> SettledAnswer {
    if words.put(body).is_err() {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    SettledAnswer::Host { error: true, body: words.finish() }
}

/// Add notices only after jig admitted the delegation, and before keeping the answer.
pub fn change_notices(limits: &Limits, ignored: &[Box<[u8]>], call: &mut SettledCall, answer_bytes: Option<u64>) {
    let SettledAnswer::Host { error: false, body } = &mut call.answer else { return };
    if ignored.is_empty() {
        return;
    }
    let journal = u64::from(limits.journal.transcript_bytes).saturating_sub(answer_bytes.unwrap_or(u64::MAX));
    let bound = journal.min(u64::from(limits.call_answer_bytes));
    let bound = usize::try_from(bound).expect("the answer bound fits usize").saturating_sub(call.tool.len());
    let mut size = body.len();
    let mut lines = 0_usize;
    for words in ignored {
        let next = size.saturating_add(1).saturating_add(words.len());
        if next > bound {
            break;
        }
        size = next;
        lines = lines.saturating_add(1_usize);
    }
    if lines != 0 {
        let mut answer = Writer::new(size);
        answer.put(body).expect("measured call answer");
        for words in ignored.iter().take(lines) {
            answer.put(b"\n").expect("measured notice separator");
            answer.put(words).expect("measured notice");
        }
        *body = answer.finish();
    }
}

#[must_use]
/// Report the first exceeded bound, counting the tool and any retained typed answer.
pub fn render_excess(
    limits: &Limits,
    call: &SettledCall,
    answer_bytes: Option<u64>,
) -> Option<(&'static str, u64, u64)> {
    let bytes = call.owned_bytes().unwrap_or(u64::MAX);
    let limit = u64::from(limits.call_answer_bytes);
    if !call.valid(&core_limits(limits)) {
        return Some(("core.call_answer_bytes exceeded", bytes, limit));
    }
    let total = match answer_bytes {
        Some(answer) => bytes.saturating_add(answer),
        None => u64::MAX,
    };
    let limit = u64::from(limits.journal.transcript_bytes);
    if total > limit { Some(("root.journal.transcript_bytes exceeded", total, limit)) } else { None }
}

#[must_use]
/// Keep refusal metadata before fallback advice, within both settled-answer bounds.
pub fn read_size_refusal(
    limits: &Limits,
    tool: &[u8],
    reason: &str,
    measured: u64,
    limit: u64,
    read: &skein_forge::api::Read,
) -> SettledAnswer {
    let measured = Decimal::of(measured);
    let limit = Decimal::of(limit);
    let compare = if let skein_forge::api::Read::Compare { .. } = read {
        b"For an existing pull, use read_issues what=pull for its head, then read_issues what=pull_files with that head and page=1; advance page while more follows. ".as_slice()
    } else {
        b"".as_slice()
    };
    let parts = [
        b"Forge read refused: ".as_slice(), reason.as_bytes(), b"; measured ", measured.as_bytes(),
        b" bytes, limit ", limit.as_bytes(),
        b" bytes (including tool name; journal also counts retained typed answer). ", compare,
        b"If a pull-file page is too large, or no pull exists, use read_forge what=file to list directories at both endpoints, then read selected files at each endpoint with max_bytes.",
    ];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("fixed refusal and u64 digits");
    }
    let bound = limits.call_answer_bytes.min(limits.journal.transcript_bytes);
    let capacity = skein_lib::usize_of(bound).saturating_sub(tool.len());
    let mut words = Writer::new(length.min(capacity));
    for part in parts {
        let prefix = part.get(..part.len().min(words.room())).expect("bounded refusal prefix");
        words.put(prefix).expect("prefix fits remaining room");
    }
    SettledAnswer::Host { error: true, body: words.finish() }
}

#[must_use]
/// Add the blocked producers before settlement, so replay keeps these words.
pub fn change_refusal(
    limits: &Limits,
    executors: &[ExecutorFinding],
    producers_by_member: &[u32],
    answer: SettledAnswer,
) -> SettledAnswer {
    if executors.is_empty() {
        return answer;
    }
    let SettledAnswer::Host { error: true, body } = &answer else { return answer };
    let mut producers = List::with_capacity(u32::try_from(executors.len()).expect("bounded executor findings"));
    let mut capacity = body.len();
    for finding in executors {
        let index = usize::try_from(finding.member).expect("bounded change index");
        if let Executor::Charter(charter) = finding.executor
            && producers_by_member.get(index) == Some(&charter)
            && !producers.as_slice().contains(&(finding.member, charter))
        {
            producers.push((finding.member, charter)).expect("one producer per finding");
            let member = u64::from(finding.member).checked_add(1).expect("change member");
            capacity = capacity
                .saturating_add(b"Change member : producer charter ; ".len())
                .saturating_add(Decimal::of(member).as_bytes().len())
                .saturating_add(Decimal::of(u64::from(charter)).as_bytes().len());
        }
    }
    if capacity > usize::try_from(limits.call_answer_bytes).expect("u32 fits") {
        return SettledAnswer::Host { error: true, body: Box::from(b"busy".as_slice()) };
    }
    let mut words = Writer::new(capacity);
    for (index, charter) in &producers {
        let member = u64::from(*index).checked_add(1).expect("change member");
        words.put(b"Change member ").expect("measured refusal");
        words.put(Decimal::of(member).as_bytes()).expect("measured refusal");
        words.put(b": producer charter ").expect("measured refusal");
        words.put(Decimal::of(u64::from(*charter)).as_bytes()).expect("measured refusal");
        words.put(b"; ").expect("measured refusal");
    }
    finish_refusal(words, body)
}

#[cfg(test)]
mod tests;
