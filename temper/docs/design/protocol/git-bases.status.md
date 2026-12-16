# git-bases: status

2026-12-16. Where temper's code lags or departs from [git-bases.md](git-bases.md).

- **Departs:** 3 and 5: `Place` writes the head as its padded commit's hex (`git.md`, section 3), so a SHA-256 head whose last twelve bytes are zero is written in 40 digits and doesn't match its 64-digit `git/HEAD`; the next start sets that base aside and the next warm makes it anew. Comparing the two as commits, or `Place` naming the object format, would mend it; with odds of 2^-96 a head and a harmless end, it is left.
- **Not yet:** 2.9 and 2.10: the git component has no `CopyBase`, and no `CheckOut` with `copied_index`. [in flight: change 41715]
- **Not yet:** 7: the checkout world copies no base into a run's or a close job's workspace. [in flight: change 41720]
- **Not yet:** 2.9: the copied index's fact is not recorded against real git. [in flight: change 41718]
- **Not yet:** 7: `temper-fake-git` answers none of the base's invocations, so no process-tier story runs an update, and no base's reading is recorded against real git (section 8).
