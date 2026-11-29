# llm: status

2026-11-29. Where temper's code lags or departs from [llm.md](llm.md).

- **Not yet:** 1 and 4: a host call is fenced, then handed out to be decoded (`HostRequest::Decode`, `WorkerInput::DecodedHostCall`). [in flight: change 23897]
- **Not yet:** 4: a rendered answer comes back to the engine as `Event::SettledCall`. [in flight: change 23908]
- **Not yet:** 5: a run's result is read after its answer is fenced (`WorkerRequest::ReadResult`, `WorkerInput::ResultRead`), and a failed review is read by the root after the fence. [in flight: change 23907]

- **Not yet:** 3: Anthropic's keys beside Claude Code's program, a run's source choosing its endpoint (jig's `domain/accounts-sources.md`, 1) [in flight: change 928].
- **Not yet:** 3: init's Anthropic provider offering keys on its direct endpoint (setup/init.md, 6) [in flight: change 929].

Section 4 has no known gap in an unknown `read_task` refusal's words:
they name an absent task, a result not yet present or an offset without
text, and direct the run to its delegate's specification while it runs.
The result reaches the requester when the task ends. Other refusals
retain their words; jig's refusal vocabulary is unchanged.

Sections 1 and 5's shared charter translation, including
the independent workspace delivery fact, follow
`temper-engine-smith/src/start.rs`; the host-tool vocabulary and result
translation remain temper's. Sharing the host-tool vocabulary is deferred
in section 7.
