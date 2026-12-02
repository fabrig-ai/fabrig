# The reference's merge job

`<repository name>/.temper/hooks/merge merge <request.json>` runs from a job
directory with the merge in progress in `<repository name>/`
(temper/docs/design/protocol/tooling.md, 4.1). The hook recounts unmerged tree
baselines from the head's comments and the larger side counts, stages successful
recounts, and regenerates known conflicted recordings on the merged tree. A new `# Raised:`
line on the incoming side or a failed recount leaves the baseline.
The recording rule knows `temper/crates/temper-playground/stories/a/story-a.log`:
it runs only `walk::story_a_walks_from_the_welcome_to_the_csv_change_landed`
in `temper-playground-world`'s `suite` binary through `cargo nextest`, with
`SKEIN_CODEGEN_WRITE=1` and `TEMPER_INTERNAL_BUNDLE=none`. The one-process replay
reads the same log. The generator's source must be present and unconflicted;
both recording sides must be regular files. It empties the conflicted file
before generating so `include_bytes!` can still build the walk. It requires a
nonempty regular file without conflict markers and stages only that output.
An unavailable or failed generator restores the conflicted bytes and leaves
the index unmerged, as does invalid output.

The codec rule reads `tools/merge/codecs.txt`: one row per module, its
repository-relative path followed by its schema texts in command order and,
for a translation module, its maps file last
(skein/docs/design/data/codec/maps.md, 7), space-separated, sorted by module
path; `#` starts a comment. Only listed modules can run. The list and the
module's schema texts and maps file must be present and unconflicted. The
command writes lean records for every family, or, given a maps file, the
family's translation.
Any conflict under `skein/testing/skein-codegen/` or
`skein/crates/skein-codec/`, the translation's generator and shared converters
included, leaves every listed module unbuilt. Deleted or
renamed modules stay for the resolution, and both sides must be regular files.
For each eligible conflict it builds and runs only the generator's command:
`cargo run -p skein-codegen --bin skein-codegen -- <schema>... [<maps>] <out-dir>`,
with the recording rule's environment. It never runs the family's drift test,
which would build the conflicted codec crates. Arguments come only from the
list, never the conflicted module's contents. A missing or conflicted list
supplies no commands.

The command writes to a fresh scratch directory beside the module. A successful
command must produce a nonempty regular file without conflict markers; the job
preserves the conflicted file's mode, moves the fresh module into place, and
stages that module alone. An unavailable or failed build or command, or invalid
output, leaves the conflicted bytes, mode and index untouched. A staging failure
restores the conflicted bytes and mode. The repository step's
`merge_codecs::the_merge_list_reproduces_every_generated_codec`
(`tests/boundary/tests/repository/merge_codecs.rs`) checks the list against
tracked generated headers and reproduces each module from its listed texts.

The journeys' rule knows the files the journeys' writer alone writes
(temper/docs/design/client/journey-writer.md, 2): under
`temper/docs/design/client/web/journeys/` or
`temper/docs/design/client/tui/journeys/`, a journey directory's
`recording` and its pages, `NN.html` or `NN.txt` with two digits or
more, and at either root `skein-ui.css`, `journey.js`, `theme.css`,
`tui-journey.js` and `looks.html`. A conflicted path among them is settled with the
base's copy, the commit merged in, the landing branch's, read from that
commit at that path: where it holds the path, its bytes and mode are
written and staged; where it does not, the path is removed from the
tree and the index. No command runs and no model is asked. A deletion
or a rename there is settled as any other conflict of the path, since
only the writer writes it; the path's every stage goes, and its record
is in `settled`. Main's copy is the writer's, whose next run writes it
again.

The image rule knows the directory the one-process world's settled image
is written to, `temper/tests/one-process/golden/settled-current/`, and
every path below it
(temper/docs/design/draft/archive/settle-while-stacking.md, 3). It runs last, once
every other rule has run, and only where every path still unmerged is
below that directory and none is a rename across it: a path whose left
file's record is `renamed` with its `from` or `to` outside the directory
or with neither, or `unknown`, leaves the directory to the resolution, as
does a conflict anywhere else, under the kept images `settled/` and
`dev/` among them, which no rule writes. Its generator is the image's own
test, selected through the profile that runs its world, with the
recording rule's environment and `TEMPER_TEST_UPGRADE_IMAGE=1`:

```
cargo nextest run --locked --profile worlds-temper -p temper-one-process-world --test suite -E 'test(=upgrade::the_settled_image_matches_the_story)'
```

The run passes only where it exits 0 and its last `Summary` line says
exactly one test ran (`1 test run`); its output goes on to the hook's
error output. Before the run the rule copies the directory, every file's
bytes and mode, outside the repository, and starts the run in a session
of its own under a timer that ends a minute before the hook's time,
counted from the hook's start: the `[merge]` table's `timeout_seconds` in
`.temper/hooks/config.toml` (temper/docs/design/protocol/hooks.md, 2.3),
or ten minutes where it names none. However the run ends, the rule then
stops every process left in that session, nextest's tests among them,
which run in process groups of their own, before it reads the directory.
Where the run passed and no file of the directory that holds no NUL byte
holds a conflict marker, it stages the directory whole, as the test left
it, its additions, changes and removals (`git add -A -- <directory>`),
and names each of the directory's conflicted paths in `settled`. Anything
else, the run failing, selecting no test or more than one, the timer
ending, a marker left, a missing toolchain, `cargo nextest` or
dependency, or the staging failing, puts the directory back from the
copy, exactly as the merge left it, and leaves its paths unmerged: the
index is not written before the staging, and the hook exits 3 with their
records. A copy or restore that fails stops the job, exit 1, as a git
failure does. Where the timer has run out before the run, or the rule
cannot list a session's processes on its host, it does not run.

Any other conflicted file is left to the resolution (temper/docs/design/protocol/tooling.md, 4.1).

The B0 and B1 `temper/testing/temper-recordings/*/llm.json` recordings
have `regenerate.sh` generators using `temper-twin`, but those require captured
data outside the checkout. The merge job has no such input and leaves them
unmerged. It also leaves unknown recordings and hand-written fixture inputs
unmerged; it never infers a command from a conflicted file's contents or suffix.
The result is `$TEMPER_JOB/result.json`; exit 0 means settled, 3 means conflicts
remain. If a git failure stops the job, it exits 1 without writing a result;
the last stderr line names the git invocation and ends with git's own diagnostic.
Left files are records of their kind, with the deleting or renaming
side and commit where known, from the index and each side's history; the 512-byte result
keeps whole records, with `more` for omissions (temper/docs/design/protocol/tooling.md, 4.1).
Baseline recounts require Python's standard library and git; recording and
codec regeneration also require the generators' build tools and dependencies.

Run the scratch-repository tests with
`python3 -I -B tools/merge/test_merge.py`, a gate item
(`.config/gate/README.md`) and a check of each delivery that changes the job
(tools/pre-pr/design.md, 4). Its image tests stub cargo with a generator
standing in for the image's test. Its codec tests stub cargo, but for one that
runs the real `skein-codegen` on skein's fixture family `mapped`: two clean
edits, to its schema and to its maps file, conflict in its translation module,
and the job settles it.
