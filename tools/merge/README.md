# The merge job

## Purpose

`merge.py` is this repository's merge hook, run by `.temper/hooks/merge` when temper merges a
base into a change and the merge conflicts. It settles the conflicts this repository's rules
know, with no model: a counted baseline recounted, a generated file made again, a file only
the journeys' writer writes taken from the base, the one-process world's settled image rebuilt.
Every other conflict it leaves to the resolution, with a record of what each side did to the
file. temper's side of the job is `temper/docs/design/protocol/temper-dir/tooling.md`; the hook's command
line, request and result are [`cli.md`](cli.md).

## Ideas

- **The rules,** each for the paths it knows, tried in the index's path order:
  - **Baseline recount:** a tree's `scripts/old-forms.txt`. Each row takes the larger of the two
    sides' counts in the head's layout, then the tree's `scripts/old_forms.py --write` recounts
    it on the merged tree. A `# Raised:` line new on the incoming side, or a recount that fails,
    leaves the baseline.
  - **Recording:** a known recording (the playground's whiteboard `arrival.log`) is made again
    by its focused walk test, its generator's source present and unmerged by neither side. The
    file is emptied first so the walk's `include_bytes!` still builds, and only a non-empty
    regular file free of conflict markers settles it.
  - **Codec:** a generated codec module listed in `codecs.txt`, both sides having modified or
    added it, is made again by `skein-codegen`'s command alone from the texts the list names,
    into a scratch directory beside it, then moved into place with the conflicted file's mode.
  - **Journeys:** a journey's recording, its pages and the files printed beside them are written
    only by the journeys' writer; a conflict there takes the base's copy, or removes the path
    where the base holds none, deletions and renames among them.
  - **Image:** last, where every path still unmerged is under the one-process world's
    `settled-current/` image directory and none is renamed across it, the image's own test
    rebuilds the directory whole, and the job stages it as the test left it.
- **A left file's record:** for each file still unmerged, its kind (`modified`, `added`,
  `deleted`, `renamed`, `unknown`), read from the index's stages and each side's history, with
  the side and commit that deleted or renamed it, so the resolution's agent can judge.
- **Bounded whole:** the result fits the merge kind's result bound; records that don't fit are
  omitted whole and counted, with how to read them.

## Invariants

- It stages what it settles and nothing else; it never commits, aborts the merge or writes
  another branch. temper commits the tree as the merge.
- A generator's arguments come only from the job's own tables and `codecs.txt`, never from a
  conflicted file's contents or suffix; it never infers a command.
- A rule settles only where its inputs merged clean: a baseline or a module whose sides aren't
  both regular files, a generator source, schema text, maps file or list in conflict, or any
  conflict under the codec generator's crates leaves the file.
- A generator that is unavailable, fails, or leaves an empty file, a non-regular file or a
  conflict marker restores the conflicted bytes and mode and leaves the index unmerged.
- The image rule copies the directory out first and, on any failure (the run failing, selecting
  other than exactly one test, outlasting its timer, leaving a marker, the staging failing),
  puts it back exactly as the merge left it. Its run has a session of its own, and every
  process left in it is stopped before the directory is read.
- The image's timer ends a minute before the hook's own timeout, counted from the hook's start;
  where its host can't list a session's processes, or no time is left, the rule doesn't run.
- Records are read with git commands that write neither the index nor the tree, so each left
  file stays as the merge left it.
- Outside the journeys' paths and the image's directory, it settles no file one side deleted or
  renamed: whether the change still needs it is the resolution's judgement.
- The same head and base give the same tree and the same result.

## Edges

- Run by `.temper/hooks/merge`, in the job directory temper makes; temper's worker reads the
  exit and carries `result.json`'s bytes into the resolution's words, unparsed.
- Reads its timeout from `.temper/hooks/config.toml`'s `[merge]` table.
- Runs each tree's old-forms entry (`tools/old_forms/`), the playground's walk test,
  `skein-codegen`, and the one-process world's image test through `cargo nextest`.
- `codecs.txt` lists the generated codec modules; the repository step's
  `merge_codecs::the_merge_list_reproduces_every_generated_codec`
  (`tests/boundary/tests/repository/merge_codecs.rs`) checks it against the tracked generated
  headers and reproduces each module from its listed texts.
- The journeys' writer (`temper/docs/design/client/journey-writer.md`) owns the paths the
  journeys' rule settles; main's copy is the writer's, which its next run writes again.

## Decisions

- Never run a codec family's drift test: its world builds the very codec crates left in
  conflict.
- Take the base's copy for the journeys' files rather than make them again: only the writer
  writes them, on main.
- The image rule runs last and only where nothing else is unmerged: the image is the test's
  output at the merged tree.
- Leave the B0 and B1 `temper-recordings` `llm.json` recordings unmerged: their generators need
  captured data outside the checkout.
- Leave unknown recordings and hand-written fixtures: a command is never guessed.

## In the code

`merge.py`: `main` (the order of the rules), `settle` (baselines), `regenerate` (recordings),
`codec_list` and `regenerate_codec`, `settle_journey`, `image_conflicts` and
`regenerate_image`, `left_record`, `result_bytes` (the bound). `test_merge.py` makes scratch
merges; its image tests stub cargo with a generator standing in for the image's test, and one
codec test runs the real `skein-codegen` on skein's fixture family `mapped`.

```sh
python3 -I -B tools/merge/test_merge.py
```

## Contracts

- [`cli.md`](cli.md): the hook's command line, its request and result, its exits, and
  `codecs.txt`'s form.

## Open questions

None.
