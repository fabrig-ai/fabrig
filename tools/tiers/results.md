# A tier run's results

Provisional, 2026-12-12. The file a tier's run publishes beside its compact report so that temper can tell a named case's outcome after landing, passed, failed, skipped or not observed (`temper/docs/design/domain/after-landing-runs.md`, 3, *Its results*), and the command that writes it from the per-suite JUnit files a run already has. The compact report, `junit.xml` uploaded as `junit`, lists failures alone and keeps its form, path and bounds: temper judges a run by it, and nothing here changes it.

## 1. In one page

- **The command** (2): `python3 -I -B tools/tiers/results.py --out FILE JUNIT...` merges JUnit files into one results file.
- **The file** (3): one JUnit document, every case once, by its id, with its outcome and nothing else.
- **The handoff** (4): the runner's `$CI_TIER` runs the command; the workflow uploads `results.xml` as `results`; the tier names it once its deployment reads the key.
- **Bounds** (5): temper reads the file within the forge client's `answer_bytes`.

## 2. The command

- **`python3 -I -B tools/tiers/results.py --out FILE JUNIT...`,** from the checkout root, Python's standard library alone. Each JUNIT is a JUnit XML file: nextest's (`tools/tiers/design.md`, 10.3, `junit.xml`), or any whose cases are `testcase` elements with `classname` and `name`, at any depth. It writes FILE (section 3), replacing one that is there.
- **A case's outcome** is read from its element's own children: `failure` or `error` is failed, else `skipped` is skipped, else passed. Nextest's retries need nothing more: a flaky case's `flakyFailure` and a failed one's `rerunFailure` sit beside the outcome its last attempt gave.
- **Exit statuses:** 0 when every input was read and FILE written; 1 when FILE was written from the inputs read and one or more could not be read, each named on standard error; 2 for a usage error, or when FILE could not be written, which leaves none.

## 3. The file

- **One JUnit document,** UTF-8: an XML declaration, then `<testsuites name="results">` holding one `<testsuite name="results">` that holds every case, then their closing tags. A case is `<testcase classname="C" name="N"/>` passed, with a `<failure/>` child failed, with a `<skipped/>` child skipped; no output, message, time, property or count. Attribute values are escaped as XML requires (`&`, `<`, `>`, `"`), so temper reads its id back as the input wrote it.
- **Each case once,** by its id, `classname.name` as temper names a JUnit case (`temper/docs/design/domain/after-landing-runs.md`, 3): listed twice, in one input or two, it is failed over passed over skipped. Cases are written in their ids' byte order, so the same results give the same file.
- **Its ids are its inputs':** the compact report's failing ids and a claim's `Finding-test` name the same case by the same id.
- **A case the run never reached** is absent; temper reads it as not observed, never as passed.

## 4. The handoff

Who does what, for fabrig's tier `after` (`.config/gate/README.md`, *The after-landing tier*). The runner's `$CI_TIER` lives on its host, outside this repository; its keeper applies its step.

1. **This repository** keeps the command (2) and its tests, and `.forgejo/workflows/tier-main.yml` uploads `results.xml` as the artifact `results` after `junit.xml` as `junit`, whatever the step ended in, and uploads nothing where the file is absent (`if-no-files-found: ignore`), so a runner not yet changed makes runs as before.
2. **The runner's `$CI_TIER`,** after its suites and whatever they ended in, beside its compact `junit.xml`, runs `python3 -I -B tools/tiers/results.py --out results.xml JUNIT...` in the job's working directory, from the checkout at the commit it tested, JUNIT every per-suite JUnit file it wrote for that run. Where that checkout has no `tools/tiers/results.py`, a commit from before it, it writes no `results.xml`. Its other outputs and its exit status stay as they are: the command's status never decides the run's.
3. **The deployment:** dev.fabrig.ai runs a build that reads a tier's `results` (`temper/docs/design/protocol/ci-file.md`, 8).
4. **The tier:** then, and not before, since an older build refuses the key, fabrig's `.temper/ci.toml` gives the tier `after` `results = "results"`, landed as any change of the file is.

Until 2 to 4 are applied, `read_ci what=tests` on fabrig's forge reads the compact report, so it answers failed tests and leaves every other case not observed. What can't be checked before they are: that the runner's per-suite files hold every case the tier ran, the real file's size against `answer_bytes`, and the real Forgejo's upload and retention of a second artifact.

## 5. Bounds

- **Temper reads the file** as a run's enumeration (`temper/docs/design/domain/after-landing-runs.md`, 3): the zip whole, within the forge client's `answer_bytes` (1,048,576 bytes stock), its file cut at that bound, a case past the cut not observed. Sorted ids put the cut at the same case for the same results.
- **Nothing is capped here:** the file holds every case, and its size, about the length of each id and 50 bytes more, is the run's.

## 6. Testing

- **The command's tests** sit beside `tools/tiers`' others, as `test_results.py`: outcomes from failure, error, skipped and none; nextest's retries; a case in two inputs; escaping; byte order; an unreadable input's status 1; a usage error's 2.
- **The join:** temper's reader reads a file the command wrote, a fixture of its output kept with the reader's tests (`.config/fixture-readers.toml` naming its reader and generator), to each case's outcome.

## 7. Later

- **The macOS tiers** (`temper/docs/design/testing/macos.md`, 9): their relay could write the same file from GitHub's run; it waits on the relay's keeper.
