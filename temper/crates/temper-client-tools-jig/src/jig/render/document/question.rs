//! Question words keep the engine's independent cut marker.
use crate::jig::{render::next_step, runner::reads::Reading};
use skein_json::writer::Encoder;
pub(super) fn encode(reading: &Reading, out: &mut Encoder) {
    let mut present = false;
    for question in reading.questions.values() {
        present |= question.is_some();
    }
    if !present {
        return;
    }
    out.key(b"questions");
    out.array_start();
    for question in reading.questions.values() {
        let Some(question) = question else { continue };
        out.object_start();
        out.key(b"task");
        out.unsigned(question.task.task);
        out.key(b"message");
        out.unsigned(question.message);
        out.key(b"words");
        out.object_start();
        out.key(b"bytes");
        out.string(question.words.bytes());
        out.key(b"cut");
        out.boolean(question.words.cut);
        out.object_end();
        if question.words.cut {
            out.key(b"read_whole");
            out.string(&next_step::task_activity(reading.parts, reading.command_prefix, question.task.task));
        }
        out.object_end();
    }
    out.array_end();
}
