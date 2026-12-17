# Real git transcripts

Run with `cp -a` and git 2.41 or later, tested with 2.47:

```
TEMPER_TEST_FORGEJO=<absolute path to the pinned Forgejo> cargo run -p temper-git-transcripts -- --git /usr/bin/git --scratch target/git-transcripts --out temper/tests/worker/protocol-git
```

The tool starts and removes its own isolated Forgejo, with Actions off.
`VERSION` in `skein_forge::forgejo::pin` pins it.
It records 70 invocations using protocol/git.md's settings and whole
environment; credentials are Basic headers in the environment, scanned
before writing.
Each case holds `argv` (one argument per line), `exit`, `stdout`, and
`stderr`. A single map masks object ids, abbreviated ids, loopback ports
and the scratch path across all cases. `facts.txt` names Forgejo's version
and digest, git's version, the renamed repository's recorded git redirect,
the protected push's porcelain rejection, and the copied index's checkout
and delivery facts.
Fixture setup invocations are separate from the recorded operations.
