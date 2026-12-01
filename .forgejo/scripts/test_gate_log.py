"""Exercise the job-visible log, artifact contents and exit status together."""
import os
from pathlib import Path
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


class GateLogTest(unittest.TestCase):
    def replay(self, raw, code, junit=None):
        with tempfile.TemporaryDirectory() as temp:
            work = Path(temp)
            if junit is not None:
                (work / "junit.xml").write_bytes(junit)
            failed_ids = work / "failed-tests.txt"
            failed_ids.write_bytes(b"gate.default\n")
            child = "import sys; sys.stderr.buffer.write(sys.stdin.buffer.read()); sys.exit(int(sys.argv[1]))"
            result = subprocess.run(
                [sys.executable, "-I", REPORTER, sys.executable, "-c", child, str(code)],
                input=raw, capture_output=True, cwd=work,
                env={**os.environ, "CANDIDATE": "a" * 40, "BASE": "b" * 40},
            )
            self.assertEqual(result.returncode, code, result.stderr)
            self.assertEqual((work / "gate-diagnostics.log").read_bytes(), raw)
            self.assertEqual(failed_ids.read_bytes(), b"gate.default\n")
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
                                compile_report(("clippy", text)))
        self.assertEqual(footer.splitlines()[2:-1], [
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

    def test_repeated_diagnostics_count_before_deduplication(self):
        text = ("error[E0308]: first\n --> src/lib.rs:3:2\n"
                "error: could not compile `library` (lib) due to 1 previous error\n"
                "error[E0308]: repeat at another column\n --> src/lib.rs:3:4\n"
                "error[E0609]: another code\n --> src/lib.rs:3:4\n"
                "warning[E0308]: another level\n --> src/lib.rs:3:4\n"
                "error: could not compile `library` (lib test) due to 2 previous errors\n"
                "error: could not compile `library` (lib) due to 1 previous error\n"
                "error: could not compile `other` due to 1 previous error\n"
                "diagnostics: 3 errors, 1 warning\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text)))
        self.assertEqual(footer.splitlines()[3:-1], [
            "      error[E0308] src/lib.rs:3: first",
            "      error[E0609] src/lib.rs:3: another code",
            "      warning[E0308] src/lib.rs:3: another level",
            "      did not compile: library (lib), library (lib test), other",
        ])

    def test_only_the_first_location_within_three_lines_belongs_to_a_header(self):
        text = ("  error: indented, not a header\n --> ignored.rs:1:2\n"
                "error[E0308]: too far\n= note: a\n= note: b\n= note: c\n --> ignored.rs:3:4\n"
                "error: superseded\nwarning:  third   line  \n= note: a\n= note: b\n"
                "   --> two words.rs:5:6\n   --> ignored.rs:7:8\n")
        _, footer = self.replay(b"", 101, compile_report(("build", text.replace("\n", "\r\n"))))
        self.assertEqual(footer.splitlines()[3:-1], ["      warning two words.rs:5: third line"])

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
                    "      6 not listed: the report keeps only the end of a case's text; "
                    "the gate counted 9 errors, 1 warnings"]),
                ("diagnostics: 1 error, 2 warnings", [
                    "      2 not listed: the report keeps only the end of a case's text; "
                    "the gate counted 1 errors, 2 warnings"]),
                ("diagnostics: 4 errors, 0 warnings", []),
                ("", [])):
            with self.subTest(count_line=count_line):
                text = located_errors(4) + count_line + "\n"
                _, footer = self.replay(b"", 101, compile_report(("build", text)))
                self.assertEqual(footer.splitlines()[7:-1], expected)

    def test_wasm_clippy_names_the_package_list_command(self):
        _, footer = self.replay(b"", 101, compile_report(("clippy-wasm32", located_errors(1)), tag="error"))
        self.assertEqual(footer.splitlines()[2:-1], [
            "ERROR  gate.clippy-wasm32 — exit 101",
            "      error[E0308] src/lib.rs:1: cannot compile",
            "      all of them: cargo clippy --keep-going --target wasm32-unknown-unknown "
            "$(sed -n 's/^[a-z]/-p &/p' .config/gate/wasm32.txt) -- -D warnings",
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

    def test_docs_only(self):
        live, footer = self.replay(b"no-code: 3 files, none a code input: citations only\ncitations: 0 broken in HEAD\n", 0)
        self.assertIn("citations: 0 broken", live)
        self.assertTrue(footer.startswith("PASS ·"))
        self.assertNotIn("checks", footer)


if __name__ == "__main__":
    unittest.main()
