# temper ctl status

Kind: reference

Read what the deployment's owner must act on.

## status

```
status
Read what the deployment's owner must act on
Prints: A line per repository whose .temper/ waits for a restart, or no restart needed
--json: the record status.
Key: none.
Only the deployment's owner may read it; the engine's refusal exits 2.
JSON gives restart rows with repository, revision and full commit, then more, the count beyond the first 32.
```
