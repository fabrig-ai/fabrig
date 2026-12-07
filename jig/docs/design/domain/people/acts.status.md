# acts: status

2026-12-07. Where the tree's code lags or departs from [acts.md](acts.md).

- **Not yet:** 3: the deployment's `MakeStanding` and `AmendStanding`, granted as `make_standing` and `amend_standing`, stored as people's `Act` variants, and `Close` of a live standing task of a person, moving each live task it requested to that person. [in flight: change 38984]
- **Not yet:** 3: a refusal of `MakeStanding`, `AmendStanding` or `Close` is saved, so the same act sent again under its key is answered the saved refusal, not judged afresh. [in flight: change 38994]
- **Not yet:** 3: `MakeStanding`'s name for the task it makes. [in flight: change 38994]


- **Not yet:** 1: a connector's refusal for its own full table of
  answers, a `Limit` of kind `ApplicationAnswers`: jig's `LimitKind`
  (`jig-domain-people/src/refusals.rs`) has no such kind, and no
  connector refuses so; temper's forge makes room instead.

- **Not yet:** 1 and 2: an owner's `RemoveProject` of a project with live tasks is admitted and cancels them, where it is refused *live tasks*, naming its live roots [in flight: change 628].
- **Not yet:** 2: no mark outlives a deletion, so a deleted project's read answers unknown, not gone, and an owner's removal answer goes with the deletion's row, a resend after it answered unknown [in flight: change 629].

- **Not yet:**  service credential changes remain `README.status.md`, 3. 1:
  `Hold`; `Move` under another task; `Succeed`; a party's `Propose` of a
  release; a widening funded from the amender's pool.  retention and a conversation's kept question remain `README.status.md`, 5.  A chat's person-task questions remain `README.status.md`, 6. 2: a note entry left without its index line stays in
  the store for good: a deletion finds entries by their lines, no start
  scans for one with none, and no read reaches it. A store holds such
  entries where a deletion erased a project's lines alone.
