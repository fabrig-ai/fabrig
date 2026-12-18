Contract: the merge hook's command line, request, `result.json`, exit and stderr, and `codecs.txt`'s form, as `merge.py` implements them behind `.temper/hooks/merge`; temper's merge and prepare jobs, which run the hook and carry its result to the resolution, and whoever adds a generated codec module, depend on it.

# The merge hook's command line

What the job settles and why is its map, [`README.md`](README.md). temper's side of the hook,
how a job runs it and what it does with the result, is `temper/docs/design/protocol/temper-dir/tooling.md`.

## Arguments

```sh
<repository>/.temper/hooks/merge merge <request.json>
```

The hook execs `python3 -I -B tools/merge/merge.py` with its arguments. Run from the job
directory, which holds the repository under its own name, checked out at the head with the base
merged in and not committed: git's merge in progress, the conflicting files unmerged in the
index. The repository it settles is the one holding `merge.py`. It needs `TEMPER_JOB`, the job
directory's path, where it writes `result.json`.

Any other argument list is an error (exit 1).

## The request

`request.json` is a JSON object with `version` 1 and `head` and `base`, each a commit in
lowercase hexadecimal, 40 digits for SHA-1 or 64 for SHA-256: the head merged into and the
commit merged in. temper writes it exactly as `{"version":1,"head":"HEAD","base":"BASE"}`.
Another form is an error (exit 1). The conflicting files are the index's, read by the job.

## Exit codes

- `0`: nothing is left unmerged; `result.json` written.
- `3`: files are left unmerged; `result.json` written with their records.
- `1`: the job stopped: a bad invocation or request, or a git failure. No result is written.
  The last line on standard error is `merge: DETAIL`; for a git failure DETAIL is the git
  invocation (its subcommand and operands, commits abbreviated to 12 digits, long operands cut)
  followed by `: ` and git's own last `fatal:` or `error:` line.

Standard error also carries each rule's diagnostics and the generators' output; nothing reads
them but a person.

## `result.json`

Compact JSON on one line ending with a newline, at most 512 bytes with it, its members in this
order:

- `settled`: the paths the job settled, in the index's path order;
- `left`: each file still unmerged, a record as below; absent when none is;
- `more`: absent unless a record or path was omitted:
  `{"left":N,"settled":M,"read":"git status --short; git log --name-status --diff-filter=DR HEAD...MERGE_HEAD"}`,
  N and M the counts omitted.

Strings are written with ASCII output (`\n`, `\"`, `\uXXXX` escaped). Where the whole result
doesn't fit, `left`'s records are kept first, then `settled`'s paths, each whole or not at all:
in each list the first that doesn't fit is omitted, and every one after it.

**A left file's record** is an object of these members, in this order, each present only where
its kind has it:

| Member | Value |
|---|---|
| `path` | the file's path as the index names it |
| `kind` | `modified`, `added`, `deleted`, `renamed` or `unknown` |
| `by` | `head`, `base` or `both`: the side that deleted or renamed the file |
| `from` | the path that side renamed into this one |
| `to` | the path that side renamed this one into |
| `commit` | the first twelve hexadecimal digits of the commit, in that side's history, that deleted or renamed it |

The head is the index's stage 2 and the base stage 3; stage 1 is their merge base's. A side's
history is its commits the other lacks. Where a side lacks the path the merge base had, the
latest commit of its history that removed the path (`git log -1 --diff-filter=D --no-renames`)
is read with rename detection (`git diff-tree -M`) against its first parent: a deletion, or a
rename `to` another path. Where a side holds the path the merge base lacked, the latest commit
that added it is read the same way for a rename `from` an older path. Then:

| What the sides' histories show | `kind` | Its other members |
|---|---|---|
| both sides renamed it, into it or away | `renamed` | `by` (`both`) |
| one side removed it by a deletion; the other holds it, renamed into it by neither | `deleted` | `by`, `commit` |
| one side removed it by a rename (`to`) or renamed another path into it (`from`); the other holds it and renamed nothing into it | `renamed` | `by`, `from` or `to`, `commit` |
| all three stages | `modified` | none |
| stages 2 and 3 without 1, renamed into by neither side | `added` | none |
| anything else: a side lacks it and its history shows no commit that removed it, a deletion and a rename meet in it, or another set of stages | `unknown` | none |

## Timeout

The job reads its own timeout from `.temper/hooks/config.toml`'s `[merge]` table,
`timeout_seconds`, to end the image rule's run a minute before it; where the file is missing,
unreadable or names none, it takes 600 seconds and says so on standard error.

## `codecs.txt`

One row per generated codec module, UTF-8, sorted by module path, each module once:

```
MODULE SCHEMA... [MAPS]
```

space-separated repository-relative paths, none absolute and none with a `..` component: the
generated module's path, then the schema texts it is made from, in the generator's command
order, and for a translation module its maps file last. `#` starts a comment to the line's end;
blank lines are ignored. A malformed row, or a list in conflict or missing, supplies no module.
For a module it settles the job runs, from the repository's root:

```sh
cargo run -p skein-codegen --bin skein-codegen -- SCHEMA... [MAPS] OUT_DIR
```

with `SKEIN_CODEGEN_WRITE=1` and `TEMPER_INTERNAL_BUNDLE=none`, OUT_DIR a fresh directory beside
the module, and takes the file of the module's name it writes there. The repository step's
`merge_codecs::the_merge_list_reproduces_every_generated_codec` holds the list to the tracked
generated modules.
