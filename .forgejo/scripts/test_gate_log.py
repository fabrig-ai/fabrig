"""Exercise the job-visible log, artifact contents and exit status together."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from xml.sax.saxutils import escape

REPORTER = Path(__file__).with_name("gate_log.py").resolve()


def compile_report(*cases, tag="failure", message="exit 101"):
    rows = ["<testsuite>"]
    for name, text in cases:
        text = escape(text).replace("\r", "&#13;")
        rows.append(f'<testcase classname="gate" name="{name}">'
                    f'<{tag} message="{message}">{text}</{tag}></testcase>')
    return ("".join(rows) + "</testsuite>").encode("utf-8")


def located_errors(count, file="src/lib.rs", message="cannot compile"):
    return "".join(f"error[E0308]: {message}\n --> {file}:{number}:2\n"
                   for number in range(1, count + 1))


def december_clippy_text():
    opening = """sed: Proposed::Task(ProposalAction::Amend { task: 5, revision: 8, amendment: jig_domain_tasks::Amendment {
306 +                 proposed: Proposed::Task(ProposalAction::Amend { task: 5, revision: 8, amendment: jig_domain_host::Amendment {
    |
    = help: bring the amendment's type into scope
"""
    tail = """
error[E0433]: cannot find module or crate `jig_domain_tasks` in this scope
   --> temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:313:86
    |
313 |                 proposed: Proposed::Task(ProposalAction::Amend { task: 5, amendment: jig_domain_tasks::Amendment {
    |                                                                                      ^^^^^^^^^^^^^^^^ use of unresolved module or unlinked crate `jig_domain_tasks`
    |
    = note: if you wanted to use a crate named `jig_domain_tasks`, add it as a dependency

error[E0433]: cannot find module or crate `jig_domain_tasks` in this scope
   --> temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:316:48
    |
316 |                     rules: jig_domain_tasks::Rules::default(),
    |                            ^^^^^^^^^^^^^^^^ use of unresolved module or unlinked crate `jig_domain_tasks`
    |
    = note: the module must be in scope to name its types

error[E0433]: cannot find module or crate `jig_domain_tasks` in this scope
   --> temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:315:39
    |
315 |                     changes: jig_domain_tasks::Changes::new(),
    |                              ^^^^^^^^^^^^^^^^ use of unresolved module or unlinked crate `jig_domain_tasks`

For more information about this error, try `rustc --explain E0433`.

error[E0609]: no field `core` on type `jig_test_domain::Limits`
   --> jig/tests/one-process/src/world.rs:167:56
    |
167 |         let mut limits = fixtures::store_limits().root.core;
    |                                                        ^^^^ unknown field
    |
    = note: available fields are: `engine`, `connector`, `journal`, `watermark`, `public_watermark`, `routes`

For more information about this error, try `rustc --explain E0609`.

error: items after a test module
    --> temper/crates/temper-engine-domain-forge/src/domain/copy_branch.rs:972:1
     |
 972 | mod tests {
     | ^^^^^^^^^
     |
     = note: `-D clippy::items-after-test-module` implied by `-D warnings`

error[E0063]: missing field `each` in initializer of `jig_domain_contract::ops::Word`
   --> jig/crates/jig-domain-tasks/src/tests/holder_moves.rs:165:16
    |
165 |     let word = Word {
    |                ^^^^ missing `each`

error: could not compile `temper-engine-service-vocabulary` (lib test) due to 3 previous errors
error: could not compile `jig-one-process-world` (lib) due to 1 previous error
error: could not compile `temper-engine-domain-forge` (lib) due to 1 previous error
error: could not compile `jig-domain-tasks` (lib test) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
"""
    pad = "    = note: "
    return opening + pad + " " * (4000 - len(opening + pad + "\n" + tail)) + "\n" + tail


class BuildSummaryTest(unittest.TestCase):
    def summarize(self, raw):
        with tempfile.TemporaryDirectory() as temp:
            log = Path(temp) / 'gate-build.log'
            if raw is not None:
                log.write_bytes(raw)
            result = subprocess.run([sys.executable, '-I', REPORTER, '--build-summary', log],
                                    cwd=temp, capture_output=True, check=True)
            if raw is not None:
                self.assertEqual(log.read_bytes(), raw)
            return result.stdout.decode('utf-8')

    def test_keeps_errors_and_locations_before_later_progress(self):
        raw = (b'   Compiling temper-example\n'
               b'error[E0308]: mismatched types\n --> src/lib.rs:4:9\n  |\n  | expected `u32`\n\n'
               b'warning: build failed, waiting for other jobs to finish...\n'
               + b'   Compiling another package\n' * 200
               + b'error: could not compile `temper-example` (lib test) due to 1 previous error\n')
        summary = self.summarize(raw)
        self.assertIn('gate-build-log', summary)
        self.assertIn('error[E0308]: mismatched types', summary)
        self.assertIn(' --> src/lib.rs:4:9', summary)
        self.assertIn('expected `u32`', summary)
        self.assertIn('could not compile `temper-example`', summary)
        self.assertNotIn('Compiling', summary)

    def test_keeps_build_script_cause(self):
        summary = self.summarize(
            b'error: failed to run custom build command for `temper-example`\n\n'
            b'Caused by:\n  process did not exit successfully (exit status: 101)\n'
            b'  --- stderr\n  build.rs:2:14: missing input\n')
        self.assertIn('failed to run custom build command', summary)
        self.assertIn('Caused by:', summary)
        self.assertIn('build.rs:2:14: missing input', summary)

    def test_bounds_verbose_diagnostics_in_utf8_bytes(self):
        message = ('error: ' + '界' * 800 + '\n').encode('utf-8')
        summary = self.summarize((message + b' --> src/lib.rs:1:2\n') * 50)
        self.assertIn('error: 界', summary)
        self.assertIn(' --> src/lib.rs:1:2', summary)
        self.assertLessEqual(len(summary.encode('utf-8')), 2400)

    def test_falls_back_when_no_cargo_error_was_rendered(self):
        self.assertIn('cargo: command not found', self.summarize(b'bash: cargo: command not found\n'))
        self.assertIn('no diagnostic output', self.summarize(b''))
        self.assertIn('could not read', self.summarize(None))


class GateLogTest(unittest.TestCase):
    def replay(self, raw, code, junit=None, *, failed_ids=b"gate.default\n"):
        with tempfile.TemporaryDirectory() as temp:
            work = Path(temp)
            if junit is not None:
                (work / "junit.xml").write_bytes(junit)
            failed_tests = work / "failed-tests.txt"
            failed_tests.write_bytes(failed_ids)
            child = "import sys; sys.stderr.buffer.write(sys.stdin.buffer.read()); sys.exit(int(sys.argv[1]))"
            result = subprocess.run(
                [sys.executable, "-I", REPORTER, sys.executable, "-c", child, str(code)],
                input=raw, capture_output=True, cwd=work,
                env={**os.environ, "CANDIDATE": "a" * 40, "BASE": "b" * 40},
            )
            self.assertEqual(result.returncode, code, result.stderr)
            self.assertEqual((work / "gate-diagnostics.log").read_bytes(), raw)
            self.assertEqual(failed_tests.read_bytes(), failed_ids)
            if junit is not None:
                self.assertEqual((work / "junit.xml").read_bytes(), junit)
            return result.stdout.decode(), (work / "gate-result.txt").read_text()

    def test_green_budget_warning(self):
        warning = b"gate: default: warning: layer over budget: step 9 CPU s, budget 7 s\n"
        live, footer = self.replay(b"gate: selection: trees jig; 3 of 12 packages\n" +
                                   b"gate: default: green, exit 0, 65 s\n" + warning * 60, 0)
        self.assertIn("aaaaaaaaaaaa", live)
        self.assertIn("3 of 12 packages", live)
        self.assertIn("1m 05s", live)
        self.assertNotIn("over budget", live)
        self.assertIn("WARN  1 distinct warning", footer)
        self.assertIn("9 CPU s, budget 7 s", footer)
        self.assertIn("PASS · 1 check", footer)

    def test_red_assertion_and_skipped_check(self):
        report = b"""<testsuites><testsuite><testcase classname="render" name="size">
            <failure message="test failed">panicked at src/view.rs:41
assertion failed
left: 9
right: 7</failure></testcase></testsuite></testsuites>"""
        live, footer = self.replay(b"gate: default: RED, exit 1, 6 s\ngate: fuzzy: skipped, after default's red\n",
                                   1, report)
        self.assertIn("SKIP  Fuzzy tests", live)
        self.assertIn("render.size", footer)
        self.assertIn("src/view.rs:41", footer)
        self.assertIn("left: 9 right: 7", footer)
        self.assertIn("FAIL ·", footer)

    def test_enforced_budget(self):
        report = b"""<testsuite><testcase classname="gate" name="default">
          <failure message="layer over budget: 16 CPU s, ceiling 12 s"/></testcase></testsuite>"""
        _, footer = self.replay(b"gate: default: RED, exit 1, 90 s\n", 1, report)
        self.assertIn("FAIL  gate.default", footer)
        self.assertIn("16 CPU s, ceiling 12 s", footer)

    def test_all_failed_checks_and_instruction_counts_reach_the_failed_step(self):
        ids = [f"case{i}" for i in range(7)]
        report = ("<testsuite>" + "".join(
            f'<testcase classname="suite" name="{name}"><failure message="failed"/></testcase>'
            for name in ids) + "</testsuite>").encode()
        raw = (b"gate: default: RED, layer instruction growth: a: 118 instructions, at main 90 instructions\n"
               b"  alpha::suite: 118 instructions, +28 instructions, at main 90 instructions\n"
               b"    slow_case: 0.04 wall s, new\n"
               b"    5 more tests\n"
               b"gate: default: warning: layer over budget at main: other\n"
               b"  other::suite: 500 instructions, new\n"
               b"gate: fuzzy: RED, layer over budget: b: 91 instructions, at main 50 instructions\n"
               b"  beta::suite: 91 instructions, new\n")
        _, footer = self.replay(raw, 17, report)
        for name in ids:
            self.assertIn(f"FAIL  suite.{name}", footer)
        self.assertIn("Failed IDs:\ngate.default\n", footer)
        self.assertIn("118 instructions, +28 instructions, at main 90 instructions", footer)
        self.assertIn("beta::suite: 91 instructions, new", footer)
        self.assertNotIn("other::suite", footer)
        self.assertNotIn("slow_case", footer)
        self.assertNotIn("5 more tests", footer)
        self.assertIn("timing context", footer)

    def test_timeout_and_missing_report(self):
        live, footer = self.replay(b"gate: default (head): 299 s, past its wall limit; full stalls io 6%\n"
                                   b"FAULT: worker terminated\n", 42, b"incomplete")
        self.assertIn("past its wall limit", footer)
        self.assertIn("FAULT: worker terminated", footer)

    def test_december_clippy_case(self):
        text = december_clippy_text()
        self.assertEqual(len(text), 4000)
        _, footer = self.replay(b"gate: clippy: RED, exit 101, 6 s\n", 101,
                                compile_report(("clippy", text)), failed_ids=b"gate.clippy\n")
        self.assertEqual(footer.splitlines()[:-1], [
            "Failed IDs:",
            "gate.clippy",
            "FAIL  gate.clippy — exit 101",
            "      error[E0433] temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:313: "
            "cannot find module or crate `jig_domain_tasks` in this scope",
            "      error[E0433] temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:316: "
            "cannot find module or crate `jig_domain_tasks` in this scope",
            "      error[E0433] temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:315: "
            "cannot find module or crate `jig_domain_tasks` in this scope",
            "      error[E0609] jig/tests/one-process/src/world.rs:167: no field `core` on type `jig_test_domain::Limits`",
            "      error temper/crates/temper-engine-domain-forge/src/domain/copy_branch.rs:972: items after a test module",
            "      error[E0063] jig/crates/jig-domain-tasks/src/tests/holder_moves.rs:165: "
            "missing field `each` in initializer of `jig_domain_contract::ops::Word`",
            "      did not compile: temper-engine-service-vocabulary (lib test), jig-one-process-world (lib), "
            "temper-engine-domain-forge (lib), jig-domain-tasks (lib test)",
            "      earlier diagnostics may be missing: the report keeps only a case's last 4000 characters",
            "      all of them: cargo clippy --keep-going --workspace --all-targets -- -D warnings",
        ])
        self.assertLess(len(footer.encode("utf-8")), 5000)

    def test_closing_list_sets_order_codes_and_messages(self):
        text = ("warning: unused\n --> d/x.rs:2:3\n"
                "error[E0433]: no  such   module\n --> src/lib.rs:3:4\n"
                "error: could not compile `library` (lib) due to 1 previous error\n"
                "each diagnostic once, without its source:\n"
                "error[E0433]: no such module\n --> src/lib.rs:3:4\n"
                "warning[dead_code]: unused\n --> d/x.rs:2:3\n"
                "diagnostics: 1 error, 1 warning\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            "      error[E0433] src/lib.rs:3: no such module",
            "      warning[dead_code] d/x.rs:2: unused",
            "      did not compile: library (lib)",
        ])

    def test_closing_list_and_rendering_complete_each_other(self):
        text = ("error[E0308]: bad type\n --> src/lib.rs:3:4\n"
                "error[E0308]: bad type\n --> src/lib.rs:3:4\n"
                "error[E0308]: another message\n --> src/lib.rs:3:5\n"
                "each diagnostic once, without its source:\n"
                "error[E0308]: bad type\n --> src/lib.rs:3:5\n"
                "… 2 more\n"
                "diagnostics: 3 errors, 0 warnings\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            "      error[E0308] src/lib.rs:3: bad type",
            "      error[E0308] src/lib.rs:3: bad type",
            "      error[E0308] src/lib.rs:3: another message",
        ])

    def test_closing_list_matches_a_cut_message_with_or_without_ellipsis(self):
        full = "x" * 160 + " more detail"
        for cut in (full[:160], full[:159] + "…"):
            with self.subTest(cut=cut):
                text = (f"error[E0308]: {full}\n --> src/lib.rs:3:4\n"
                        "each diagnostic once, without its source:\n"
                        f"warning[lint_name]: {cut}\n --> src/lib.rs:3:4\n"
                        "diagnostics: 0 errors, 1 warning\n")
                _, footer = self.replay(b"", 101, compile_report(("build", text)))
                self.assertEqual(footer.splitlines()[3:-1], [
                    "      warning[lint_name] src/lib.rs:3: " + full[:119] + "…",
                ])

    def test_closing_list_example_reports_the_gap(self):
        text = ("each diagnostic once, without its source:\n"
                "error[E0433]: cannot find module or crate `jig_domain_tasks` in this scope\n"
                "   --> temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:313:86\n"
                "warning[dead_code]: unused\n"
                "   --> d/x.rs:2:3\n"
                "… 3 more\n"
                "diagnostics: 4 errors, 1 warnings\n")
        _, footer = self.replay(b"gate: clippy: RED, exit 101, 6 s\n", 101,
                                compile_report(("clippy", text)), failed_ids=b"gate.clippy\n")
        self.assertEqual(footer.splitlines()[:-1], [
            "Failed IDs:",
            "gate.clippy",
            "FAIL  gate.clippy — exit 101",
            "      error[E0433] temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs:313: "
            "cannot find module or crate `jig_domain_tasks` in this scope",
            "      warning[dead_code] d/x.rs:2: unused",
            "      3 not listed: the gate counted 4 errors, 1 warnings",
            "      all of them: cargo clippy --keep-going --workspace --all-targets -- -D warnings",
        ])

    def test_only_exact_diagnostic_keys_are_deduplicated(self):
        text = ("error[E0433]: unresolved\n --> tools.rs:313:2\n"
                "error: could not compile `library` (lib) due to 1 previous error\n"
                "error[E0433]: unresolved\n --> tools.rs:313:2\n"
                "error[E0433]: unresolved\n --> tools.rs:313:4\n"
                "error[E0433]: another message\n --> tools.rs:313:4\n"
                "error[E0609]: another message\n --> tools.rs:313:4\n"
                "warning[E0433]: another message\n --> tools.rs:313:4\n"
                "error: could not compile `library` (lib test) due to 2 previous errors\n"
                "error: could not compile `library` (lib) due to 1 previous error\n"
                "error: could not compile `other` due to 1 previous error\n"
                "diagnostics: 5 errors, 1 warning\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            "      error[E0433] tools.rs:313: unresolved",
            "      error[E0433] tools.rs:313: unresolved",
            "      error[E0433] tools.rs:313: another message",
            "      error[E0609] tools.rs:313: another message",
            "      warning[E0433] tools.rs:313: another message",
            "      did not compile: library (lib), library (lib test), other",
            "      1 not listed: the gate counted 5 errors, 1 warnings",
        ])

    def test_only_the_first_location_within_three_lines_belongs_to_a_header(self):
        text = ("  error: indented, not a header\n --> ignored.rs:1:2\n"
                "error[E0308]: too far\n= note: a\n= note: b\n= note: c\n --> ignored.rs:3:4\n"
                "error: superseded\nwarning:  third   line  \n= note: a\n= note: b\n"
                "   --> two words.rs:5:6\n   --> ignored.rs:7:8\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text.replace("\n", "\r\n"))))
        self.assertEqual(footer.splitlines()[3:-1], ["      warning two words.rs:5: third line"])

    def test_closing_list_gap_includes_reporters_line_limit(self):
        text = ("each diagnostic once, without its source:\n" + located_errors(45) +
                "… 5 more\ndiagnostics: 50 errors, 0 warnings\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            *[f"      error[E0308] src/lib.rs:{number}: cannot compile" for number in range(1, 41)],
            "      10 not listed: the gate counted 50 errors, 0 warnings",
        ])

    def test_counted_gap_includes_reporters_byte_limit(self):
        path = "src/" + "component/" * 10 + "lib.rs"
        text = located_errors(15, path, "界" * 120) + "diagnostics: 17 errors, 0 warnings\n"
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        lines = footer.splitlines()
        diagnostics = [line for line in lines if line.startswith("      error[E0308]")]
        kept = len(diagnostics)
        self.assertGreater(kept, 0)
        self.assertLess(kept, 15)
        self.assertLess(len(footer.encode("utf-8")), 5000)
        self.assertEqual(lines[3:-1], [
            *diagnostics,
            f"      {17 - kept} not listed: the gate counted 17 errors, 0 warnings",
        ])

    def test_diagnostic_line_limit_is_shared_across_cases(self):
        _, footer = self.replay(b"", 101, compile_report(
            ("build", located_errors(60)), ("clippy", located_errors(4))))
        self.assertEqual(footer.splitlines()[3:-1], [
            *[f"      error[E0308] src/lib.rs:{number}: cannot compile" for number in range(1, 41)],
            "      … 20 more",
            "FAIL  gate.clippy — exit 101",
            "      … 4 more",
            "      all of them: cargo clippy --keep-going --workspace --all-targets -- -D warnings",
        ])

    def test_diagnostic_byte_limit_keeps_the_footer_and_counts_omitted_lines(self):
        count = 15
        path = "src/" + "component/" * 10 + "lib.rs"
        message = "界" * 120
        raw = (b"gate: default (head): 299 s, past its wall limit\n"
               b"gate: default: RED, exit 101, 299 s\n")
        _, footer = self.replay(raw, 101, compile_report(("clippy", located_errors(count, path, message + "x"))))
        lines = footer.splitlines()
        diagnostics = [line for line in lines if line.startswith("      error[E0308]")]
        kept = len(diagnostics)
        self.assertGreater(kept, 0)
        self.assertLess(kept, count)
        self.assertEqual(diagnostics, [f"      error[E0308] {path}:{number}: {message[:-1]}…"
                                       for number in range(1, kept + 1)])
        self.assertEqual(lines[:3], ["Failed IDs:", "gate.default", "FAIL  gate.clippy — exit 101"])
        self.assertEqual(lines[3 + kept:-1], [
            f"      … {count - kept} more",
            "      all of them: cargo clippy --keep-going --workspace --all-targets -- -D warnings",
            "default (head): 299 s, past its wall limit",
        ])
        self.assertTrue(lines[-1].startswith("FAIL · 1 check · "))
        size = len(footer.encode("utf-8"))
        self.assertLess(size, 5000)
        self.assertGreaterEqual(size + len(diagnostics[0].encode("utf-8")) + 1, 5000)

    def test_incomplete_count_only_reports_missing_diagnostics(self):
        for count_line, expected in (
                ("diagnostics: 9 errors, 1 warning", [
                    "      6 not listed: the gate counted 9 errors, 1 warnings"]),
                ("diagnostics: 1 error, 4 warnings", [
                    "      1 not listed: the gate counted 1 errors, 4 warnings"]),
                ("diagnostics: 1 error, 2 warnings", []),
                ("diagnostics: 4 errors, 0 warnings", []),
                ("", [])):
            with self.subTest(count_line=count_line):
                text = located_errors(4) + count_line + "\n"
                _, footer = self.replay(b"", 101, compile_report(("build", text)))
                self.assertEqual(footer.splitlines()[7:-1], expected)

    def test_wasm_clippy_names_the_package_list_command(self):
        _, footer = self.replay(b"", 101, compile_report(("clippy-wasm32", located_errors(1)), tag="error"))
        lines = footer.splitlines()[2:-1]
        if shutil.which("sed"):
            command = lines[-1].split("$(", 1)[1].removesuffix(") -- -D warnings")
            args = shlex.split(command)
            with tempfile.TemporaryDirectory() as temp:
                packages = Path(temp) / "wasm32.txt"
                packages.write_text("# whole comment\n\n  indented\nother # inline\n", encoding="utf-8")
                result = subprocess.run(["sed", *args[1:-1], packages], capture_output=True, text=True, check=True)
            self.assertEqual(result.stdout, "-p indented\n-p other\n")
        self.assertEqual(lines, [
            "ERROR  gate.clippy-wasm32 — exit 101",
            "      error[E0308] src/lib.rs:1: cannot compile",
            "      all of them: cargo clippy --keep-going --target wasm32-unknown-unknown "
            r"$(sed -e 's/#.*//' -e 's/^[[:space:]]*\([^[:space:]][^[:space:]]*\).*/-p \1/p'"
            " -n .config/gate/wasm32.txt) -- -D warnings",
        ])

    def test_no_diagnostics_keep_the_excerpt(self):
        text = "panicked at src/view.rs:41\nassertion failed\nleft: 9\nright: 7"
        _, footer = self.replay(b"", 101, compile_report(("clippy", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            "      panicked at src/view.rs:41 assertion failed left: 9 right: 7",
        ])

    def test_malformed_diagnostics_keep_the_excerpt_and_exit(self):
        for malformed in ("error[E0609 broken", "warning[broken", "warning: bad\n --> bad.rs:6:?"):
            with self.subTest(malformed=malformed):
                text = located_errors(2) + malformed + "\n"
                _, footer = self.replay(b"", 17, compile_report(("clippy", text), message="exit 17"))
                self.assertEqual(footer.splitlines()[2:-1], [
                    "FAIL  gate.clippy — exit 17",
                    "      error[E0308]: cannot compile --> src/lib.rs:1:2 "
                    "error[E0308]: cannot compile --> src/lib.rs:2:2",
                ])

    def test_malformed_closing_list_keeps_the_excerpt_and_exit(self):
        for malformed in ("error[E0609]: no location", "error[E0609 broken\n --> src/lib.rs:3:2"):
            with self.subTest(malformed=malformed):
                text = (located_errors(2) + "each diagnostic once, without its source:\n"
                        + malformed + "\ndiagnostics: 3 errors, 0 warnings\n")
                _, footer = self.replay(b"", 17, compile_report(("clippy", text), message="exit 17"))
                self.assertEqual(footer.splitlines()[2:-1], [
                    "FAIL  gate.clippy — exit 17",
                    "      error[E0308]: cannot compile --> src/lib.rs:1:2 "
                    "error[E0308]: cannot compile --> src/lib.rs:2:2",
                ])

    def test_docs_only(self):
        live, footer = self.replay(b"no-code: 3 files, none a code input: citations only\ncitations: 0 broken in HEAD\n", 0)
        self.assertIn("citations: 0 broken", live)
        self.assertTrue(footer.startswith("PASS ·"))
        self.assertNotIn("checks", footer)


if __name__ == "__main__":
    unittest.main()
