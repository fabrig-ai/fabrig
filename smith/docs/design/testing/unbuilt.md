# Testing smith: unbuilt

What smith's old testing documents asked for and the code doesn't build, one line each, with the document it came from: the testing document, the testing tiers, faults, parks, shapes and drawn-agent documents, and their status files.

## Tiers and worlds

- Every simulated world sweeps seeds under the simulator's faults in its fuzzy tests and asserts that each fault fell: only the local-process world sweeps them, and no world asserts that each fell. (testing tiers; its status file)
- The real loop runs the local host's simulated scenarios and referee unchanged, in both placements, and its referee sends the local host real signals: it runs one story, a chat ending with a commit in place, and sends no real signal. (testing tiers; its status file)
- Containment with contained trees, in the real loop: commands that write outside the writable directories fail and leave no write; nothing a command forks outlives its call; a command sees only the configured environment and its own pipes; a host that kills its agent leaves nothing the run started; each test fails by name where cgroup v2 delegation or unprivileged user namespaces are missing. (testing document; testing tiers)
- Domain worlds use domains and fakes only: the agent world uses smith's LLM, events and machine protocol crates and derives its memory limits through the agent service's profile, the run world runs the machine world, and the host world runs the machine world with the machine protocol's types and the LLM protocol world; each would take fakes of its own, held to the code by a protocol or simulated world, or say why it can't. (testing tiers' status file; testing document)
- The agent, run and host worlds call skein's shared inspection checks and smith's room check at their quiet points, as the session world does: the agent world reads its inspection in one focused test only, and the run and host worlds not at all. (testing document; its status file)
- The event stream's job ends paired with the `running` verdicts that named them, across the stream: they are paired on the domain's facts only. (testing document; its status file)
- Replay compares digests of each process's state, not only traces: skein's harness takes them, and smith's processes give none. (testing document; its status file)

## Live and end to end

- The live stories choose their account with `--account`, once smith's command line has it: they pass `-c endpoints.<name>.account=` today. (testing tiers' status file)
- The live refresh story shown passing after a landing: no after-landing run of a main holding it has been read; a red there is repaired from the first after-landing log that says why, in the lowest tier that shows it. (testing tiers' status file; testing document)
- Question: whether an Anthropic API key becomes one of the after-landing tier's inputs, so the story on a key runs after each landing rather than by its owner; the key is the user's to give. (testing document)

## Campaigns

- The session world's other loops over seeds (its recorded and simulation sweeps beside the loop of 1000 seeds) take their cases through skein's seam, each once every draw of its case comes from the case's seed. (testing document)
- The host, local, protocol and simulated worlds' loops over seeds in campaigns, each world once its draws are valid at any seed. (testing document)

## Faults

- A rate window with reset headers and no `retry-after` is waited out, the next attempt after the reset and the run not failed: `a_rate_window_is_waited_out` in the LLM protocol world is ignored. (faults document)
- A stream cut before its completion event, at each of its three places, is retried with backoff, nothing of the cut reply acted on, and the run completes: `a_cut_stream_is_retried_not_failed` in the LLM protocol world is ignored. (faults document)
- A program's billing refusal ends its run refused for its account, with no program restart and no retry, while an edge's refusal is still retried: `a_billing_refusal_marks_the_account` in the agent-process world is ignored. (faults document)
- The cuts, the billing refusal and the unserved model configured in their sweeps, each with its fix: no sweep configures them. (faults document)

## Shapes and the drawn agent

- A shape's run end, begin reason and wake counted by the worlds that run smith under jig's wakes, jig's one-process world's drawn chat and temper's composed workload, from their runs' activity: every world writes `unknown` for each. (shapes document)
- A symbolic link in a world's checkout, so the drawn agent reaches `linked`, once skein's fake checkout makes one. (drawn-agent document)
- Shapes counted by the agent world's memory sweep, once its completions are recorded as a session's turns. (drawn-agent document)
- A slot for a path taken from a failure's text (`path not found: P`), if a deployment's shapes show models taking it. (drawn-agent document)
