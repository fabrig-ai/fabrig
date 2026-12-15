# programs: status

2026-12-15. Where smith's code lags or departs from [programs.md](programs.md).


`programs.md`, section 2, and `programs-claude-code.md`, section 1.1 have no known gap in Linux's program-child launch:
status checks and print runs use the agent's own `--program-child`
mode, which execs with Kill on parent death. The argv and malformed-mode
tables cover the launch; the Linux end-to-end abort story observes the
agent, fake program and relay, kills the agent alone and checks that
neither descendant remains running. Simulated program worlds launch
directly and do not prove the kernel signal. macOS also launches directly;
its crash lifetime remains `programs.md`, section 9's deferred work.

`programs-claude-code.md`, sections 1.1 and 1.3, and `programs.md`, section 8 have no known implementation gap in a run with no
workspace replacing the prompt, disabling built-in tools and slash commands,
and starting in its private empty `work` directory, including its summary
session. Every run replaces the prompt by default, with the agent's
`keep_program_prompt` launch choice appending instead. The backend table
covers both choices with and without a workspace, including summary sessions
and resumes; the configuration table checks the default and forwarding.
The fake program records the arguments and initial directory; the
MCP-attached size measurement remains `programs.md`, section 9's work.

Section 3 has no known gap in reading a usable status's optional email,
bounded to 255 bytes, without making usability depend on it. Section 8's
fake status supplies it; this does not establish a real-login render check.

## Gaps and departures



- **Not yet:** 3: a status check whose program the program child could
  not run reads as not signed in, since the child exits 1. [in flight: change 40909]

- **Not yet:** `ui-ask-m1`'s `proposal-read` part was never designed,
  according to the retirement brief. Its landed run proposal read needs
  design coverage reconciliation against `jig/docs/design/domain/engine/executors-tools.md`,
  1; this is a design gap, not an absent implementation.


- **Not yet:** 8: whether the live suite passes on Claude Code
  2.1.312 is unknown; `programs-claude-code.md`, 1.8's explicit current-activation refresh is
  checked through the fake program, with its live model treatment unknown.
  Its two agent-process probes and the summary
  session's probe passed in the after-landing run at main
  `df41529d3ee1`, whose Claude Code release is unknown. No after-landing
  run read holds the `programs-claude-code.md`, 1.10 probes of two programs answering at once or
  children answering in a later activation on one configuration directory
  (../testing-tiers.status.md, 3).
  8: no live walk establishes that the stream rejection seen in the advisor
  and the earlier read-only/review sightings is resolved. The step regression
  exercises a reachable `StructuredOutput` boundary; the rejected live record
  is unknown. The unknown top-level notice regression is synthetic: it
  checks that an outstanding built-in result and a finishing completion
  survive such notices, but does not identify the record refused in the
  live coding-producer sightings or establish their resolution.
- **Not yet:** 8: the live probe of a server answering
  `server/discover` (`a_live_program_speaks_2026_07_28_with_a_discovering_server`)
  is written and compiled, not yet run: whether Claude Code asks it
  `server/discover` and speaks 2026-07-28 is unknown until the
  after-landing run.
