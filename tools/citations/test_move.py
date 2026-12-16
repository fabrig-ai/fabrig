"""Regression checks for document moves, on small repositories built per test."""
from datetime import datetime, timezone
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import unittest

MOVER = Path(__file__).with_name("move.py").resolve()
CHECKER = Path(__file__).with_name("citations.py").resolve()
DESIGN = "skein/docs/design"
ALLOW = "tools/citations/allow.txt"
SPLIT_A = "temper/docs/design/a.md"
SPLIT_B = "temper/docs/design/b.md"
A = f"{DESIGN}/a.md"
B = f"{DESIGN}/b.md"
DOC = "# a\n\n## 1. One\n\nText.\n\n## 2. Two\n\n### 2.1 Part\n\nText.\n"


class Moves(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="citations-move-test-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        # Commit identity is local test data, never read from the environment.
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "test")
        self.write(A, DOC)
        self.write(B, "# b\n\n## 3. Three\n\nAs `a.md`, 2.1 says.\n")
        self.commit("base")

    def git(self, *args):
        return subprocess.run(("git", *args), cwd=self.root, check=True, capture_output=True, text=True).stdout

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def read(self, rel):
        return (self.root / rel).read_text(encoding="utf-8")

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-qm", message)

    def move(self, mapping, *args, env=None):
        self.write("move.map", mapping)
        return subprocess.run((sys.executable, "-I", "-B", str(MOVER), "move.map", *args),
                              cwd=self.root, capture_output=True, text=True, env=env)

    def apply(self, mapping):
        result = self.move(mapping)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.git("diff", "--name-only"), "", "all changes must be staged")
        return result

    def clean_check(self):
        self.commit("move")
        result = subprocess.run((sys.executable, "-I", "-B", str(CHECKER), "--all"),
                                cwd=self.root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("0 broken", result.stderr)

    def snapshot(self):
        return {p.relative_to(self.root).as_posix(): p.read_bytes() for p in self.root.rglob("*")
                if p.is_file() and ".git" not in p.parts and p.name != "move.map"}

    def test_document_styles_and_companions(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n**Not yet:** 2.1: waiting.\n")
        self.write(f"{DESIGN}/a.execution.md", "# execution\n\nSee `a.md`, 1.\n")
        self.write(B, "# b\n\nSee `./a.md`, 2.1; `skein/docs/design/a.md`, 1; `/skein/docs/design/a.md`, 2.\n")
        self.write("jig/docs/design/b.md", "# b\n\nskein's `a.md`, 2.1.\n")
        self.write("skein/crates/k/src/lib.rs", "//! See docs/design/a.md, 2.1.\n")
        self.commit("sources")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertIn("Rewrote", result.stdout)
        self.assertEqual(self.read(B), "# b\n\nSee `./sub/a.md`, 2.1; `skein/docs/design/sub/a.md`, 1; `/skein/docs/design/sub/a.md`, 2.\n")
        self.assertEqual(self.read("jig/docs/design/b.md"), "# b\n\nskein's `sub/a.md`, 2.1.\n")
        self.assertEqual(self.read("skein/crates/k/src/lib.rs"), "//! See docs/design/sub/a.md, 2.1.\n")
        self.assertTrue((self.root / f"{DESIGN}/sub/a.status.md").exists())
        self.assertTrue((self.root / f"{DESIGN}/sub/a.execution.md").exists())
        self.clean_check()

    def test_directory_moves_binary_and_links(self):
        self.write(f"{DESIGN}/assets/page.html", "<p>page</p>\n")
        (self.root / f"{DESIGN}/assets/data.bin").write_bytes(b"\x00\xff\x01")
        self.write(B, "# b\n\n[page](assets/page.html?x=1#part)\n")
        self.commit("assets")
        self.apply(f"{DESIGN}/assets/ -> {DESIGN}/web/assets/\n")
        self.assertEqual(self.read(B), "# b\n\n[page](web/assets/page.html?x=1#part)\n")
        self.assertEqual((self.root / f"{DESIGN}/web/assets/data.bin").read_bytes(), b"\x00\xff\x01")
        self.clean_check()

    def test_directory_moves_into_temper_docs_with_assets_and_citations(self):
        old, new = "temper/docs/help", "temper/crates/temper-docs/help"
        citing = "temper/docs/guide.md"
        self.write(SPLIT_A, DOC)
        self.write(f"{old}/a.md", "# Help\n\nSee `../design/a.md`, 2.1.\n\n[Data](examples/data.json)\n")
        self.write(f"{old}/examples/data.json", '{"example": true}\n')
        self.write(citing, f"# Guide\n\n[Root]({old}/a.md)\n\n[Tree](docs/help/a.md)\n\n[Relative](./help/a.md)\n")
        self.commit("help pages")

        self.apply(f"{old}/ -> {new}/\n")
        self.assertEqual(self.git("ls-files", "--", old), "")
        self.assertEqual(self.read(f"{new}/examples/data.json"), '{"example": true}\n')
        self.assertEqual(self.read(f"{new}/a.md"),
                         "# Help\n\nSee `../../../docs/design/a.md`, 2.1.\n\n[Data](examples/data.json)\n")
        self.assertEqual(self.read(citing),
                         f"# Guide\n\n[Root]({new}/a.md)\n\n[Tree](crates/temper-docs/help/a.md)\n"
                         "\n[Relative](../crates/temper-docs/help/a.md)\n")
        self.clean_check()

    def test_a_setup_moves_into_its_package_and_keeps_its_link(self):
        old = "temper/docs/development/qa/setups/a/README.md"
        new = "temper/crates/temper-qa-tool/setups/a/README.md"
        self.write(SPLIT_A, DOC)
        self.write(old, "# Setup\n\n[Details](../../../../design/a.md)\n")
        self.commit("setup instructions")

        self.apply(f"{old} -> {new}\n")
        self.assertFalse((self.root / old).exists())
        self.assertEqual(self.read(new), "# Setup\n\n[Details](../../../../docs/design/a.md)\n")
        self.clean_check()

    def test_document_moves_between_docs_and_temper_docs(self):
        old, new = "temper/docs", "temper/crates/temper-docs"
        self.write(f"{old}/x.md", "# X\n")
        self.write(f"{new}/y.md", "# Y\n")
        self.commit("document sources")

        self.apply(f"{old}/x.md -> {new}/x.md\n{new}/y.md -> {old}/y.md\n")
        self.assertFalse((self.root / f"{old}/x.md").exists())
        self.assertFalse((self.root / f"{new}/y.md").exists())
        self.assertEqual(self.read(f"{new}/x.md"), "# X\n")
        self.assertEqual(self.read(f"{old}/y.md"), "# Y\n")
        self.clean_check()

    def test_section_subsections_level_and_order(self):
        self.write(A, "# a\n\n## 1. One\n\nKeep.\n\n## 2. Two\n\n### 2.1 Part\n\n#### Aside\n\nBody.\n\n```md\n## 9. Not a heading\n```\n\n### 2.2 Other\n\nEnd.\n")
        self.commit("sections")
        self.apply(f"{A} 2.1 -> {DESIGN}/web/new.md 1\ntitle {DESIGN}/web/new.md: New\n")
        self.assertEqual(self.read(f"{DESIGN}/web/new.md"), "# New\n\n## 1. Part\n\n### Aside\n\nBody.\n\n```md\n## 9. Not a heading\n```\n")
        self.assertEqual(self.read(A), "# a\n\n## 1. One\n\nKeep.\n\n## 2. Two\n\n### 2.2 Other\n\nEnd.\n")
        self.assertEqual(self.read(B), "# b\n\n## 3. Three\n\nAs `web/new.md`, 1 says.\n")
        self.clean_check()

    def test_renumber_and_status_forms(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n**Not yet:** 2.1: waiting. 1: another.\n\n- **2:** waiting.\n")
        self.commit("status")
        self.apply(f"{A} 2 -> {A} 4\n")
        self.assertEqual(self.read(A), DOC.replace("## 2. Two", "## 4. Two").replace("### 2.1 Part", "### 4.1 Part"))
        self.assertEqual(self.read(f"{DESIGN}/a.status.md"), "# status\n\n**Not yet:** 4.1: waiting. 1: another.\n\n- **4:** waiting.\n")
        self.assertIn("`a.md`, 4.1", self.read(B))
        self.clean_check()

    def test_bare_sections_both_directions(self):
        self.write(A, "# a\n\n## 1. One\n\nSee section 2.1.\n\n## 2. Two\n\nSee section 1.\n\n### 2.1 Part\n\nSee section 2.\n")
        self.commit("bare")
        self.apply(f"{A} 2 -> {DESIGN}/sub/new.md 4\ntitle {DESIGN}/sub/new.md: New\n")
        self.assertEqual(self.read(A), "# a\n\n## 1. One\n\nSee `sub/new.md`, section 4.1.\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/new.md"), "# New\n\n## 4. Two\n\nSee `../a.md`, section 1.\n\n### 4.1 Part\n\nSee section 4.\n")
        self.clean_check()

    def test_relative_citation_in_moved_text(self):
        self.write(A, DOC + "\nAs `b.md`, 3 says.\n")
        self.commit("relative")
        self.apply(f"{A} 2 -> {DESIGN}/sub/new.md 4\ntitle {DESIGN}/sub/new.md: New\n")
        self.assertIn("`../b.md`, 3", self.read(f"{DESIGN}/sub/new.md"))
        self.clean_check()

    def test_most_specific_section_wins(self):
        self.write(A, DOC + "\n### 2.2 Extra\n\nRest.\n")
        self.commit("nested")
        self.apply(f"{A} 2 -> {DESIGN}/new.md 4\n{A} 2.1 -> {DESIGN}/other.md 1\ntitle {DESIGN}/new.md: New\ntitle {DESIGN}/other.md: Other\n")
        self.assertEqual(self.read(f"{DESIGN}/new.md"), "# New\n\n## 4. Two\n\n### 4.2 Extra\n\nRest.\n")
        self.assertEqual(self.read(f"{DESIGN}/other.md"), "# Other\n\n## 1. Part\n\nText.\n")
        self.assertIn("`other.md`, 1", self.read(B))
        self.clean_check()

    def test_insert_among_existing_siblings(self):
        self.write(B, "# b\n\n## 3. Three\n\n### 3.1 First\n\nFirst.\n\n### 3.4 Last\n\nLast.\n\n## 5. Five\n")
        self.commit("siblings")
        self.apply(f"{A} 2.1 -> {B} 3.2\n")
        self.assertEqual(self.read(B), "# b\n\n## 3. Three\n\n### 3.1 First\n\nFirst.\n\n### 3.2 Part\n\nText.\n### 3.4 Last\n\nLast.\n\n## 5. Five\n")
        self.clean_check()

    def test_split_citation_is_rewritten(self):
        self.write(B, "# b\n\nSee `a.md`, sections 1 and 2.1.\n")
        self.commit("split")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertNotIn("split citation", result.stdout)
        self.assertEqual(self.read(B), "# b\n\nSee `a.md`, section 1, and `new.md`, section 4.1.\n")
        self.clean_check()

    def test_ambiguous_bare_section_defaults_to_self(self):
        self.write(B, "# b\n\n## 1. Own\n\nSee [a](a.md); section 1.\n")
        self.commit("ambiguous")
        result = self.move(f"{A} 1 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("ambiguous bare section", result.stdout)
        self.assertIn("Possessive rule decided 1 bare references:", result.stdout)
        self.assertNotIn("Wrong:", result.stdout)
        self.assertEqual(self.read(B), "# b\n\n## 1. Own\n\nSee [a](a.md); section 1.\n")
        self.clean_check()

    def test_link_anchor_and_equal_label(self):
        self.write(B, "# b\n\n[a.md](a.md#21-part) and [part](a.md?view=1#21-part).\n")
        self.commit("anchors")
        self.apply(f"{A} 2.1 -> {DESIGN}/new.md 1\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n[new.md](new.md#1-part) and [part](new.md?view=1#1-part).\n")
        self.clean_check()

    def test_wrapped_prose_and_comment_coordinates(self):
        self.write(B, "# b\n\n  See `a.md`, sections\n    2.1 and\n    2.\n")
        self.write("skein/crates/k/src/lib.rs", "fn f() {} // See docs/design/a.md, 2.1.\n//! See `docs/design/a.md`, sections\n//!   2.1 and 2.\n")
        self.commit("wrapped")
        self.apply(f"{A} 2 -> {A} 4\n")
        self.assertEqual(self.read(B), "# b\n\n  See `a.md`, sections\n    4.1 and\n    4.\n")
        self.assertEqual(self.read("skein/crates/k/src/lib.rs"), "fn f() {} // See docs/design/a.md, 4.1.\n//! See `docs/design/a.md`, sections\n//!   4.1 and 4.\n")
        self.clean_check()

    def test_allow_entries_globs_and_code_names(self):
        self.write("tools/citations/allow.txt", f"{A} {A} 2.1 # a label\n{DESIGN}/*.md {A} # a glob\n")
        self.write(".github/workflows/check.yml", f"path: {A}\n")
        (self.root / "names.bin").write_bytes(b"\x00\xff\n" + A.encode() + b"\n")
        self.write("skein/crates/k/src/lib.rs", f'const PATH: &str = "{A}"; // See {A}, 2.1.\n'
                   'const DOC: &str = include_str!("../../../../docs/design/a.md");\n')
        self.write("skein/docs/plan/p.md", f"See {A}.\n")
        self.write("skein/docs/development/2026-01-01.md", f"See docs/design/a.md.\n")
        self.commit("advisories")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertIn("glob matches a moved path", result.stdout)
        self.assertIn(".github/workflows/check.yml:1: name in code", result.stdout)
        self.assertIn("names.bin:2: name in code", result.stdout)
        self.assertIn("skein/crates/k/src/lib.rs:1: name in code", result.stdout)
        self.assertIn("skein/crates/k/src/lib.rs:2: name in code", result.stdout)
        self.assertNotIn("skein/docs/plan/p.md", result.stdout)
        self.assertNotIn("skein/docs/development/2026-01-01.md", result.stdout)
        self.assertEqual(self.read("tools/citations/allow.txt"), f"{DESIGN}/sub/a.md {DESIGN}/sub/a.md 2.1 # a label\n{DESIGN}/*.md {DESIGN}/sub/a.md # a glob\n")
        self.clean_check()

    def allow_split(self, target, reason, first="Text.", second="An example names `missing.md`.", file=SPLIT_A):
        self.write(SPLIT_A, f"# a\n\n## 1. One\n\n{first}\n\n## 2. Two\n\n{second}\n")
        self.write(ALLOW, f"{file} {target} # {reason}\n")
        self.commit("exception source")
        return f"{SPLIT_A} 2 -> {SPLIT_B} 1\ntitle {SPLIT_B}: B\n"

    def test_allow_moves_with_its_only_finding(self):
        mapping = self.allow_split("missing.md", "an example")
        result = self.apply(mapping)
        self.assertEqual(self.read(ALLOW), f"{SPLIT_B} missing.md # an example\n")
        self.assertIn("Rewrote 1 citations and 0 bare numbers in 1 files.", result.stdout)
        self.clean_check()

    def test_allow_copies_when_an_excused_finding_stays(self):
        mapping = self.allow_split("missing.md", "an example", first="Another `missing.md` example.")
        before = self.snapshot()
        preview = self.move(mapping, "--dry-run")
        self.assertEqual(preview.returncode, 0, preview.stdout + preview.stderr)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.git("diff", "--cached", "--name-only"), "")
        self.assertEqual(self.apply(mapping).stdout, preview.stdout)
        self.assertEqual(self.read(ALLOW), f"{SPLIT_A} missing.md # an example\n{SPLIT_B} missing.md # an example\n")
        self.assertIn("Rewrote 1 citations and 0 bare numbers in 1 files.", preview.stdout)
        self.clean_check()

    def test_allow_wildcard_matches_findings_with_different_targets(self):
        mapping = self.allow_split("*", "examples", first="An example names `other.md`.")
        self.apply(mapping)
        self.assertEqual(self.read(ALLOW), f"{SPLIT_A} * # examples\n{SPLIT_B} * # examples\n")
        self.clean_check()

    def test_allow_glob_reports_a_finding_that_leaves_its_scope(self):
        pattern = "temper/docs/design/a*.md"
        mapping = self.allow_split("missing.md", "an example", file=pattern)
        result = self.apply(mapping)
        self.assertEqual(self.read(ALLOW), f"{pattern} missing.md # an example\n")
        self.assertIn(f"By hand:\n  {ALLOW}:1: excused finding moves outside glob: {pattern}", result.stdout)
        self.assertIn("Rewrote 0 citations and 0 bare numbers in 0 files.", result.stdout)

    def test_allow_does_not_follow_a_finding_removed_by_a_retitle(self):
        mapping = self.allow_split("missing.md", "an example", second="Text.")
        self.write(SPLIT_A, self.read(SPLIT_A).replace("## 2. Two", "## 2. `missing.md`"))
        self.commit("example in heading")
        self.apply(mapping + f"heading {SPLIT_B} 1: Two\n")
        self.assertEqual(self.read(ALLOW), f"{SPLIT_A} missing.md # an example\n")
        self.assertIn("## 1. Two", self.read(SPLIT_B))
        self.clean_check()

    def test_cross_document_status_entries_follow_labels(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n**Not yet:** 2.1: waiting.\n")
        self.commit("status")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(result.stdout.count("moved status entry"), 1)
        self.assertEqual(self.read(f"{DESIGN}/a.status.md"), "# status\n\nNo gap.\n")
        self.assertTrue(self.read(f"{DESIGN}/new.status.md").endswith("**Not yet:** 4.1: waiting.\n"))
        self.clean_check()

    def test_simultaneous_document_swap(self):
        self.apply(f"{A} -> {B}\n{B} -> {A}\n")
        self.assertEqual(self.read(B), DOC)
        self.assertIn("`b.md`, 2.1", self.read(A))
        self.clean_check()

    def test_simultaneous_section_swap(self):
        self.apply(f"{A} 1 -> {A} 2\n{A} 2 -> {A} 1\n")
        self.assertEqual(self.read(A), "# a\n\n## 1. Two\n\n### 1.1 Part\n\nText.\n## 2. One\n\nText.\n")
        self.assertIn("`a.md`, 1.1", self.read(B))
        self.clean_check()

    def test_dry_run_matches_apply_and_changes_nothing(self):
        mapping = f"{A} -> {DESIGN}/sub/a.md\n"
        before = self.snapshot()
        (self.root / A).touch()
        index = (self.root / ".git/index").read_bytes()
        result = self.move(mapping, "--dry-run")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / ".git/index").read_bytes(), index)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=no"), "")
        applied = self.apply(mapping)
        self.assertEqual(applied.stdout, result.stdout)
        self.clean_check()

    def test_local_anchors_follow_both_text_and_heading(self):
        self.write(A, "# a\n\n## 1. One\n\n[part](#21-part)\n\n## 2. Two\n\n### 2.1 Part\n\n[one](#1-one) and [two](#2-two).\n")
        self.commit("local anchors")
        self.apply(f"{A} 2 -> {DESIGN}/sub/new.md 4\ntitle {DESIGN}/sub/new.md: New\n")
        self.assertEqual(self.read(A), "# a\n\n## 1. One\n\n[part](sub/new.md#41-part)\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/new.md"), "# New\n\n## 4. Two\n\n### 4.1 Part\n\n[one](../a.md#1-one) and [two](#4-two).\n")
        self.clean_check()

    def test_repeated_comment_text_has_physical_coordinates(self):
        self.write("skein/crates/k/src/lib.rs",
                   'const S: &str = " See docs/design/a.md, 2.1."; // See docs/design/a.md, 2.1.\n')
        self.commit("comment")
        self.apply(f"{A} 2 -> {A} 4\n")
        self.assertEqual(self.read("skein/crates/k/src/lib.rs"),
                         'const S: &str = " See docs/design/a.md, 4.1."; // See docs/design/a.md, 4.1.\n')
        self.clean_check()

    def test_cross_tree_owner_and_root_fallback(self):
        self.write("jig/docs/design/t.md", DOC)
        self.write(f"{DESIGN}/sub/owner.md", "# b\n\njig's `t.md`, 2.1, and its `t.md`, 1.\n")
        self.commit("owners")
        self.apply(f"jig/docs/design/t.md -> {DESIGN}/new.md\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/owner.md"), f"# b\n\njig's `{DESIGN}/new.md`, 2.1, and its `{DESIGN}/new.md`, 1.\n")
        self.clean_check()

    def test_directory_and_more_specific_file_override(self):
        self.write(f"{DESIGN}/sub/t.md", DOC)
        self.write(B, "# b\n\nSee `sub/t.md`, 1.\n")
        self.commit("directory")
        self.apply(f"{DESIGN}/sub/ -> {DESIGN}/web/\n{DESIGN}/sub/t.md -> {DESIGN}/other/t.md\n")
        self.assertEqual(self.read(B), "# b\n\nSee `other/t.md`, 1.\n")
        self.clean_check()

    def test_missing_terminal_newline_still_inserts_a_heading(self):
        self.write(B, "# b\n\n## 3. Three\n\nBody.")
        self.commit("newline")
        self.apply(f"{A} 2.1 -> {B} 4\n")
        self.assertEqual(self.read(B), "# b\n\n## 3. Three\n\nBody.\n## 4. Part\n\nText.\n")
        self.clean_check()

    def test_by_step_status_labels_are_not_renumbered(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\nBy step:\n\n- **2:** waiting.\n\nSee section 2.1.\n")
        self.commit("step labels")
        self.apply(f"{A} 2 -> {A} 4\n")
        self.assertEqual(self.read(f"{DESIGN}/a.status.md"), "# status\n\nBy step:\n\n- **2:** waiting.\n\nSee section 4.1.\n")
        self.clean_check()

    def test_companion_conflicts_in_either_map_order(self):
        status = f"{DESIGN}/a.status.md"
        self.write(status, "# status\n")
        self.commit("status")
        moves = [f"{A} -> {DESIGN}/sub/a.md", f"{status} -> {DESIGN}/other.status.md"]
        before = self.snapshot()
        for mapping in (moves, list(reversed(moves))):
            result = self.move("\n".join(mapping))
            self.assertEqual(result.returncode, 2)
            self.assertIn("conflicting companion move", result.stderr)
            self.assertEqual(self.snapshot(), before)

    def test_late_git_failure_restores_contents_and_index(self):
        mapping = f"{A} -> {DESIGN}/sub/a.md\n{B} 3 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n"
        self.write("move.map", mapping)
        before, index = self.snapshot(), self.git("write-tree")
        script = """import runpy, subprocess, sys
module = runpy.run_path(sys.argv[1])
state = module['main'].__globals__
real_git = state['git']
def fail_add(*args):
    if args[0] == 'add':
        raise subprocess.CalledProcessError(1, ['git', *args], stderr='injected add failure')
    return real_git(*args)
state['git'] = fail_add
sys.exit(module['main'](['move.map']))
"""
        result = subprocess.run((sys.executable, "-I", "-B", "-c", script, str(MOVER)),
                                cwd=self.root, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("injected add failure", result.stderr)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.git("write-tree"), index)
        self.assertFalse((self.root / f"{DESIGN}/sub").exists())

    def test_directory_destinations_cannot_merge(self):
        self.write(f"{DESIGN}/x/first.md", DOC)
        self.write(f"{DESIGN}/y/second.md", DOC)
        self.commit("directories")
        before = self.snapshot()
        for mapping, error in (
            (f"{DESIGN}/x/ -> {DESIGN}/y/", "destination exists"),
            (f"{DESIGN}/x/ -> {DESIGN}/new/\n{DESIGN}/y/ -> {DESIGN}/new/", "two directory sources"),
        ):
            result = self.move(mapping)
            self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
            self.assertIn(error, result.stderr)
            self.assertEqual(self.snapshot(), before)
        self.clean_check()

    def test_directory_swap_applies_together(self):
        self.write(f"{DESIGN}/x/first.md", DOC)
        self.write(f"{DESIGN}/y/second.md", DOC)
        self.write(B, "# b\n\nSee `x/first.md`, 2, and [second](y/second.md).\n")
        self.commit("directories")
        self.apply(f"{DESIGN}/x/ -> {DESIGN}/y/\n{DESIGN}/y/ -> {DESIGN}/x/\n")
        self.assertEqual(self.read(B), "# b\n\nSee `y/first.md`, 2, and [second](x/second.md).\n")
        self.clean_check()

    def test_line_endings_and_non_utf8_bytes_are_preserved(self):
        raw = DOC.replace("\n", "\r\n").encode() + b"\r\nOpaque: \xff.\r\n"
        (self.root / A).write_bytes(raw)
        self.commit("bytes")
        self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual((self.root / f"{DESIGN}/sub/a.md").read_bytes(), raw)
        self.clean_check()

    def test_unaffected_readings_are_left_alone(self):
        self.write(f"{DESIGN}/keep.md", DOC)
        self.write(f"{DESIGN}/other.md", "# other\n\nSee [keep](keep.md); section 2.1.\n")
        self.commit("unaffected")
        self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(f"{DESIGN}/other.md"), "# other\n\nSee [keep](keep.md); section 2.1.\n")
        self.clean_check()

    def test_status_citation_keeps_status_target(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\nNo gaps.\n")
        self.write(B, "# b\n\nSee `a.status.md`, section 2.1.\n")
        self.commit("status target")
        self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(B), "# b\n\nSee `sub/a.status.md`, section 2.1.\n")
        self.clean_check()

    def test_untracked_markdown_is_not_a_resolution_candidate(self):
        self.write(f"{DESIGN}/tracked/t.md", DOC)
        self.write(B, "# b\n\nSee `t.md`, 2.1.\n")
        self.commit("tracked")
        self.write(f"{DESIGN}/untracked/t.md", "# untracked\n\n## 9. Nine\n")
        self.apply(f"{DESIGN}/tracked/t.md -> {DESIGN}/new.md\n")
        self.assertEqual(self.read(B), "# b\n\nSee `new.md`, 2.1.\n")
        (self.root / f"{DESIGN}/untracked/t.md").unlink()
        self.clean_check()

    def test_list_target_and_sentence_antecedent_bare_sections(self):
        self.write(B, "# b\n\n- **`a.md`:** See section 2.1.\n\nSee [a](a.md); section 2.1.\n")
        self.commit("antecedents")
        self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n- **`a.md`:** See `new.md`, section 4.1.\n\nSee [a](a.md); `new.md`, section 4.1.\n")
        self.clean_check()

    def test_encoded_anchor_and_html_heading_text(self):
        self.write(A, DOC.replace("2.1 Part", "2.1 Café &amp; cake"))
        self.write(B, "# b\n\n[part](a.md#21-caf%C3%A9--cake).\n")
        self.commit("encoded anchor")
        self.apply(f"{A} 2.1 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n[part](new.md#4-caf%C3%A9--cake).\n")
        self.clean_check()

    def test_allow_targets_with_multiple_candidate_documents(self):
        self.write("tools/citations/allow.txt", f"{B} {A}|{B} 2.1 # shared target\n")
        self.commit("allow candidates")
        self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read("tools/citations/allow.txt"), f"{B} {DESIGN}/sub/a.md|{B} 2.1 # shared target\n")
        self.clean_check()

    def test_anchor_slug_uses_visible_heading_text(self):
        self.write(A, DOC.replace("2.1 Part", "2.1 `Value<T>` and _other_"))
        self.write(B, "# b\n\n[part](a.md#21-valuet-and-other).\n")
        self.commit("heading markup")
        self.apply(f"{A} 2.1 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n[part](new.md#4-valuet-and-other).\n")
        self.clean_check()

    def injected_move(self, mapping, override, *args):
        self.write("move.map", mapping)
        script = '''import runpy, sys
state = runpy.run_path(sys.argv[1])['main'].__globals__
exec(sys.argv[2], state)
sys.exit(state['main'](['move.map', *sys.argv[3:]]))
'''
        return subprocess.run((sys.executable, "-I", "-B", "-c", script, str(MOVER), override, *args),
                              cwd=self.root, capture_output=True, text=True)

    def test_section_becomes_document_preamble_and_promoted_subsections(self):
        self.write(A, "# a\n\n## 1. One\n\nKeep.\n\n## 2. Two\n\nOpening text.\n\n### 2.1 Part\n\n#### 2.1.1 Detail\n\nBody.\n")
        self.write(B, "# b\n\n`a.md`, 2; `a.md`, 2.1; `a.md`, 2.1.1.\n")
        self.commit("preamble")
        self.apply(f"{A} 2 -> {DESIGN}/sub/new.md\ntitle {DESIGN}/sub/new.md: The C# client\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/new.md"), "# The C# client\n\nOpening text.\n\n## 1. Part\n\n### 1.1 Detail\n\nBody.\n")
        self.assertEqual(self.read(B), "# b\n\n`sub/new.md`; `sub/new.md`, 1; `sub/new.md`, 1.1.\n")
        self.assertTrue(self.read(f"{DESIGN}/sub/new.status.md").endswith("\n\nNo gap.\n"))
        self.clean_check()

    def test_explicit_date_sets_status_header_and_composes_with_dry_run(self):
        new = f"{DESIGN}/new.md"
        mapping = f"{A} 2 -> {new}\ntitle {new}: New\n"
        date = "2026-01-02"
        before = self.snapshot()
        dry = self.move(mapping, "--dry-run", "--date", date)
        self.assertEqual(dry.returncode, 0, dry.stdout + dry.stderr)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.git("diff", "--cached", "--name-only"), "")
        applied = self.move(mapping, "--date", date)
        self.assertEqual(applied.returncode, 0, applied.stdout + applied.stderr)
        self.assertEqual(dry.stdout, applied.stdout)
        self.assertIn(f"\n{date}. Where the tree", self.read(f"{DESIGN}/new.status.md"))

    def test_default_status_date_is_today_in_utc(self):
        new = f"{DESIGN}/new.md"
        before = datetime.now(timezone.utc).date().isoformat()
        self.apply(f"{A} 2 -> {new}\ntitle {new}: New\n")
        after = datetime.now(timezone.utc).date().isoformat()
        self.assertIn(self.read(f"{DESIGN}/new.status.md").splitlines()[2][:10], (before, after))

    def test_malformed_date_is_a_usage_error_without_changes(self):
        new = f"{DESIGN}/new.md"
        mapping = f"{A} 2 -> {new}\ntitle {new}: New\n"
        before = self.snapshot()
        for date in ("2026-1-02", "2026-02-29"):
            with self.subTest(date=date):
                result = self.move(mapping, "--date", date)
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn("YYYY-MM-DD", result.stderr)
                self.assertEqual(self.snapshot(), before)
                self.assertEqual(self.git("diff", "--cached", "--name-only"), "")

    def test_bare_dotted_numbers_and_exclusions(self):
        self.write(A, "# a\n\n## 1. One\n\nEligible (2.1), as 2.1's rule says.\n"
                   "Literal `2.1`, [label](https://example.invalid/2.1), https://example.invalid/2.1, "
                   "v2.1, 2.1-rc, 2.1 ms, 2.1%, 2026-02-01, and (2).\n\n"
                   "```md\n(2.1)\n```\n\n## 2. Two\n\n### 2.1 Part\n\nOwn (2.1).\n")
        self.commit("own dotted references")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertIn("3 bare numbers", result.stdout)
        self.assertIn("Eligible (`new.md`, 1), as `new.md`, 1's rule says.", self.read(A))
        self.assertIn("Literal `2.1`, [label](https://example.invalid/2.1), https://example.invalid/2.1, v2.1, 2.1-rc, 2.1 ms, 2.1%, 2026-02-01, and (2).", self.read(A))
        self.assertIn("```md\n(2.1)\n```", self.read(A))
        self.assertTrue(self.read(f"{DESIGN}/new.md").endswith("Own (1).\n"))
        self.clean_check()

    def test_bare_dotted_range_and_list_split(self):
        self.write(A, "# a\n\n## 1. One\n\nThe live trial (2.1 to 2.3), as 2.1 and 2.3 say.\n\n"
                   "## 2. Two\n\n### 2.1 First\n\n### 2.2 Middle\n\n### 2.3 Last\n")
        self.commit("dotted ranges")
        self.apply(f"{A} 2 -> {DESIGN}/trial.md\n{A} 2.2 -> {DESIGN}/middle.md 1\n"
                   f"title {DESIGN}/trial.md: Trial\ntitle {DESIGN}/middle.md: Middle\n")
        self.assertIn("The live trial (`trial.md`, 1, and `middle.md`, 1, and `trial.md`, 3), as `trial.md`, 1 and 3 say.", self.read(A))
        self.clean_check()

    def test_ranges_expand_all_middle_headings_and_keep_joiners(self):
        self.write(A, "# a\n\n## 2. Two\n\n### 2.1 First\n\n### 2.2 Middle\n\n### 2.3 Last\n")
        self.write(B, "# b\n\n`a.md`, 2.1 to 2.3; `a.md`, 2.1–2.3; `a.md`, 2.1-2.3.\n")
        self.commit("range middle")
        mapping = f"{A} 2.2 -> {DESIGN}/new.md 1\ntitle {DESIGN}/new.md: New\n"
        broken = self.injected_move(mapping, "Plan.numbers_to_rewrite = lambda self, cite, tree: list(cite.numbers)", "--dry-run")
        self.assertEqual(broken.returncode, 1, broken.stdout + broken.stderr)
        self.assertIn("Wrong:", broken.stdout)
        self.assertIn(f"{DESIGN}/new.md 1", broken.stdout)
        self.apply(mapping)
        part = "`a.md`, 2.1, and `new.md`, 1, and `a.md`, 2.3"
        self.assertEqual(self.read(B), f"# b\n\n{part}; {part}; {part}.\n")
        self.clean_check()

    def test_split_range_drops_whole_document_number(self):
        self.write(A, "# a\n\n## 5. Packages\n\nText.\n\n## 6. Six\n\n## 7. Seven\n")
        self.write(B, "# b\n\n`a.md`, 5 to 7.\n")
        self.commit("whole range member")
        self.apply(f"{A} 5 -> {DESIGN}/build/packages.md\ntitle {DESIGN}/build/packages.md: Packages\n"
                   f"{A} -> {DESIGN}/build/README.md\n")
        self.assertEqual(self.read(B), "# b\n\n`build/packages.md` and `build/README.md`, 6 to 7.\n")
        self.clean_check()

    def test_inserted_path_does_not_steal_later_antecedent(self):
        self.write(A, "# a\n\n`c.md` keeps the store, as section 3 says, and as section 7 says.\n\n## 3. Three\n")
        self.write(B, "# b\n\n## 7. Seven in b\n")
        self.write(f"{DESIGN}/c.md", "# c\n\n## 7. Seven in c\n")
        self.commit("antecedents")
        mapping = f"{A} 3 -> {B} 2\n"
        broken = self.injected_move(mapping, "Plan.protect_antecedent = staticmethod(lambda cite, introduced: False)", "--dry-run")
        self.assertEqual(broken.returncode, 1, broken.stdout + broken.stderr)
        self.assertIn("Wrong:", broken.stdout)
        self.assertIn(f"should read: {DESIGN}/c.md 7", broken.stdout)
        self.apply(mapping)
        self.assertIn("`c.md` keeps the store, as `b.md`, section 2 says, and as `c.md`, section 7 says.", self.read(A))
        self.clean_check()

    def test_suffix_shadow_preserves_name_and_reports_resolution(self):
        self.write("jig/docs/design/client.md", "# client\n")
        self.write("temper/docs/design/a.md", "# a\n\njig has two `client.md`.\n")
        self.write("skein/docs/design/source.md", "# source\n")
        self.commit("suffix names")
        mapping = "skein/docs/design/source.md -> temper/docs/design/client.md\n"
        broken = self.injected_move(mapping, "Plan.preserve_suffix_name = lambda self, cite, shadowed, resolved: False", "--dry-run")
        self.assertEqual(broken.returncode, 1, broken.stdout + broken.stderr)
        self.assertIn("preserved bare name", broken.stdout)
        result = self.move(mapping)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("the bare name now resolves to temper/docs/design/client.md", result.stdout)
        self.assertEqual(self.read("temper/docs/design/a.md"), "# a\n\njig has two `client.md`.\n")

    def test_shortest_relative_fallback_and_cross_tree_root(self):
        self.write(f"{DESIGN}/other/a.md", "# other a\n")
        self.write(f"{DESIGN}/sub/read.md", "# read\n\nSee `a.md`, 2.1.\n")
        self.write("jig/docs/design/read.md", "# read\n\nSee `b.md`, 3.\n")
        self.commit("fallbacks")
        self.apply(f"{A} -> {DESIGN}/sub/deep/a.md\n{B} -> {DESIGN}/b2.md\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/read.md"), "# read\n\nSee `deep/a.md`, 2.1.\n")
        self.assertEqual(self.read("jig/docs/design/read.md"), f"# read\n\nSee `{DESIGN}/b2.md`, 3.\n")
        self.clean_check()

    def test_document_sections_and_remaining_renumber_together(self):
        self.write(A, "# a\n\n## 2. Two\n\nSee (4.1).\n\n## 3. Three\n\n### 3.1 Part\n\n## 4. Four\n\n### 4.1 End\n")
        self.write(B, "# b\n\n`a.md`, 2; `a.md`, 3.1; `a.md`, 4.1.\n")
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Not yet:** 4.1: waiting.\n")
        self.commit("one map")
        self.apply(f"{A} 3 -> {DESIGN}/part.md\ntitle {DESIGN}/part.md: Part\n"
                   f"{A} -> {DESIGN}/sub/a.md\nrenumber {A}\n")
        self.assertEqual(self.read(f"{DESIGN}/sub/a.md"), "# a\n\n## 1. Two\n\nSee (2.1).\n\n## 2. Four\n\n### 2.1 End\n")
        self.assertEqual(self.read(B), "# b\n\n`sub/a.md`, 1; `part.md`, 1; `sub/a.md`, 2.1.\n")
        self.assertIn("**Not yet:** 2.1:", self.read(f"{DESIGN}/sub/a.status.md"))
        self.clean_check()

    def test_status_entry_split_copies_continuations_and_reports_once(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Departs:** 1 and 2.1: shared text.\n  Continued.\n")
        self.commit("split status")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(result.stdout.count("split status entry"), 1)
        self.assertIn("- **Departs:** 1: shared text.\n  Continued.\n", self.read(f"{DESIGN}/new.status.md"))
        self.assertEqual(self.read(f"{DESIGN}/a.status.md"), "# status\n\n- **Departs:** 1: shared text.\n  Continued.\n")
        self.clean_check()

    def test_quiet_ambiguity_and_ambiguous_path_token_move(self):
        self.write(f"{DESIGN}/sub/a.md", DOC)
        self.write(B, "# b\n\n## 1. Own\n\nSee `a.md`, 2.1; section 1.\n")
        self.commit("harmless ambiguity")
        result = self.apply(f"{A} -> {DESIGN}/new/a.md\n{DESIGN}/sub/a.md -> {DESIGN}/else/a.md\n")
        self.assertNotIn("ambiguous", result.stdout)
        self.assertIn("`new/a.md`, 2.1", self.read(B))
        self.clean_check()

    def test_unread_section_names_and_final_report_coordinates(self):
        self.write(A, DOC + "\n```md\n(a.md, 2.1)\n```\n")
        self.write("skein/crates/k/src/lib.rs", 'const DOC: &str = "(a.md, 2.1)";\n')
        self.write(".config/docs.txt", "a.md, 2.1\n")
        self.commit("unread section names")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertIn(f"{DESIGN}/new.md:10 (no crate)", result.stdout)
        self.assertLess(result.stdout.index(".config/docs.txt"), result.stdout.index(f"{DESIGN}/new.md:10"))
        self.assertIn("skein/crates/k/src/lib.rs:1 (no crate)", result.stdout)
        self.clean_check()

    def test_backticked_link_labels_and_tails(self):
        self.write(B, "# b\n\n[`a.md`](a.md) and [`a.md#21-part`](a.md#21-part).\n")
        self.commit("backticked labels")
        self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(B), "# b\n\n[`sub/a.md`](sub/a.md) and [`sub/a.md#21-part`](sub/a.md#21-part).\n")
        self.clean_check()

    def test_keyboard_interrupt_rolls_back(self):
        mapping = f"{A} -> {DESIGN}/sub/a.md\n"
        before, index = self.snapshot(), self.git("write-tree")
        result = self.injected_move(mapping, '''real_git = git
def fail_add(*args):
    if args[0] == 'add':
        raise KeyboardInterrupt('injected interrupt')
    return real_git(*args)
git = fail_add
''')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("KeyboardInterrupt", result.stderr)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.git("write-tree"), index)

    def test_ranges_keep_disjoint_members_and_same_document_reordering(self):
        self.write(A, "# a\n\n## 2. Two\n\n### 2.1 First\n\n### 2.2 Middle\n\n### 2.3 Last\n\n### 2.4 Fourth\n\n### 2.5 Fifth\n")
        self.write(B, "# b\n\n`a.md`, 2.1 to 2.3 and 2.5.\n")
        self.commit("disjoint ranges")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n`new.md`, 1 to 3 and 5.\n")
        self.clean_check()
        self.git("rm", "move.map")
        self.commit("remove map fixture")
        result = self.apply(f"{DESIGN}/new.md 2 -> {DESIGN}/new.md 6\n")
        self.assertNotIn("Wrong:", result.stdout)
        self.assertEqual(self.read(B), "# b\n\n`new.md`, 1 and 6 and 3 and 5.\n")
        self.clean_check()

    def test_copied_status_citations_use_each_destination_directory(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Open:** 1 and 2.1: shared.\n  See `b.md`, 3.\n")
        self.commit("copy status references")
        self.apply(f"{A} 1 -> {DESIGN}/one/new.md 4\n{A} 2 -> {DESIGN}/two/new.md\n"
                   f"title {DESIGN}/one/new.md: One\ntitle {DESIGN}/two/new.md: Two\n")
        for directory, label in (("one", "4"), ("two", "1")):
            self.assertTrue(self.read(f"{DESIGN}/{directory}/new.status.md").endswith(
                f"- **Open:** {label}: shared.\n  See `../b.md`, 3.\n"))
        self.clean_check()

    def test_status_ranges_and_wrapped_continuation_labels_follow_sections(self):
        self.write(A, "# a\n\n## 1. One\n\n## 2. Two\n\n## 3. Three\n\n## 4. Four\n")
        self.write(B, "# b\n")
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Not yet:** 1 to 4: shared.\n  More. 2: another clause.\n  3: third clause.\n")
        self.commit("status ranges")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(result.stdout.count("split status entry"), 1)
        self.assertIn("- **Not yet:** 1 to 4: shared.", self.read(f"{DESIGN}/a.status.md"))
        self.assertIn("More.  another clause.\n  3: third clause.", self.read(f"{DESIGN}/a.status.md"))
        self.assertIn("- **Not yet:** the whole document: shared.", self.read(f"{DESIGN}/new.status.md"))
        self.assertIn("More. the whole document: another clause.\n   third clause.", self.read(f"{DESIGN}/new.status.md"))
        self.clean_check()

    def test_whole_document_status_follows_extracted_documents(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Not yet:** the whole document, waiting.\n")
        self.commit("whole status")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(result.stdout.count("split status entry"), 1)
        self.assertTrue(self.read(f"{DESIGN}/new.status.md").endswith("- **Not yet:** the whole document, waiting.\n"))
        self.assertEqual(self.read(f"{DESIGN}/a.status.md"), "# status\n\n- **Not yet:** the whole document, waiting.\n")
        self.clean_check()

    def test_status_index_backticked_document_label_and_tail(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\nNo gap.\n")
        self.write(B, "# b\n\n[`a.md`](a.status.md) and [`a.md` status](a.status.md).\n")
        self.commit("index labels")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(B), "# b\n\n[`sub/a.md`](sub/a.status.md) and [`sub/a.md` status](sub/a.status.md).\n")
        self.assertNotIn("name in code", result.stdout)
        self.clean_check()

    def test_whole_section_link_anchor_and_plain_path(self):
        self.write(B, "# b\n\n[a](a.md#2-two), a.md, 2; [two](a.md), section 2.\n")
        self.commit("whole link")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n[a](new.md), new.md; [two](new.md).\n")
        self.clean_check()

    def test_excludes_versions_quantities_and_tilde_fences(self):
        self.write(A, DOC + "\nLinux 2.1 or later, overlayfs since 2.1; version 2.1; 2.1 hours; 2.1 MB/s.\n\n"
                   "~~~md\n2.1\n~~~\n\nOwn (2.1).\n")
        self.commit("numeric exclusions")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertTrue(self.read(f"{DESIGN}/new.md").endswith(
            "Linux 2.1 or later, overlayfs since 2.1; version 2.1; 2.1 hours; 2.1 MB/s.\n\n~~~md\n2.1\n~~~\n\nOwn (1).\n"))
        self.clean_check()

    def test_sections_before_path_are_reported_with_final_coordinates(self):
        self.write(B, "# b\n\nSee sections 1 and 2.1 of `a.md`.\n")
        self.commit("dependent grammar")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n{B} -> {DESIGN}/sub/b.md\n")
        self.assertIn(f"{DESIGN}/sub/b.md:3: sections before the path need grammatical repair", result.stdout)
        self.assertEqual(self.read(f"{DESIGN}/sub/b.md"), "# b\n\nSee sections 1 and 2.1 of `../a.md`.\n")

    def test_suffix_shadow_can_keep_a_permitted_original_candidate(self):
        self.write("jig/docs/design/domain/client.md", "# client\n")
        self.write("jig/docs/design/protocol/client.md", "# client\n")
        self.write("temper/docs/design/a.md", "# a\n\njig has two `client.md`.\n")
        self.commit("generic suffix name")
        mapping = "jig/docs/design/protocol/client.md -> temper/docs/design/client.md\n"
        broken = self.injected_move(mapping, "Plan.preserve_suffix_name = lambda self, cite, shadowed, resolved: False", "--dry-run")
        self.assertEqual(broken.returncode, 1, broken.stdout + broken.stderr)
        self.assertIn("Wrong:", broken.stdout)
        self.assertIn("preserved bare name", broken.stdout)
        result = self.apply(mapping)
        self.assertNotIn("Wrong:", result.stdout)
        self.assertIn("the bare name now resolves to temper/docs/design/client.md", result.stdout)
        self.assertEqual(self.read("temper/docs/design/a.md"), "# a\n\njig has two `client.md`.\n")
        self.clean_check()

    def test_split_markdown_link_and_or_list(self):
        self.write(B, "# b\n\n[`a.md`](a.md), sections 1 or 2.1.\n")
        self.commit("split links")
        self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n[`a.md`](a.md), section 1, or [`new.md`](new.md), section 4.1.\n")
        self.clean_check()

    def test_bare_number_count_excludes_unchanged_members(self):
        self.write(A, DOC + "\n### 2.2 Other\n\nAs 2.1 and 2.2 say.\n")
        self.commit("count changed members")
        result = self.apply(f"{A} 2.1 -> {A} 2.3\n")
        self.assertIn("1 bare numbers", result.stdout)
        self.assertIn("As 2.3 and 2.2 say.", self.read(A))
        self.clean_check()

    def test_section_only_range_in_string_and_extensionless_name(self):
        self.write(A, DOC + "\n### 2.2 Middle\n\n### 2.3 Last\n")
        self.write(".config/range.txt", '"(a.md, 2.1 to 2.3)"\n')
        self.write(f"{DESIGN}/assets/NOTICE", "Notice.\n")
        self.write(".config/assets.txt", "skein/docs/design/assets/NOTICE\n")
        self.commit("unread names")
        result = self.apply(f"{A} 2.2 -> {DESIGN}/new.md 1\ntitle {DESIGN}/new.md: New\n"
                            f"{DESIGN}/assets/ -> {DESIGN}/web/\n")
        self.assertIn(".config/range.txt:1 (no crate)", result.stdout)
        self.assertEqual(self.read(".config/range.txt"), f'"({A}, 2.1, and {DESIGN}/new.md, 1, and {A}, 2.3)"\n')
        self.assertIn(".config/assets.txt:1: name in code or other text: skein/docs/design/assets/NOTICE", result.stdout)
        self.clean_check()

    def test_ambiguous_candidates_with_identical_number_rewrites_are_quiet(self):
        self.write(A, DOC + "\nSee [b](b.md); section 2.\n")
        self.write(B, "# b\n\n## 2. Two\n")
        self.commit("same candidate rewrites")
        result = self.apply(f"{A} 2 -> {A} 4\n{B} 2 -> {B} 4\n")
        self.assertNotIn("ambiguous", result.stdout)
        self.assertTrue(self.read(A).endswith("See [b](b.md); section 4.\n"))
        self.clean_check()

    def test_companion_link_labels_are_consumed_even_when_the_name_stays(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\nSee [a.md](a.md).\n\nNo gap.\n")
        self.commit("companion link label")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertNotIn("name in code", result.stdout)
        self.assertEqual(self.read(f"{DESIGN}/sub/a.status.md"), "# status\n\nSee [a.md](a.md).\n\nNo gap.\n")
        self.clean_check()

    def test_discarded_section_heading_has_no_surviving_citation(self):
        self.write(A, "# a\n\n## 2. See `b.md`\n\nOpening.\n\n### 2.1 Part\n\nBody.\n")
        self.commit("discarded heading")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertNotIn("Wrong:", result.stdout)
        self.assertEqual(self.read(f"{DESIGN}/new.md"), "# New\n\nOpening.\n\n## 1. Part\n\nBody.\n")
        self.clean_check()

    def test_newly_read_citations_need_an_original_reading(self):
        self.write("skein/docs/plan/old.md", "# old\n\nSee `a.md`, 2.1.\n")
        self.commit("unread source")
        result = self.move(f"skein/docs/plan/old.md -> {DESIGN}/new.md\n")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("Wrong:", result.stdout)
        self.assertIn("should read: an original reading", result.stdout)

    def test_missing_original_heading_cannot_gain_a_different_heading(self):
        self.write(B, "# b\n\nSee `a.md`, 9.\n")
        self.commit("missing original heading")
        result = self.move(f"{A} 2 -> {A} 9\n")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("Wrong:", result.stdout)
        self.assertIn("should read: unresolved", result.stdout)

    def test_whole_destination_subsumes_its_numbered_list_members(self):
        self.write(B, "# b\n\n`a.md`, 2 and 2.1; `a.md`, 2.1 and 2; `a.md`, 1 and 2 and 2.1.\n")
        self.commit("whole list members")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n`new.md`; `new.md`; `a.md`, 1 and `new.md`.\n")
        self.clean_check()

    def test_whole_status_citation_keeps_the_status_path(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Not yet:** 2.1: waiting.\n")
        self.write(B, "# b\n\nSee `a.status.md`, 2 and 2.1.\n")
        self.commit("whole status citation")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\nSee `new.status.md`.\n")
        self.clean_check()

    def test_split_status_report_is_identical_across_hash_seeds(self):
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Not yet:** 1 and 2.1: shared.\n")
        self.commit("split status report")
        mapping = f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n"
        dry = self.move(mapping, "--dry-run", env={"PATH": os.defpath, "PYTHONHASHSEED": "1"})
        applied = self.move(mapping, env={"PATH": os.defpath, "PYTHONHASHSEED": "2"})
        self.assertEqual(dry.returncode, 0, dry.stdout + dry.stderr)
        self.assertEqual(applied.returncode, 0, applied.stdout + applied.stderr)
        self.assertEqual(dry.stdout, applied.stdout)
        self.clean_check()

    def test_status_body_own_numbers_and_capitalised_sections_follow_referents(self):
        self.write(A, DOC + "\n## 9. Open\n")
        self.write(f"{DESIGN}/a.status.md", "# status\n\n- **Departs:** 2.1: 2.1's rule; Section 9 keeps the question.\n")
        self.commit("status body references")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertIn("1 bare numbers", result.stdout)
        self.assertTrue(self.read(f"{DESIGN}/new.status.md").endswith(
            "- **Departs:** 1: 1's rule; `a.md`, section 9 keeps the question.\n"))
        self.clean_check()

    def test_capitalised_path_sections_keep_the_explicit_document(self):
        self.write(A, DOC + "\nSee `b.md`, Section 3.\n")
        self.commit("capital path section")
        self.apply(f"{B} 3 -> {B} 4\n")
        self.assertTrue(self.read(A).endswith("See `b.md`, Section 4.\n"))
        self.clean_check()

    def test_own_dotted_reader_keeps_attributed_sections_and_protocol_versions(self):
        self.write(A, DOC + "\nRFC 6749, section 2.1; RFC 9500's `testRSA` (section 2.1).\n"
                   "Its section 2.1; HTTP/2.1; TLS 2.1. Own (2.1).\n")
        self.commit("attributed numbers")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertTrue(self.read(f"{DESIGN}/new.md").endswith(
            "RFC 6749, section 2.1; RFC 9500's `testRSA` (section 2.1).\n"
            "Its section 2.1; HTTP/2.1; TLS 2.1. Own (1).\n"))
        self.clean_check()

    def test_capitalised_ranges_keep_plural_and_local_word_case(self):
        self.write(A, "# a\n\n(Sections 2.1 to 2.2).\n\n## 2. Two\n\n(Sections 2.1 to 2.2).\n\n### 2.1 First\n\n### 2.2 Second\n")
        self.commit("capital ranges")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(A), "# a\n\n(`new.md`, sections 1 to 2).\n")
        self.assertIn("(Sections 1 to 2).", self.read(f"{DESIGN}/new.md"))
        self.clean_check()

    def test_wrapped_splits_keep_paragraphs_and_comment_prefixes(self):
        self.write(B, "# b\n\nSee `a.md`, sections\n  1 and\n  2.1 for detail.\n\nNext `a.md`, sections\n  1 and\n  2.1\ncontinues.\n")
        self.write("skein/crates/k/src/lib.rs", "//! See `docs/design/a.md`, sections\n//!   1 and\n//!   2.1 for detail.\n")
        self.commit("wrapped split")
        self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\nSee `a.md`, section 1, and `new.md`, section 4.1\n   for detail.\n\nNext `a.md`, section 1, and `new.md`, section 4.1\ncontinues.\n")
        self.assertEqual(self.read("skein/crates/k/src/lib.rs"), "//! See `docs/design/a.md`, section 1, and `docs/design/new.md`, section 4.1\n//!    for detail.\n")
        self.clean_check()

    def test_citation_coordinates_follow_a_promoted_heading_prefix(self):
        self.write(A, DOC.replace("### 2.1 Part", "### 2.1 Part (`b.md`, 3)"))
        self.commit("heading citation")
        self.apply(f"{A} 2.1 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertIn("## 4. Part (`b.md`, 3)", self.read(f"{DESIGN}/new.md"))
        self.clean_check()

    def test_all_map_errors_leave_tree_and_index_unchanged(self):
        cases = [
            (f"{DESIGN}/gone.md -> {DESIGN}/new.md", "source does not exist"),
            (f"{A} 9 -> {B} 4", "source section"),
            (f"{A} -> {DESIGN}/new.md\n{B} -> {DESIGN}/new.md", "two sources"),
            (f"{A} -> {B}", "two sources"),
            (f"{A} -> {DESIGN}/new.md\n{B} -> {DESIGN}/new.md/b.md", "parent is a file"),
            (f"{A} 2 -> {DESIGN}/new.md 4", "title"),
            (f"{A} -> elsewhere/new.md", "five trees"),
            (f"{A} -> {DESIGN}/sub/new", "end in .md"),
            (f"{A} -> skein/crates/new.md", "five trees"),
            (f"{A} -> {DESIGN}/../new.md", "without . or .."),
            (f"{A} 2 -> {B} 3", "destination section"),
            (f"{A} 2.1 -> {B} 8.1", "parent section"),
            (f"{A} 2 -> {B}", "created document"),
            (f"{A} 2 -> {DESIGN}/new.md", "title"),
            (f"{A} 1 -> {DESIGN}/new.md\n{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New", "whole-document destination"),
            (f"{A} -> {DESIGN}/new.md\n{A} -> {DESIGN}/other.md", "duplicate source"),
            (f"{A} 2 -> {B} 3.1.1.1.1.1", "level 6"),
            ("not a map", "SOURCE -> DESTINATION"),
            ("# empty", "no moves"),
            (f"title {DESIGN}/new.md: New", "no moves"),
        ]
        before = self.snapshot()
        index = self.git("write-tree")
        for mapping, error in cases:
            with self.subTest(mapping=mapping):
                result = self.move(mapping + "\n")
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn(error, result.stderr)
                self.assertEqual(self.snapshot(), before)
                self.assertEqual(self.git("write-tree"), index)
                self.assertEqual(self.git("status", "--porcelain", "--untracked-files=no"), "")

    def test_other_temper_crates_are_not_move_locations(self):
        other = "temper/crates/temper-x/a.md"
        self.write(other, "# Not in temper-docs\n")
        self.commit("other crate")
        for mapping in (f"{other} -> {DESIGN}/new.md", f"{A} -> temper/crates/temper-x/b.md"):
            with self.subTest(mapping=mapping):
                result = self.move(mapping + "\n", "--dry-run")
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn("five trees' docs/ or under temper/crates/temper-docs/", result.stderr)

    def test_reports_multiple_errors(self):
        result = self.move(f"{DESIGN}/gone.md -> {B}\n{A} 2 -> {DESIGN}/new.md 4\n{A} -> elsewhere/x.md\n")
        self.assertEqual(result.returncode, 2)
        for error in ("source does not exist", "title", "five trees"):
            self.assertIn(error, result.stderr)

    def test_untracked_destination_is_not_overwritten(self):
        self.write(f"{DESIGN}/new.md", "untracked\n")
        before = self.snapshot()
        result = self.move(f"{A} -> {DESIGN}/new.md\n")
        self.assertEqual(result.returncode, 2)
        self.assertIn("destination exists", result.stderr)
        self.assertEqual(self.snapshot(), before)

    def test_dirty_tree_refused(self):
        self.write(A, DOC + "changed\n")
        before = self.snapshot()
        result = self.move(f"{A} -> {DESIGN}/new.md\n")
        self.assertEqual(result.returncode, 2)
        self.assertIn("tracked changes", result.stderr)
        self.assertEqual(self.snapshot(), before)

    def test_possessive_rule_uses_two_intervening_words_and_wrapped_text(self):
        self.write(B, "# b\n\n## 2. Own\n\n"
                   "`a.md`'s bootstrap (section 2).\n\n"
                   "`a.md`’s `grub.cfg` keeps\n(section 2).\n\n"
                   "`a.md`'s the long bootstrap (section 2).\n\n"
                   "`a.md` explains sandboxes (section 2).\n")
        self.commit("possessive distance")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n## 2. Own\n\n"
                         "`a.md`'s bootstrap (`new.md`, section 4).\n\n"
                         "`a.md`’s `grub.cfg` keeps\n(`new.md`, section 4).\n\n"
                         "`a.md`'s the long bootstrap (section 2).\n\n"
                         "`a.md` explains sandboxes (section 2).\n")
        self.assertIn("Possessive rule decided 4 bare references:", result.stdout)
        self.assertNotIn("ambiguous bare section", result.stdout)
        self.clean_check()

    def test_possessive_rule_applies_to_capitalized_ranges(self):
        self.write(B, "# b\n\n## 1. Own one\n\n## 2. Own two\n\n"
                   "`a.md`'s (Sections 1 to 2).\n\n"
                   "`a.md` describes the parts. Sections 1 to 2 stay here.\n")
        self.commit("possessive ranges")
        self.apply(f"{A} 1 -> {DESIGN}/new.md 4\n{A} 2 -> {DESIGN}/new.md 5\n"
                   f"title {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(B), "# b\n\n## 1. Own one\n\n## 2. Own two\n\n"
                         "`a.md`'s (`new.md`, sections 4 to 5).\n\n"
                         "`a.md` describes the parts. Sections 1 to 2 stay here.\n")
        self.clean_check()

    def test_shadowed_numbered_suffix_gains_owner_in_comment_and_literal(self):
        target = "jig/docs/design/domain/tasks.md"
        self.write(target, "# tasks\n\n## 12. Tasks\n")
        path = "temper/crates/k/src/lib.rs"
        self.write(path, '// (jig tasks.md, 12)\nconst S: &str = "(jig tasks.md, 12)";\n')
        self.commit("numbered suffix")
        result = self.apply(f"{A} 2 -> temper/docs/design/format/tasks.md\n"
                            "title temper/docs/design/format/tasks.md: Tasks\n")
        self.assertEqual(self.read(path), '// (jig\'s tasks.md, 12)\nconst S: &str = "(jig\'s tasks.md, 12)";\n')
        self.assertNotIn("the bare name now resolves", result.stdout)
        self.clean_check()

    def test_literals_in_every_language_and_text_fixtures_follow_sections(self):
        files = {
            "skein/crates/k/src/lib.rs": 'pub fn f<\'a>(x: &\'a str) { let s = r##"(a.md, 2.1)"##; }\n',
            "skein/testing/message.py": 's = """See `a.md`, 2.1."""\n',
            "skein/testing/message.sh": "s='See a.md, 2.1.'\n",
            "skein/testing/message.toml": 'message = "See a.md, 2.1."\n',
            "skein/testing/message.js": 'const s = `See a.md, 2.1.`;\n',
            "skein/testing/message.txt": "See a.md, 2.1.\n",
        }
        for path, text in files.items():
            self.write(path, text)
        self.write("skein/crates/k/Cargo.toml", '[package]\nname = "skein-k"\nversion = "0.1.0"\n')
        self.commit("literal styles")
        result = self.apply(f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n")
        for path, text in files.items():
            self.assertEqual(self.read(path), text.replace("a.md, 2.1", "new.md, 4.1").replace("`a.md`, 2.1", "`new.md`, 4.1"))
        self.assertIn("skein/crates/k/src/lib.rs:1 (crate skein-k)", result.stdout)
        self.assertIn("Rewrote in code strings:", result.stdout)
        self.clean_check()

    def test_shadowed_suffix_uses_root_path_inside_single_quoted_literals(self):
        self.write("jig/docs/design/domain/tasks.md", "# tasks\n\n## 12. Tasks\n")
        for extension in ("py", "sh", "toml", "js"):
            self.write(f"temper/testing/message.{extension}", "message = 'jig tasks.md, 12'\n")
        self.commit("single quoted suffix")
        self.apply(f"{A} 2 -> temper/docs/design/format/tasks.md\n"
                   "title temper/docs/design/format/tasks.md: Tasks\n")
        for extension in ("py", "sh", "toml", "js"):
            self.assertEqual(self.read(f"temper/testing/message.{extension}"),
                             "message = 'jig jig/docs/design/domain/tasks.md, 12'\n")
        self.clean_check()

    def test_dynamic_and_disk_paths_remain_by_hand_before_markdown(self):
        path = "skein/crates/k/src/lib.rs"
        text = ('let disk = include_str!("../../../docs/design/a.md");\n'
                'let dynamic = format!("{root}/a.md, 2.1");\n'
                'let path = concat!("a", ".md");\n')
        self.write(path, text)
        self.write(".config/gate/read-by-tests.txt", A + "\n")
        self.write("skein/docs/plan/record.py", 's = "a.md, 2.1"\n')
        self.write("skein/docs/development/2026-01-01.txt", "a.md, 2.1\n")
        self.write(B, "# b\n\n```\na.md\n```\n")
        self.commit("runtime paths")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(path), text)
        self.assertEqual(self.read(".config/gate/read-by-tests.txt"), A + "\n")
        self.assertEqual(self.read("skein/docs/plan/record.py"), 's = "a.md, 2.1"\n')
        self.assertEqual(self.read("skein/docs/development/2026-01-01.txt"), "a.md, 2.1\n")
        self.assertIn(path + ":1: name in code", result.stdout)
        self.assertIn(path + ":2: name in code", result.stdout)
        self.assertLess(result.stdout.index(".config/gate/read-by-tests.txt:1:"), result.stdout.index(B + ":4:"))
        self.assertNotIn("Rewrote in code strings:\n  " + path, result.stdout)

    def test_moved_test_input_reports_globs_without_changing_their_readers(self):
        path = ".config/gate/read-by-tests.txt"
        pattern = f"{DESIGN}/[ab].md"
        text = f"# test inputs\n  {A}\tpkg::pins pkg  # exact path\n{pattern} other::suite\n"
        self.write(path, text)
        self.commit("test input readers")
        result = self.apply(f"{A} -> {DESIGN}/sub/a.md\n")
        self.assertEqual(self.read(path), text)
        self.assertIn(f"{path}:2: name in code or other text: {A}\n", result.stdout)
        self.assertIn(f"{path}:3: glob matches a moved path: {pattern}\n", result.stdout)

    def test_literal_promoted_document_and_split_range_are_audited(self):
        path = "skein/testing/messages.txt"
        self.write(path, "See a.md, 1 to 2; a.md, 2.1.\n")
        self.commit("promoted literals")
        self.apply(f"{A} 2 -> {DESIGN}/new.md\ntitle {DESIGN}/new.md: New\n")
        self.assertEqual(self.read(path), "See a.md, 1 and new.md; new.md, 1.\n")
        self.clean_check()

    def test_created_document_renumber_retitle_and_anchors_apply_in_order(self):
        dest = f"{DESIGN}/new.md"
        self.write(A, "# a\n\n## 2. Two\n\nPreamble.\n\n### 2.3 First\n\nPart.\n\n"
                   "### 2.7 Removed\n\nOther.\n\n## 8. Questions\n\nLater.\n\n\n")
        self.write(B, "# b\n\n[first](a.md#23-first), [questions](a.md#8-questions); `a.md`, 2.3 and 8.\n")
        self.commit("created numbering")
        self.apply(f"{A} 2 -> {dest}\n{A} 2.7 -> {DESIGN}/other.md\n{A} 8 -> {dest} 15\n"
                   f"title {dest}: New\ntitle {DESIGN}/other.md: Other\nrenumber {dest}\n"
                   f"heading {dest} 3: The page\nheading {dest} 15: Open questions\n")
        self.assertEqual(self.read(dest), "# New\n\nPreamble.\n\n## 1. The page\n\nPart.\n\n## 2. Open questions\n\nLater.\n")
        self.assertEqual(self.read(B), "# b\n\n[first](new.md#1-the-page), [questions](new.md#2-open-questions); `new.md`, 1 and 2.\n")
        self.assertEqual(self.read(A), "# a\n")
        self.clean_check()

    def test_heading_validation_requires_created_document_and_existing_number(self):
        for mapping, error in (
            (f"heading {A} 1: New\n", "heading needs a created document"),
            (f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\nheading {DESIGN}/new.md 5: Missing\n", "destination section does not exist"),
        ):
            with self.subTest(mapping=mapping):
                before = self.snapshot()
                result = self.move(mapping)
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn(error, result.stderr)
                self.assertEqual(self.snapshot(), before)

    def test_every_written_text_has_one_terminal_newline(self):
        self.write(A, DOC + "\n\n")
        self.write(B, "# b\n\nSee `a.md`, 2.1.\n\n\n")
        self.write("skein/testing/message.txt", "a.md, 2.1\n\n")
        self.commit("terminal blanks")
        self.apply(f"{A} -> {DESIGN}/new.md\n")
        self.assertEqual(self.read(f"{DESIGN}/new.md"), DOC)
        self.assertEqual(self.read(B), "# b\n\nSee `new.md`, 2.1.\n")
        self.assertEqual(self.read("skein/testing/message.txt"), "new.md, 2.1\n")
        self.clean_check()

    def test_citation_audit_rejects_a_wrong_but_valid_literal_target(self):
        path = "skein/testing/message.txt"
        self.write(path, "See a.md, 2.1.\n")
        self.write(f"{DESIGN}/bad.md", "# bad\n\n## 4. Four\n\n### 4.1 Part\n")
        self.commit("literal audit")
        mapping = f"{A} 2 -> {DESIGN}/new.md 4\ntitle {DESIGN}/new.md: New\n"
        override = '''real_row_text = Plan.row_text
def corrupt_literal(self, dst, row):
    text = real_row_text(self, dst, row)
    return text.replace('new.md', 'bad.md') if dst == 'skein/testing/message.txt' else text
Plan.row_text = corrupt_literal
'''
        result = self.injected_move(mapping, override, "--dry-run")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("Wrong:", result.stdout)
        self.assertIn(f"reads: {DESIGN}/bad.md 4.1", result.stdout)
        self.assertIn(f"should read: {DESIGN}/new.md 4.1", result.stdout)
        self.apply(mapping)
        self.assertEqual(self.read(path), "See new.md, 4.1.\n")

    def test_credential_design_and_source_names_are_documents_and_code(self):
        path = "skein/crates/k/src/secrets.rs"
        doc = f"{DESIGN}/credentials.md"
        self.write(path, '//! See a.md, 2.1.\nconst S: &str = "See a.md, 2.1.";\n')
        self.write(doc, "# Credentials\n\nSee `a.md`, 2.1.\n")
        self.write("skein/testing/example.py", 's = "future.md, 4"\n')
        self.commit("source filenames")
        self.apply(f"{A} 2 -> {DESIGN}/future.md 4\ntitle {DESIGN}/future.md: Future\n")
        self.assertEqual(self.read(path), '//! See future.md, 4.1.\nconst S: &str = "See future.md, 4.1.";\n')
        self.assertEqual(self.read(doc), "# Credentials\n\nSee `future.md`, 4.1.\n")
        self.assertEqual(self.read("skein/testing/example.py"), 's = "future.md, 4"\n')
        self.clean_check()

    def test_unresolved_literal_section_follows_path_but_cannot_gain_a_heading(self):
        path = "skein/testing/message.txt"
        self.write(path, "See a.md, 9.\n")
        self.commit("unresolved literal section")
        result = self.move(f"{A} 2 -> {A} 9\n", "--dry-run")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("Wrong:", result.stdout)
        self.assertIn("should read: unresolved", result.stdout)
        self.apply(f"{A} -> {DESIGN}/new.md\n")
        self.assertEqual(self.read(path), "See new.md, 9.\n")

    def test_git_failure_rolls_back(self):
        # An index lock permits reads and makes the first git mv fail.
        (self.root / ".git/index.lock").write_text("locked\n")
        before = self.snapshot()
        result = self.move(f"{A} -> {DESIGN}/new.md\n")
        self.assertEqual(result.returncode, 2)
        self.assertIn("index.lock", result.stderr)
        self.assertEqual(self.snapshot(), before)
        (self.root / ".git/index.lock").unlink()
        self.assertEqual(self.git("status", "--porcelain", "--untracked-files=no"), "")

    def test_untouched_files_go_unread_with_the_same_result(self):
        # Files naming no changed document are left unread (Plan.touched); reading every
        # file instead, as before, must give the same exit, report, files and index.
        self.write(f"{DESIGN}/a.status.md", "# status\n\n**Not yet:** 2.1: waiting.\n")
        self.write(f"{DESIGN}/README.md", "# readme\n\n## 1. One\n\nSee section 2.\n\n## 2. Two\n\nText.\n")
        self.write("jig/docs/design/README.md",
                   "# jig\n\n## 1. One\n\nSee `README.md`, 1, and [a](../../../skein/docs/design/a.md#2-two).\n")
        self.write("temper/docs/design/c.md",
                   "# c\n\n## 1. One\n\nSee `jig/docs/design/README.md`, 1, and section 1.\n\n[up](#1-one)\n")
        self.write("temper/docs/design/new.md", "# new\n\n## 1. One\n")
        self.write(f"{DESIGN}/d.md", "# d\n\nSee `new.md`, 1.\n")
        self.write("skein/crates/k/src/lib.rs",
                   '//! See docs/design/a.md, 2.1 and docs/design/d.md.\nconst X: &str = "skein/docs/design/README.md";\n')
        self.write("tools/notes.md", "# notes\n\nSee `skein/docs/design/d.md`.\n")
        self.commit("readers")
        every = "Plan.touched = lambda self: set(self.tracked) | self.final_tracked"
        shown = ("_rewrite = Plan.rewrite\n"
                 "def rewrite(self):\n"
                 "    contents = _rewrite(self)\n"
                 "    print('untouched:', ' '.join(sorted(self.untouched)))\n"
                 "    return contents\n"
                 "Plan.rewrite = rewrite")
        # Each map's files left unread, and files read for naming a changed document alone:
        # the d document names a bare name the section's created document shadows.
        maps = {
            "section": (f"{A} 2 -> {DESIGN}/sub/new.md\ntitle {DESIGN}/sub/new.md: New\n",
                        {"tools/notes.md", "temper/docs/design/c.md"}, {f"{DESIGN}/d.md", B}),
            "readme": (f"{DESIGN}/README.md 2 -> {DESIGN}/two.md\ntitle {DESIGN}/two.md: Two\n",
                       {"tools/notes.md", f"{DESIGN}/d.md"}, {"jig/docs/design/README.md", "temper/docs/design/c.md"}),
            "document": (f"{A} -> {DESIGN}/moved/a.md\n",
                         {"tools/notes.md", "temper/docs/design/c.md"}, {B, "jig/docs/design/README.md"}),
        }
        for name, (mapping, unread, read) in maps.items():
            with self.subTest(name):
                outcomes = []
                for override in (every, shown):
                    self.git("reset", "-q", "--hard", "HEAD")
                    self.git("clean", "-fdq")
                    result = self.injected_move(mapping, override)
                    lines = result.stdout.splitlines(True)
                    shown_lines = [line for line in lines if line.startswith("untouched:")]
                    untouched = shown_lines[0][len("untouched:"):] if shown_lines else ""
                    report = "".join(line for line in lines if line not in shown_lines)
                    outcomes.append((result.returncode, report, result.stderr,
                                     self.git("write-tree"), self.snapshot()))
                self.assertEqual(outcomes[0], outcomes[1])
                self.assertTrue(unread <= set(untouched.split()), untouched)
                self.assertFalse(read & set(untouched.split()), untouched)


if __name__ == "__main__":
    unittest.main()
