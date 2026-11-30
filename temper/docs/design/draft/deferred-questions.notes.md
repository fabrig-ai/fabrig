# deferred-questions: notes

The reasons behind [deferred-questions.md](deferred-questions.md), and what it rests on.

## The user's direction, 2026-11-30

- **The question asked:** "if the run has already seen the message (and temper knows that), why would temper send it again currently? is it some sort of nudging logic?" The answer: no timer nudges. One rule judges whatever is left in the inbox as if it had just arrived, and an open question stays until answered. It can't tell a message never delivered from one seen and left on purpose.
- **The user's split:** a message the run mechanically never saw can retry at once. For one it saw, "shouldn't we instead make this part of the model? the run can 'mark' and/or 'reply' to the message in such a way where temper understands that it can't be handled now and waits for something else (bonus points if we can express what it waits for)". Keep "a 'backstop' approach … as last resort if things go wrong for some reason (pretty much in the same way we try to leverage webhooks for forges, but have a polling backstop)".
- **So:** the deferral is the webhook, the question's bound is the polling, and an unseen message keeps today's prompt wake.

## The evidence

- **The scan** (temper/draft/execution's `bin/wake-loops.py`, 2026-11-30): the last 30 ended goals and every live goal, with their delegates, 296 tasks in all. 12 had a run woken by the same message as the run before it, right after that run parked. Ten did it once, and 21405 and 25060 three times in a row, each within 0.1 s of the park.
- **Both long cases were coordinators holding a delegate's question** they couldn't answer yet: 21405 waited for the user's ruling on a budget, and 25060 had passed the question up. Each repeat run recalled, read and parked. 21405's three cost 228, 787 and 1,194.
- **The inventory** (a read-only Codex survey at main 744ed701a6, kept by temper/draft/execution) found two paths behind the repeat:
  - the leftover pass (`jig-domain-tasks`' `wake.rs`, `after_run` and `after_step`);
  - the stuck check on a read open question (`stuck.rs`), which makes the task due, spending a try, wherever its walk sees no way forward. A question the coordinator asked upward is a new question of its own, and nothing links it to the one it waits to answer. So the walk saw none.
  - It also found that *offered* means two things in code: the kinds a run's parts cover, and the exact message numbers its attempt was offered. Only the second can say a run saw a question.

## Choices the draft makes

- **`defer` is a form of `message`, not a new tool:** every coordinator already holds `message`, a form costs a few bytes of declaration, and charter 5's first wake was trimmed on 11-28 to fit the brief's floor.
- **Questions only, first.** They are the loop seen. Words have their own once-and-record rule, and proposals and escalations their stall clocks.
- **Three `until`s: an answer, a task, a time.** A person's answer comes as a person task's end or an answer. A change landing is a task's end. Fewer forms keep the act's admission and the walk's edges small.
- **A deferral is a member of a wait, not a new wait kind:** the kinds are a closed set read by every view, test and client (`jig/docs/design/domain/engine/waits.md`, 3).
- **One reminder for a question left without a word,** mirroring unrecorded words, rather than no wake at all: a run that forgot the act gets one chance to use it before the bound takes over.
- **The pause is dropped.** With unseen messages converging in one run and seen questions deferred or reminded once, nothing is left for a growing pause to slow.

## The review round

One round, on Codex (gpt-6.2-sol at high), of the first text at 9447e08aa4: 11 blockers and 8 should-fixes, all taken in. What changed:

- **Seen is the fence's exact fact,** recorded in its decision, never the brief's text or a part's kinds. A passed-up holder's state lives on the asker's offer, by entry number for the fence and question number for the acts (blockers 2 and 3).
- **`defer` needs no seen fact:** naming the question is the run's own act, so a run may read and defer in one turn (blocker 1). It is admitted only for a question with a bound, since one without has no backstop (blocker 5).
- **Each `until` installs its condition in the act's commit,** and a met deferral makes the task due whatever the carrying message's policy. It is delivered as a numbered entry that is always offered and never cut (blocker 4, should-fix 15).
- **The stuck check's wake becomes the reminder,** once per holding with no try spent, on all three of its entry points. Circles of deferrals are refused at admission and killed when closed later (blocker 6).
- **Pass-up carries the deferral as context.** It disarms its condition, and the new holding starts unseen (blocker 7).
- **No notice to the asker,** since its credit keeps room for its answer alone. Its own wait names the deferral instead, and the relay story is two questions, the relay's step wait naming the upstream deferral (blockers 8 and 9, should-fix 16).
- **The members are droppable,** so an older build goes back to today's rules, and both directions are tested (blocker 10). The declaration ships whole in Q1 (blocker 11).
- **The owed-question reminder is untouched,** and nothing-awaited counts held questions (should-fix 12). Unseen messages keep today's rules, with no "converges in one run" promise (should-fix 13).
- **Kept as drafted, against the review:** status updates stay with the last goal, by the user's rule of 2026-11-24, since the goals run in order (should-fix 19).
