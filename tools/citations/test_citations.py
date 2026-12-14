"""Regression checks for the citation checker, on small repositories built per test."""
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("citations.py").resolve()
DESIGN = "skein/docs/design"
TEMPER = "temper/docs/design"
MOVED = "Moved to [`b.md`](b.md), section 1.\n"
DOC = "# a\n\n## 1. One\n\nText.\n\n## 2. Two\n\n### 2.1 Part\n\nText.\n"


class Citations(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="citations-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "test")
        self.write(f"{DESIGN}/a.md", DOC)
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n\nAs `a.md`, 2.1 says.\n")
        self.commit("base")

    def git(self, *args):
        return subprocess.run(("git", *args), cwd=self.root, check=True, capture_output=True, text=True).stdout

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-qm", message)

    def run_check(self, *args, cwd=None, env=None):
        return subprocess.run((sys.executable, "-I", "-B", str(SCRIPT), *args), cwd=cwd or self.root,
                              env=env, capture_output=True, text=True)

    def since_base(self):
        return self.run_check("--base", "HEAD~1")

    def test_a_clean_change_passes(self):
        self.write(f"{DESIGN}/c.md", "# c\n\n## 1. One\n\nSee `a.md`, section 2, and [b](b.md).\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def moved_section(self, opening=""):
        self.write(f"{TEMPER}/a.md", f"# a\n\n{opening}## 2. Old\n\n{MOVED}")
        self.write(f"{TEMPER}/b.md", "# b\n\n## 1. New\n\nText.\n")

    def test_a_section_citation_points_to_where_the_text_moved(self):
        self.moved_section()
        self.write(f"{TEMPER}/c.md", f"# c\n\nSee `{TEMPER}/a.md`, 2.\n\nSee `{TEMPER}/b.md`, 1.\n")
        self.commit("split")
        result = self.run_check("--all")
        self.assertEqual(result.stdout.splitlines(), [
            f"{TEMPER}/c.md:3: moved {TEMPER}/a.md 2 (moved to {TEMPER}/b.md, section 1): See `{TEMPER}/a.md`, 2."
        ])
        self.assertEqual(result.returncode, 1)

    def test_bare_sections_and_status_labels_point_to_moved_text(self):
        self.moved_section("See section 2.\n\n")
        self.write(f"{TEMPER}/a.status.md", "# a: status\n\n- **Not yet:** 2: A gap.\n")
        self.commit("split")
        result = self.run_check("--all")
        detail = f"moved {TEMPER}/a.md 2 (moved to {TEMPER}/b.md, section 1)"
        self.assertEqual(result.stdout.splitlines(), [
            f"{TEMPER}/a.md:3: {detail}: See section 2.",
            f"{TEMPER}/a.status.md:3: {detail}: - **Not yet:** 2: A gap.",
        ])
        self.assertEqual(result.returncode, 1)

    def test_a_section_can_move_to_a_whole_document(self):
        self.write(f"{TEMPER}/a.md", "# a\n\n## 2. Old\n\nMoved to [`c.md`](../c.md).\n")
        self.write("temper/docs/c.md", "# c\n\nText.\n")
        self.write(f"{TEMPER}/b.md", "# b\n\nSee `a.md`, 2.\n")
        self.commit("split")
        result = self.run_check("--all")
        self.assertEqual(result.stdout.splitlines(), [
            f"{TEMPER}/b.md:3: moved {TEMPER}/a.md 2 (moved to temper/docs/c.md): See `a.md`, 2."
        ])
        self.assertEqual(result.returncode, 1)

    def test_only_sections_without_other_text_are_moved(self):
        self.moved_section()
        self.write(f"{TEMPER}/a.md", "# a\n\n"
                   f"## 2. Old\n\n{MOVED}\n### 2.1 Old part\n\n{MOVED}\n### 2.2 Another part\n\n{MOVED}\n"
                   f"## 3. Kept child\n\n{MOVED}\n### 3.1 Kept part\n\nText.\n\n"
                   f"## 4. Kept body\n\n{MOVED}\nText.\n\n"
                   f"## 5. Kept under an unnumbered heading\n\n{MOVED}\n### Details\n\nText.\n\n"
                   f"## 6. Code is text\n\n{MOVED}\n```md\n## Not a heading\n```\n")
        self.write(f"{TEMPER}/c.md", "# c\n\nSee `a.md`, sections 2, 2.1, 2.2, 3, 3.1, 4, 5 and 6.\n")
        self.commit("split")
        result = self.run_check("--all")
        self.assertEqual(result.stdout.splitlines(), [
            f"{TEMPER}/c.md:3: moved {TEMPER}/a.md {n} (moved to {TEMPER}/b.md, section 1): "
            "See `a.md`, sections 2, 2.1, 2.2, 3, 3.1, 4, 5 and 6."
            for n in ("2", "2.1", "2.2")
        ])
        self.assertEqual(result.returncode, 1)

    def test_the_gate_counts_new_moved_citations_only(self):
        self.moved_section()
        source = "# c\n\nSee `a.md`, 2.\n"
        self.write(f"{TEMPER}/c.md", source)
        self.commit("split with a stale citation")
        self.write(f"{TEMPER}/c.md", source + "\nSee `b.md`, 1.\n")
        self.commit("add a destination citation")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("0 new broken since HEAD~1 (1 in all)", result.stderr)

        self.write(f"{TEMPER}/c.md", source + "\nAlso see `a.md`, 2.\n")
        self.commit("add a stale citation")
        result = self.since_base()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn(f"moved {TEMPER}/a.md 2", result.stdout)

    def test_removing_a_moved_section_leaves_a_new_missing_section(self):
        self.moved_section()
        self.write(f"{TEMPER}/c.md", "# c\n\nSee `a.md`, 2.\n")
        self.commit("split with a stale citation")
        self.write(f"{TEMPER}/a.md", "# a\n\n## 1. Kept\n\nText.\n")
        self.commit("remove the old heading")
        result = self.since_base()
        self.assertEqual(result.stdout.splitlines(), [f"{TEMPER}/c.md:3: section {TEMPER}/a.md 2 (missing): See `a.md`, 2."])
        self.assertEqual(result.returncode, 1)
        self.assertIn("1 new broken since HEAD~1 (1 in all)", result.stderr)

    def test_allow_can_excuse_a_moved_citation(self):
        self.moved_section()
        self.write(f"{TEMPER}/c.md", "# c\n\nSee `a.md`, 2.\n")
        self.write("tools/citations/allow.txt", f"{TEMPER}/c.md {TEMPER}/a.md 2 # A historical citation.\n")
        self.commit("split with a historical citation")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")

    def test_a_dead_path_fails(self):
        self.write(f"{DESIGN}/c.md", "# c\n\n## 1. One\n\nSee `gone.md`.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/c.md:5: path gone.md", result.stdout)

    def test_package_document_roots_are_read_but_other_crate_markdown_is_not(self):
        pages = ["temper/crates/temper-docs/help/a.md", "temper/crates/temper-qa-tool/setups/a/README.md"]
        text = "# a\n\nSee `gone.md`.\n"
        for page in pages:
            self.write(page, text)
        self.write("temper/crates/temper-qa-tool/README.md", text)
        self.write("temper/crates/temper-x/README.md", text)
        self.commit("add crate Markdown")

        for args in (("--all",), ("--base", "HEAD~1")):
            with self.subTest(args=args):
                result = self.run_check(*args)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertEqual(result.stdout.splitlines(), [
                    f"{page}:3: path gone.md (rel-dead): See `gone.md`." for page in pages
                ])

    def test_temper_docs_resolves_by_root_and_tree_relative_paths(self):
        path = "crates/temper-docs/help/a.md"
        self.write(f"temper/{path}", DOC)
        # A suffix lookup would prefer this page, which lacks the cited section.
        self.write(f"hearth/docs/{path}", "# Different page\n")
        self.write(f"{TEMPER}/c.md", f"# c\n\nSee `temper/{path}`, 2.1.\n\nSee `{path}`, 2.1.\n")
        self.commit("cite temper-docs")

        result = self.run_check("--all")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_path_two_directories_up_is_read(self):
        self.write(f"{DESIGN}/x/y/c.md",
                   "# c\n\n## 1. One\n\nSee `../../a.md`, 2.1, and `../../a.md`, 7.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"section {DESIGN}/a.md 7", result.stdout)
        self.assertNotIn(f"{DESIGN}/a.md 2.1", result.stdout)

    def test_a_path_more_than_two_directories_up_is_read(self):
        self.write(f"{DESIGN}/x/y/z/c.md",
                   "# c\n\nSee `../../../a.md`, 2, and `../../../a.md`, 7.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"section {DESIGN}/a.md 7", result.stdout)
        self.assertNotIn(f"{DESIGN}/a.md 2 (", result.stdout)

    def test_a_possessive_or_parenthesised_section_is_the_cited_files(self):
        forms = ("`a.md`'s, section {}", "`a.md`’s, {}", "`a.md`'s section {}",
                 "`a.md` (section {} holds it)", "a.md's, section {}", "a.md's, {}",
                 "a.md's section {}", "a.md (section {} holds it)")
        citations = "\n\n".join(form.format(n) for form in forms for n in ("2.1", "9"))
        self.write(f"{DESIGN}/c.md", "# c\n\n" + citations
                   + "\n\nRead a.md's 32 bytes and `a.md`'s 32 bytes.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        findings = result.stdout.splitlines()
        self.assertEqual(len(findings), len(forms), result.stdout)
        self.assertTrue(all(f"section {DESIGN}/a.md 9 (" in line for line in findings), result.stdout)

    def test_its_with_a_capital_is_the_cited_files(self):
        sentences = [f"{case(word)} sections 7 and 8 are stale."
                     for word in ("its", "their", "that", "this")
                     for case in (str.lower, str.title, str.upper)]
        self.write(f"{DESIGN}/c.md", "# c\n\nSee [a](a.md). " + " ".join(sentences)
                   + "\n\nSee section 9 here.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn(f"section-self {DESIGN}/c.md 9", result.stdout)

    def test_its_after_another_trees_path_is_that_trees(self):
        self.write("jig/docs/design/domain/e.md", "# e\n\n## 1. One\n")
        self.write("jig/docs/design/domain/t.md", "# t\n\n## 4. Four\n\n## 9. Nine\n")
        self.write("temper/docs/design/domain/t.md", "# t\n\n## 4. Four\n\n## 7. Seven\n\n## 9. Nine\n")
        self.write("temper/docs/design/c.md",
                   "# c\n\njig's `domain/e.md`, section 1, and its `domain/t.md`, sections 4 and 9.\n\n"
                   "jig's `domain/e.md`, section 1, and its `domain/t.md`, sections 4 and 7.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn("section jig/docs/design/domain/t.md 7", result.stdout)

    def test_its_uses_the_nearest_explicit_owner_in_the_same_sentence(self):
        self.write("jig/docs/design/e.md", DOC)
        self.write("smith/docs/design/e.md", DOC)
        self.write("smith/docs/design/t.md", DOC)
        self.write("jig/docs/design/t.md", "# t\n")
        self.write("temper/docs/design/t.md", "# t\n\n## 7. Seven\n")
        self.write("temper/docs/design/c.md",
                   "# c\n\njig's `e.md`, smith's `e.md`, and its `t.md`, section 2.1.\n\n"
                   "smith's `e.md`. Its `t.md`, section 7.\n\n"
                   "smith's `e.md`, but `t.md`, section 7.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_an_rfcs_parenthesised_section_is_the_rfcs(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\nRFC 9500's `testRSA2048` (section 2.1) supplies the key.\n\n"
                   "RFC 9500’s test key (section 2.1) and RFC 9500's key (section 2.1).\n\n"
                   "RFC 9500's (section 2.1) and RFC 6749, section 5.1.\n\n"
                   "RFC 9500's second test key (section 9).\n\n"
                   "Our `testRSA2048` (section 9) supplies the key.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        findings = result.stdout.splitlines()
        self.assertEqual(len(findings), 2, result.stdout)
        self.assertTrue(all(f"section-self {DESIGN}/c.md 9 (" in line for line in findings), result.stdout)

    def test_a_count_after_a_path_is_not_a_section(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\nskein's `a.md`, 21 places; `a.md`, 2 places.\n\n"
                   "See `a.md`, 9, and `gone.md`, 21 places.\n\n"
                   "See `a.md`, section 8 places the rule here.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 3, result.stdout)
        self.assertIn(f"section {DESIGN}/a.md 9", result.stdout)
        self.assertIn(f"section {DESIGN}/a.md 8", result.stdout)
        self.assertIn("path gone.md", result.stdout)

    def test_a_status_file_by_step_labels_steps(self):
        self.write(f"{DESIGN}/a.status.md", "# Status\n\nBy step:\n\n- **14, 22:** waiting.\n")
        self.write(f"{DESIGN}/b.status.md", "# Status\n\n**Not yet:** 14: waiting.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn(f"status-label {DESIGN}/b.md 14", result.stdout)

    def test_an_in_flight_tag_on_a_status_entry_passes(self):
        self.write(f"{DESIGN}/a.status.md",
                   "# Status\n\n- **Not yet:** 2.1: text [in flight: change 12]\n"
                   "- **Not yet:** 2.1: more [in flight: some-name]\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_by_step_must_precede_the_first_label_and_only_skips_labels(self):
        self.write(f"{DESIGN}/a.status.md",
                   "# Status\n\n- **2:** waiting. By step:\n\n- **14:** waiting.\n")
        self.write(f"{DESIGN}/b.status.md",
                   "# Status\n\nBy step:\n\n- **14:** waiting; see section 9.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 2, result.stdout)
        self.assertIn(f"status-label {DESIGN}/a.md 14", result.stdout)
        self.assertIn(f"section-self {DESIGN}/b.md 9", result.stdout)

    def test_a_list_items_heading_path_owns_its_bare_sections(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n- **`a.md`:** 1, the first; section 2, the second.\n"
                   "  Another sentence with `b.md`; section 2.1 still belongs to the heading.\n"
                   "  See section 5 for the missing rule.\n"
                   "6. **a.md:** A different item. Its state (section 2.1) is defined.\n"
                   "  Section references include section 5 too.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        findings = result.stdout.splitlines()
        self.assertEqual(len(findings), 2, result.stdout)
        self.assertTrue(all(f"section-self {DESIGN}/c.md|{DESIGN}/a.md 5 (" in line
                            for line in findings), result.stdout)

    def test_a_heading_path_does_not_own_the_next_list_item(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n- **`a.md`:** See section 2.1.\n"
                   "- A different item; section 2.1 is local.\n\n"
                   "Outside the list, section 2.1 is local.\n\n"
                   "- **`gone.md`:** A missing heading path.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 3, result.stdout)
        self.assertEqual(result.stdout.count(f"section-self {DESIGN}/c.md 2.1 ("), 2, result.stdout)
        self.assertIn("path gone.md", result.stdout)

    def test_a_link_to_a_tracked_page_resolves(self):
        self.write(f"{DESIGN}/page.html", "<p>A tracked page.</p>\n")
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n[p](page.html) and [q](page.html?world=x&step=5#part) exist.\n\n"
                   "[g](gone.html) does not.\n")
        self.commit("head")
        self.write(f"{DESIGN}/gone.html", "<p>Untracked.</p>\n")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn("path gone.html", result.stdout)

    def test_a_page_must_be_tracked_at_the_checked_commit(self):
        self.write(f"{DESIGN}/page.html", "<p>A tracked page.</p>\n")
        self.write(f"{DESIGN}/c.md", "# c\n\n[p](page.html?world=x#part) exists.\n")
        self.commit("linked page")
        self.git("rm", f"{DESIGN}/page.html")
        self.commit("remove page")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn("path page.html (", result.stdout)
        self.assertEqual(self.run_check("--all", "--head", "HEAD~1").returncode, 0)

    def test_removing_a_cited_section_fails_where_it_is_cited(self):
        self.write(f"{DESIGN}/a.md", DOC.replace("### 2.1 Part", "### 2.2 Part"))
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/b.md:5: section {DESIGN}/a.md 2.1", result.stdout)

    def test_a_broken_citation_already_on_the_base_passes(self):
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n\nAs `a.md`, 9 says.\n")
        self.commit("broken base")
        self.write(f"{DESIGN}/c.md", "# c\n\n## 1. One\n\nText.\n")
        self.commit("head")
        self.assertEqual(self.since_base().returncode, 0)
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/a.md 9", result.stdout)

    def test_a_second_copy_of_a_broken_citation_fails(self):
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n\nAs `a.md`, 9 says.\n")
        self.commit("broken base")
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n\nAs `a.md`, 9 says.\n\nAgain `a.md`, 9.\n")
        self.commit("head")
        self.assertEqual(self.since_base().returncode, 1)

    def test_a_renamed_file_keeps_its_old_findings(self):
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n\nAs `a.md`, 9 says, at length.\n")
        self.commit("broken base")
        self.git("mv", f"{DESIGN}/b.md", f"{DESIGN}/c.md")
        self.commit("rename")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout)

    def test_code_is_read_in_comments_only(self):
        self.write("skein/crates/k/src/lib.rs",
                   '//! The kit (skein/docs/design/a.md, 2.1).\n'
                   'const FIXTURE: &str = "Missing changes/40.md";\n'
                   'const URL: &str = r#"{"url":"http://host/raw/notes.md"}"#;\n'
                   'fn f() {} // the rule is gone.md\'s\n')
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("changes/40.md", result.stdout)
        self.assertNotIn("notes.md", result.stdout)
        self.assertIn("skein/crates/k/src/lib.rs:4: path gone.md", result.stdout)

    def test_dates_and_rfcs_are_not_citations(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n## 1. One\n\nDecided with `a.md`, 2026-10-05; RFC 6749, section 5.1, allows it.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 0, result.stdout)

    def test_hearths_documents_are_checked_as_a_trees(self):
        self.write("hearth/docs/design/domain/store.md", "# store\n\n## 5. Five\n\n### 5.2 Two\n")
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n## 1. One\n\nAs hearth's `domain/store.md`, 5.2, says, and hearth's "
                   "`domain/store.md`, 5.3, and hearth's `domain/gone.md`, 1.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("store.md 5.2", result.stdout)
        self.assertIn("hearth/docs/design/domain/store.md 5.3 (missing)", result.stdout)
        self.assertIn("path domain/gone.md", result.stdout)

    def test_another_repositorys_document_is_refused(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n## 1. One\n\nAs the probe repository's `docs/design/a.md`, 2.1, says.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/c.md:5: path docs/design/a.md (outside)", result.stdout)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)

    def test_a_possessive_is_no_exception(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\n## 1. One\n\nAs the probe's `docs/design/gone.md`, 4, says.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/c.md:5: path docs/design/gone.md", result.stdout)

    def test_parenthesis_keeps_explicit_tree_owner(self):
        self.write("temper/docs/design/a.md", "# a\n\n## 9. Nine\n")
        self.write("temper/docs/design/c.md", "# c\n\nskein's (`a.md`, section 2.1).\n")
        self.commit("parenthesised owner")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_parenthesis_after_owner_words_ends_the_owner(self):
        self.write("temper/docs/design/a.md", "# a\n\n## 9. Nine\n")
        self.write("temper/docs/design/c.md", "# c\n\nskein's client wire (`a.md`, section 9).\n")
        self.commit("parenthesis after words")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_suffix_readings_match_the_archive_despite_creation_order(self):
        self.write("smith/docs/design/view.md", "# view\n\n## 7. Seven\n")
        self.write("jig/docs/design/view.md", "# view\n\n## 8. Eight\n")
        self.write("temper/docs/design/ref.md", "# ref\n\nSee `view.md`.\n")
        self.commit("suffix candidates")
        reader = runpy.run_path(str(SCRIPT))
        tree = reader["Tree"](str(self.root), set(self.git("ls-files").splitlines()))
        cite, = reader["citations"](tree, "temper/docs/design/ref.md", ["See `view.md`."], False)
        self.assertEqual(cite.target, "jig/docs/design/view.md")
        self.assertEqual({r.target for r in cite.readings},
                         {"jig/docs/design/view.md", "smith/docs/design/view.md"})

    def test_a_determiners_repository_is_this_one(self):
        self.write(f"{DESIGN}/c.md",
                   "# c\n\nA gate is a repository's (`a.md`, 2.1); the repository's `a.md`, 9, is gone.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"section {DESIGN}/a.md 9", result.stdout)
        self.assertNotIn("(outside)", result.stdout)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)

    def test_root_guides_and_tools_markdown_are_read(self):
        for rel in ("DESIGN.md", "CODING.md", "tools/t/README.md"):
            self.write(rel, "See `gone.md`.\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        for rel in ("DESIGN.md", "CODING.md", "tools/t/README.md"):
            self.assertIn(f"{rel}:1: path gone.md", result.stdout)
        self.assertEqual(len(result.stdout.splitlines()), 3, result.stdout)

    def test_plans_are_not_read(self):
        self.write("skein/docs/plan/p/tasks/t.md", "# t\n\nDelete `../../../design/a.md`, 2.1.\n")
        self.write("skein/docs/plan/p/plan.toml", "# Deletes `../../design/gone.md`.\n")
        self.commit("plan")
        self.write(f"{DESIGN}/a.md", DOC.replace("### 2.1 Part", "### 2.2 Part"))
        self.write(f"{DESIGN}/b.md", "# b\n\n## 1. One\n")
        self.commit("head")
        self.assertEqual(self.since_base().returncode, 0)

    def test_allow_txt_excuses_a_listed_citation(self):
        self.write(f"{DESIGN}/c.md", "# c\n\n## 1. One\n\nThe probe's `CONTRIBUTING.md`.\n")
        self.write("tools/citations/allow.txt", f"{DESIGN}/c.* CONTRIBUTING.md # the probe repository's file\n")
        self.commit("head")
        self.assertEqual(self.since_base().returncode, 0)

    def test_an_allow_line_without_a_reason_is_refused(self):
        self.write("tools/citations/allow.txt", f"{DESIGN}/c.md gone.md\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 2)
        self.assertIn("allow.txt:1", result.stderr)

    def status_page(self):
        # The page cites these paths and sections even in a per-test repository.
        self.write("DESIGN.md", "# Design\n\n## 2. Status files\n\n## 4. Keeping them\n")
        self.write("tools/citations/status.py", "")
        return runpy.run_path(str(SCRIPT.with_name("status.py")))["page"]("skein")

    def test_a_sized_trees_fixed_page_passes(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/STATUS.md", self.status_page())
        self.commit("fixed page")
        for args in (("--all",), ("--base", "HEAD~1")):
            with self.subTest(args=args):
                result = self.run_check(*args)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_changed_fixed_page_fails_even_when_unchanged_from_base(self):
        self.write("tools/citations/sized.txt", "skein\n")
        page = self.status_page()
        self.write(f"{DESIGN}/STATUS.md", page)
        self.commit("fixed page")
        for text in (page + "One more line.\n", page.replace("\n", "\r\n")):
            self.write(f"{DESIGN}/STATUS.md", text)
            self.commit("changed page")
            for args in (("--all",), ("--base", "HEAD~1"), ("--base", "HEAD")):
                with self.subTest(text=text, args=args):
                    result = self.run_check(*args)
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertEqual(result.stdout, f"{DESIGN}/STATUS.md: STATUS.md is a fixed page "
                                     "(DESIGN.md, 4): put the gap in its document's status file\n")
                    self.assertIn("python3 -I -B tools/citations/status.py --page TREE", result.stderr)

    def test_an_unsized_trees_page_is_not_fixed(self):
        self.write("tools/citations/sized.txt", "temper\n")
        self.write(f"{DESIGN}/STATUS.md", "Any text.\n")
        self.commit("unsized page")
        for args in (("--all",), ("--base", "HEAD~1")):
            result = self.run_check(*args)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_mockups_page_is_not_fixed(self):
        self.write("tools/citations/sized.txt", "temper\n")
        self.write("temper/docs/design/client/web/mockups/STATUS.md", "Any text.\n")
        self.commit("mockups page")
        for args in (("--all",), ("--base", "HEAD~1")):
            result = self.run_check(*args)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_sized_tree_without_a_page_needs_no_status_script(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write("tools/citations/citations.py", SCRIPT.read_text())
        self.write("DESIGN.md", "# Design\n\n## 5. Document limits\n")
        self.write("skein/docs/design/data/kv.md", "# Key-value data\n")
        self.write("temper/docs/design/testing/reference-case.md", "# Reference case\n")
        self.commit("no page or status script")
        for args in (("--all",), ("--base", "HEAD~1")):
            result = subprocess.run((sys.executable, "-I", "-B", "tools/citations/citations.py", *args),
                                    cwd=self.root, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def with_base(self, base="HEAD~1"):
        for args in (("--base", base), ("--all", "--mark-base", base)):
            yield self.run_check(*args)

    def test_a_sized_tree_passes_the_split_mark(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * 48_000 + "\n")
        self.commit("under the split mark")
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * 49_200 + "\n")
        self.commit("over the split mark, under the limit")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for result in self.with_base():
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertEqual(result.stdout, f"{DESIGN}/c.md: size 49,206 bytes, past the 49,152-byte mark, "
                             "at or under it at HEAD~1: split it along its concepts with tools/citations/move.py, "
                             "each piece under 40 KB, or put a new concept in a document of its own "
                             "(DESIGN.md, 5); don't cut text to fit. A split is a design edit, so an agent "
                             "that may not edit design asks the goal's designer or coordinator for it\n")
            self.assertIn("citations: design documents crossing the 49,152-byte mark since HEAD~1: 1", result.stderr)

    def test_the_mark_passes_at_the_head_and_counts_as_under_at_the_base(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", "x" * 49_152)
        self.commit("at the mark")
        for result in self.with_base():
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.write(f"{DESIGN}/c.md", "x" * 49_153)
        self.commit("one byte over the mark")
        for result in self.with_base():
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn(f"{DESIGN}/c.md: size 49,153 bytes, past the 49,152-byte mark", result.stdout)

    def test_a_new_document_can_cross_the_mark(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", "x" * 49_153)
        self.commit("new document over the mark")
        for result in self.with_base():
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertIn(f"{DESIGN}/c.md: size 49,153 bytes, past the 49,152-byte mark", result.stdout)

    def test_a_document_already_over_the_mark_may_grow_and_move(self):
        line = "x" * 99 + "\n"
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", line * 495)
        self.commit("already over the mark")
        self.write(f"{DESIGN}/c.md", line * 600)
        self.commit("grown under the limit")
        for result in self.with_base():
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.git("mv", f"{DESIGN}/c.md", f"{DESIGN}/new name.md")
        self.commit("moved")
        for result in self.with_base("HEAD~2"):
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_drafts_and_companion_files_may_cross_the_mark(self):
        self.write("tools/citations/sized.txt", "skein\n")
        paths = ("draft/d.md", "draft/archive/e.md", "c.status.md", "c.notes.md", "c.execution.md")
        for path in paths:
            self.write(f"{DESIGN}/{path}", "x" * 48_000)
        self.commit("under the mark")
        for path in paths:
            self.write(f"{DESIGN}/{path}", "x" * 49_206)
        self.commit("over the mark")
        for result in self.with_base():
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_mark_base_keeps_all_citation_and_limit_findings(self):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", "See `missing.md`.\n" + "x" * 65_536)
        self.commit("broken citation and oversized document")
        result = self.run_check("--all", "--mark-base", "HEAD")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(f"{DESIGN}/c.md:1: path missing.md", result.stdout)
        self.assertIn("over the 65,536-byte limit", result.stdout)
        self.assertEqual(self.run_check("--base", "HEAD").returncode, 0)

    def blobless_checkout(self, *, grow=False, rename=False):
        self.write("tools/citations/sized.txt", "skein\n")
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * 47_994 + "\n")
        self.write(f"{DESIGN}/already-over.md", "y" * 49_206)
        self.write("outside.py", "value = 1\n")
        self.write("outside.md", "# Base\n")
        self.commit("base sizes")
        base = self.git("rev-parse", "HEAD").strip()
        self.write("outside.py", "value = 2\n")
        self.write("outside.md", "# Head\n")
        if grow:
            self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * 49_200 + "\n")
        if rename:
            self.git("mv", f"{DESIGN}/c.md", f"{DESIGN}/renamed.md")
        self.commit("head sizes")
        self.git("config", "uploadpack.allowFilter", "true")
        clone = self.root / "blobless"
        env = dict(os.environ, GIT_ALLOW_PROTOCOL="file", GIT_NO_LAZY_FETCH="0")
        subprocess.run(("git", "clone", "--quiet", "--no-checkout", "--filter=blob:none",
                        self.root.as_uri(), str(clone)), env=env, check=True, capture_output=True)
        subprocess.run(("git", "checkout", "--quiet", "--detach", "HEAD"), cwd=clone,
                       env=env, check=True, capture_output=True)
        offline = dict(os.environ, GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="")
        return clone, base, offline

    def assert_blob_absent(self, clone, base, rel, env):
        blob = self.git("rev-parse", f"{base}:{rel}").strip()
        result = subprocess.run(("git", "cat-file", "-e", blob), cwd=clone, env=env, capture_output=True)
        self.assertNotEqual(result.returncode, 0, f"{base}:{rel} is present in the blob-less clone")

    def test_unchanged_documents_need_no_base_sizes_in_a_blobless_checkout(self):
        clone, base, offline = self.blobless_checkout()
        trace = self.root / "git-trace"
        result = self.run_check("--all", "--mark-base", base, cwd=clone,
                                env=dict(offline, GIT_TRACE=str(trace)))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertEqual(result.stderr, "citations: 0 broken in HEAD\n")
        self.assertNotIn("git cat-file -s", trace.read_text())
        for rel in ("outside.py", "outside.md"):
            self.assert_blob_absent(clone, base, rel, offline)

    def test_missing_base_size_in_a_blobless_checkout_warns(self):
        clone, base, offline = self.blobless_checkout(grow=True)
        rel = f"{DESIGN}/c.md"
        self.assert_blob_absent(clone, base, rel, offline)
        result = self.run_check("--all", "--mark-base", base, cwd=clone, env=offline)
        self.assert_mark_warning(result, rel, base)
        self.assert_blob_absent(clone, base, rel, offline)

    def test_unreadable_rename_in_a_blobless_checkout_warns(self):
        clone, base, offline = self.blobless_checkout(grow=True, rename=True)
        self.assert_blob_absent(clone, base, f"{DESIGN}/c.md", offline)
        result = self.run_check("--all", "--mark-base", base, cwd=clone, env=offline)
        self.assert_mark_warning(result, f"{DESIGN}/renamed.md", base)

    def assert_mark_warning(self, result, rel, base):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertEqual(result.stderr,
                         f"citations: {rel}: its size at {base} isn't in this checkout; held to the limit alone\n"
                         "citations: 0 broken in HEAD\n")

    def test_an_unknown_mark_base_fails_even_without_candidates(self):
        result = self.run_check("--all", "--mark-base", "refs/heads/missing")
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("refs/heads/missing", result.stderr)

    def test_a_sized_tree_refuses_a_document_crossing_the_limit(self):
        self.write("tools/citations/sized.txt", "skein  # sized\n")
        self.commit("sized")
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * (64 * 1024))
        self.commit("head")
        for result in self.with_base():
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            self.assertEqual(result.stdout, f"{DESIGN}/c.md: size 65,541 bytes, over the 65,536-byte limit: "
                             "split it along its concepts, each piece under 40 KB (DESIGN.md, 5); "
                             "don't cut text to fit\n")

    def test_a_document_already_over_the_limit_may_shrink_or_move_but_not_grow(self):
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * (70 * 1024))
        self.write("tools/citations/sized.txt", "skein\n")
        self.commit("over")
        self.write(f"{DESIGN}/c.md", "# c\n\n" + "x" * (69 * 1024))
        self.commit("shrunk")
        self.assertEqual(self.since_base().returncode, 0)
        self.git("mv", f"{DESIGN}/c.md", f"{DESIGN}/d.md")
        self.commit("moved")
        self.assertEqual(self.since_base().returncode, 0)
        self.write(f"{DESIGN}/d.md", "# c\n\n" + "x" * (69 * 1024 + 1))
        self.commit("grown")
        result = self.since_base()
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"{DESIGN}/d.md: size", result.stdout)
        self.assertEqual(self.run_check("--all").returncode, 1)

    def test_an_unsized_tree_has_no_limit_or_mark(self):
        self.write("tools/citations/sized.txt", "temper\n")
        self.write(f"{DESIGN}/c.md", "x" * (70 * 1024))
        self.write(f"{DESIGN}/d.md", "x" * 49_153)
        self.commit("head")
        for result in self.with_base():
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_sized_txt_names_only_trees(self):
        self.write("tools/citations/sized.txt", "skein\nnotes\n")
        self.commit("head")
        result = self.since_base()
        self.assertEqual(result.returncode, 2)
        self.assertIn("not a tree: notes", result.stderr)

    def test_usage(self):
        for args in ((), ("--all", "--base", "HEAD"), ("--base", "HEAD", "--mark-base", "HEAD"),
                     ("--mark-base", "HEAD"), ("--all", "--mark-base"), ("--all", "--mark-base", "--all")):
            with self.subTest(args=args):
                result = self.run_check(*args)
                self.assertEqual(result.returncode, 2)
                self.assertIn("Usage, from the repository root:", result.stderr)


if __name__ == "__main__":
    unittest.main()
