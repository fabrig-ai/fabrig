//! Holding state in reads (temper/docs/design/domain/finding-holdings.md, 9; copies/holdings.md, 7).
use settings_form::Text;
use skein_json::writer::Encoder;
use temper_client_protocol_wire::v1 as w;

fn state_word(state: &w::FindingHoldingState) -> &'static [u8] {
    match state {
        w::FindingHoldingState::Delivered => b"unheard",
        w::FindingHoldingState::Blocked => b"blocked",
        w::FindingHoldingState::Heard(_) => b"owed",
        w::FindingHoldingState::Deferred(_) => b"deferred",
        w::FindingHoldingState::Settled => b"settled",
    }
}
fn condition(until: &w::FindingDeferUntil) -> (&'static [u8], u64) {
    match until {
        w::FindingDeferUntil::Answer(answer) => (b"answer", answer.question),
        w::FindingDeferUntil::Task(task) => (b"task", task.task),
        w::FindingDeferUntil::At(time) => (b"at", time.at),
    }
}
fn state_text(state: &w::FindingHoldingState, out: &mut Text) {
    out.put(state_word(state));
    if let w::FindingHoldingState::Deferred(deferred) = state {
        out.put(b" until ");
        let (prefix, number, suffix): (&[u8], u64, &[u8]) = match &deferred.until {
            w::FindingDeferUntil::Answer(answer) => (b"the answer to question ", answer.question, b""),
            w::FindingDeferUntil::Task(task) => (b"task ", task.task, b" ends"),
            w::FindingDeferUntil::At(time) => (b"Unix-epoch ns ", time.at, b""),
        };
        out.put(prefix);
        out.number(number);
        out.put(suffix);
    }
}
/// The delivery column of a finding list.
pub fn short(delivery: Option<&w::FindingDelivery>, out: &mut Text) {
    match delivery {
        None => out.put(b"-"),
        Some(w::FindingDelivery::Unknown) => out.put(b"delivery unknown"),
        Some(w::FindingDelivery::Held(held)) => state_text(&held.state, out),
    }
}
/// The holding line of a finding detail.
pub fn holding(delivery: &w::FindingDelivery, out: &mut Text) {
    out.put(b"holding: ");
    match delivery {
        w::FindingDelivery::Unknown => out.put(b"delivery unknown"),
        w::FindingDelivery::Held(held) => {
            out.put(b"task ");
            out.number(held.task);
            write_state(held, b", raised to the project's owners", out);
        }
    }
    out.put(b"\n");
}
/// A live holding on its copy or documents record.
pub(super) fn work_holding(subject: &[u8], held: &w::FindingHeld, out: &mut Text) {
    out.put(b"holding: ");
    out.put(subject);
    write_state(held, b", raised: not heard in six hours", out);
    out.put(b"\n");
}

fn write_state(held: &w::FindingHeld, raised_words: &[u8], out: &mut Text) {
    out.put(b", generation ");
    out.number(held.generation);
    out.put(b", ");
    state_text(&held.state, out);
    match &held.state {
        w::FindingHoldingState::Delivered | w::FindingHoldingState::Blocked => {
            out.put(b" since ");
            out.number(held.since);
            if held.raised {
                out.put(raised_words);
            }
        }
        w::FindingHoldingState::Heard(heard) => {
            out.put(b": heard by attempt ");
            out.number(u64::from(heard.attempt));
            out.put(b" at ");
            out.number(heard.at);
        }
        w::FindingHoldingState::Deferred(deferred) => {
            out.put(b", because ");
            out.put(&deferred.words);
        }
        w::FindingHoldingState::Settled => {}
    }
}

/// The delivery value of a finding row in JSON.
pub fn json(delivery: Option<&w::FindingDelivery>, out: &mut Encoder) {
    let Some(delivery) = delivery else {
        out.null();
        return;
    };
    out.object_start();
    out.key(b"state");
    match delivery {
        w::FindingDelivery::Unknown => out.string(b"unknown"),
        w::FindingDelivery::Held(held) => {
            out.string(state_word(&held.state));
            out.key(b"task");
            out.unsigned(held.task);
            out.key(b"generation");
            out.unsigned(held.generation);
            out.key(b"since");
            out.unsigned(held.since);
            out.key(b"raised");
            out.boolean(held.raised);
            match &held.state {
                w::FindingHoldingState::Delivered
                | w::FindingHoldingState::Blocked
                | w::FindingHoldingState::Settled => {}
                w::FindingHoldingState::Heard(heard) => {
                    out.key(b"attempt");
                    out.unsigned(u64::from(heard.attempt));
                    out.key(b"at");
                    out.unsigned(heard.at);
                }
                w::FindingHoldingState::Deferred(deferred) => {
                    out.key(b"until");
                    out.object_start();
                    let (key, number) = condition(&deferred.until);
                    out.key(key);
                    out.unsigned(number);
                    out.object_end();
                    out.key(b"words");
                    out.string(&deferred.words);
                }
            }
        }
    }
    out.object_end();
}
