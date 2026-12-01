# temper ctl decided

Kind: reference

Decided for you: read or overturn a decision.

## decided list

```
decided list --project PROJECT
  --project PROJECT: a project's name or number; required. The project's Decided for you
Read what was decided for you and what asked you
Prints: Decided rows, then asked rows, with any chat answers or suggestions; says when more rows exist
--json: the record decisions.
Key: none.
Reads only your rows. Use a decided row's number with decided overturn.
```

## decided overturn

```
decided overturn --project PROJECT NUMBER [--key KEY]
  --project PROJECT: a project's name or number; required. The project's Decided for you
  NUMBER (number): a number from 1 to 4294967295; required. The decided row's number
Overturn a decision and tell the work it concerned
Prints: `overturned: row N, told task T`; refusals exit 2
--json: the record overturned.
Key: --key KEY, optional.
A chat's answer is overturned to the work that asked, even if the chat ended. If the message is refused, the row stays overturned.
```
