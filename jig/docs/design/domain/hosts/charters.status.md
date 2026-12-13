# charters: status

2026-12-13. Where the tree's code lags or departs from [charters.md](charters.md).


- **Not yet:**  the inline capability remains `README.status.md`, 3, 5.2 and 9.  held-assignment answers remain `README.status.md`, 4.
   the whole document: the reference service puts a task's message
  together itself (`jig/testing/jig-test-service/src/route.rs`,
  `message_record`), as `jig_protocol_charter::message` does.
  [in flight: change 30062]
   contained agent trees remain `README.status.md`, 8.
- **Not yet:** 4: the hub takes no `FromAgent::StartTransient`; an agent its host could not start for now can only go, an agent failure (`jig-domain-host/src/hosted.rs`, `gone`) [in flight: change 40509].
- **Departs:** the whole document: a run with no `deliver` keeps the shell its policy
  grants, where the section has it inspect alone: `charter`
  (`jig/crates/jig-protocol-charter/src/charter.rs`) narrows `modify`
  and leaves `shell` as the policy says, and
  `workspace_tools_follow_every_combination_of_run_policy` pins that.
  Such a run can write in its workspace by a command, and no delivery
  carries it out. No reason is recorded.
   the sender-label departure remains `README.status.md`, 7.
   the user's request of 2026-11-05 has temper's consumers use jig's
  messages, but `temper/crates/temper-engine-domain-translate/src/inbox.rs`'s
  `message`, `inbox_sender` and `inbox_words` stay beside
  `jig_protocol_charter::message`, because they render other words
  (`temper/docs/design/domain/agent/README.md`, 4) and the request keeps
  behaviour unchanged; `inbox_sender` starts from `Party::sender`.
