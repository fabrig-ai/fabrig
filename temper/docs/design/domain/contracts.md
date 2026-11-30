# Contracts of the triager-acts goal

2026-11-30. The shapes this goal's changes share and no other area
reads, binding as any delivered design section is. No lasting document
cites it; the goal's last change deletes it and its status. The rules
are the lasting documents': `red-repairs.md`, `escalations.md`,
`red-findings.md`, section 4, `forge/attention.md`, sections 5 and 6,
`areas.md`, sections 6 and 7, and `../client/ctl/findings.md`.

## 1. The classes' act

Made by the change *Mark the routine-repair item*.

- `temper-protocol-reaches`: `pub enum Act { Repair }`; `Item` gains
  `pub act: Option<Act>`; `Classes::acting(&self, act: Act) -> u8`, the
  number from 1 of the item whose `act` is `act`, 0 with none.
- `Classes::check`'s two new faults name the item as its other faults
  do: an `act` on an item whose subject is not `Subject::Kind(Kind::Findings)`
  (the subject `Act::Repair` governs), and a second item of one act.
- The store's and the client wire's `ClassItem` append `act: option
  ClassAct = none`, with `enum ClassAct { repair }`.
- A settings file's kind 8 item: `"act": "repair"`, absent for none.

## 2. The Decided row's goal

Made by the change *Name the goal on a Decided row*.

- The forge vocabulary's `Decided` gains `goal: Option<u64>`, and the
  document's row (`DecisionView`'s) `goal`; the store's `Decided` and
  the client wire's `Decision` append `goal: option u64 = none`.
- The forge's `Domain` gains two methods, `decided_room` and
  `write_decided`, that `decided` itself uses and the root may call in
  another act's decision: the first answers, changing nothing, whether a
  row of a project may be written at a wall (after the 7 days' erasing,
  at the bound an oldest row past its day to erase); the second writes
  a row whole but its number, erasing and numbering as `decided` does,
  saves it and marks the subject `decided`, and answers its number, or
  none where there is no room. Their exact signatures are that change's.

## 3. The escalation

Made by the change *Escalate findings to a person*.

- The forge vocabulary (`temper-engine-domain-forge-vocabulary`):
  - `Triage::Escalate(EscalateAct)`, appended;
  - `EscalateAct { more: Box<[u32]>, question: Box<[u8]>, context:
    Box<[u8]>, choices: Box<[Box<[u8]>]>, noun: Box<[u8]>, phrase:
    Box<[u8]>, repair: Option<u8>, because: Because }`, `more` the
    findings past `TriageFinding`'s `number`, `context` and `phrase`
    empty for none;
  - `Because { Class, Decision }`;
  - `RepairAct` gains `answered: Option<u64>`;
  - `Escalation { task: u64, project: u32, by: Filer, findings:
    Box<[u32]>, repair: Option<Box<[u8]>>, answered: bool }`;
  - `Finding` gains `escalation: Option<u64>`, `FindingRepair` gains
    `answered: bool`;
  - `FindingDone::Escalated(u64)` and `TriageFindingAnswer::Escalated(u64)`,
    the escalation's number.
- The forge's `Domain::escalation(&self, task: u64) ->
  Option<&Escalation>`, a read the later changes use.
- The root's escalate route is a module of its own beside
  `route/findings/repairing.rs`, `route/findings/escalating.rs`, where
  `because` reaches it; the class's judging of `because = class` is the
  change *Judge the class in the act*'s, so this change makes the
  escalation alike for both.
- jig's `RepairSeed::person` (jig's `domain/authority.md`, 6.3).
- The host tools' contract moves once, to version 16, with `escalate`
  and `answered` both.

## 4. The judgement and the outlook

Made by the change *Judge the class in the act*.

- The forge vocabulary's `FindingAnswer` gains `outlook: Box<[u8]>`;
  the client wire's `FindingDetail` appends `outlook: text 1024 = ""`,
  mapped from it.

## 5. The client's acts

Made by the change *ctl: escalate, answered*.

- The client wire (`client-wire-v1.schema`): `Triage` appends `escalate:
  Escalate`, `Escalate { more: list 15 u32 question: text 400 context:
  text 4096 choices: list 6 text 120 noun: text 64 phrase: text 180
  repair: option u8 because: EscalateBecause }`, `enum EscalateBecause {
  class, decision }`; the repair record `FindingRepair` appends
  `answered: option u64 = none`; `Triaged` appends `escalation: option
  u64 = none`.
