"""Regression checks for the citation checker, on small repositories built per test."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("citations.py").resolve()
CONVERTED = "tools/citations/converted.txt"
CONTRACT = "temper/docs/design/protocol/wire.md"
CONTRACT_LINE = "Contract: the wire form; old clients read it.\n"
OLD = "# a\n\n## 1. One\n\nText.\n\n## 2. Two\n\n### 2.1 Part\n\nText.\n"


class Citations(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="citations-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "test")
        self.write("skein/docs/design/a.md", OLD)
        self.write("skein/docs/design/b.md", "# b\n\nAs `a.md`, 2.1, says; see `gone.md`.\n")
        self.write(CONVERTED, "# The converted trees.\n")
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

    def run_check(self, *args):
        return subprocess.run((sys.executable, "-I", "-B", str(SCRIPT), *args), cwd=self.root,
                              capture_output=True, text=True)

    def check(self, *lines):
        """Run --all and expect these stdout lines: exit 1 with any, 0 with none."""
        result = self.run_check("--all")
        self.assertEqual(result.stdout.splitlines(), list(lines), result.stderr)
        self.assertEqual(result.returncode, 1 if lines else 0, result.stderr)
        return result

    def list_trees(self, *trees):
        self.write(CONVERTED, "# The converted trees.\n" + "".join(f"{tree}\n" for tree in trees))

    def test_old_documents_are_not_read(self):
        # A renumbered section another old document cites, and an old document's dead path.
        self.write("skein/docs/design/a.md", OLD.replace("### 2.1 Part", "### 2.2 Part"))
        self.write("skein/docs/design/c.md", "# c\n\nSee `a.md`, section 2.1, and `gone.md`.\n")
        self.write("skein/docs/design/a.status.md", "# a: status\n\n- **Not yet:** 2.1: A gap.\n")
        self.write("DESIGN.md", "# Design\n\nSee `gone.md`.\n")
        self.write("skein/docs/design/STATUS.md", "# skein: status\n\nAnything at all.\n")
        self.commit("renumber")
        result = self.check()
        self.assertEqual(result.stderr, "citations: 0 broken in HEAD\n")

    def test_a_contract_is_read_wherever_it_is(self):
        self.write(CONTRACT, CONTRACT_LINE + "\n# Wire\n\nSee [the codec](codec.md) and `gone.md`.\n")
        self.write("tools/t/cli.md", CONTRACT_LINE + "\nSee `../../skein/docs/design/a.md`, 7, and `lost.md`.\n")
        self.write("tools/t/notes.md", "Not a contract.\n" + CONTRACT_LINE + "\nSee `lost.md`.\n")
        self.commit("contracts")
        self.check(f"{CONTRACT}:5: path codec.md (rel-dead): See [the codec](codec.md) and `gone.md`.",
                   f"{CONTRACT}:5: path gone.md (rel-dead): See [the codec](codec.md) and `gone.md`.",
                   "tools/t/cli.md:3: path lost.md (rel-dead): See `../../skein/docs/design/a.md`, 7, and `lost.md`.")

    def test_an_unbuilt_list_is_read_wherever_it_is(self):
        self.write("jig/docs/design/store/unbuilt.md",
                   "- A sweep, from [sweep](sweep.md).\n- From [b](../../../../skein/docs/design/b.md).\n")
        self.commit("unbuilt")
        self.check("jig/docs/design/store/unbuilt.md:1: path sweep.md (rel-dead): - A sweep, from [sweep](sweep.md).")

    def test_an_unbuilt_list_names_its_sources_unchecked(self):
        # A source named, not linked, may be a draft its conversion deleted.
        self.write("jig/docs/design/store/unbuilt.md",
                   "- A sweep, from sweep.md.\n- A cache, from `draft/foo.md`.\n- A lock, from `name.md, 3`.\n")
        self.write("skein/docs/foundation/unbuilt.md", "- A rule, from `gone.md`.\n")
        self.commit("unbuilt")
        self.check()

    def test_the_foundation_is_read(self):
        self.write("skein/docs/foundation/rules.md", "# Rules\n\nThe [notes](notes.md) say why.\n")
        self.write("skein/docs/foundation/notes.status.md", "# Notes: status\n\nSee `programming.md`.\n")
        self.commit("foundation")
        self.check("skein/docs/foundation/notes.status.md:3: path programming.md (rel-dead): See `programming.md`.",
                   "skein/docs/foundation/rules.md:3: path notes.md (rel-dead): The [notes](notes.md) say why.")

    def test_only_a_listed_trees_maps_are_read(self):
        for tree in ("smith", "hearth"):
            self.write(f"{tree}/docs/design/README.md", "# Map\n\nSee [store](store/README.md).\n")
            self.write(f"{tree}/docs/design/store/README.md", "# Store\n\nSee `gone.md`.\n")
            self.write(f"{tree}/docs/design/store/kv.md", "# KV\n\nSee `lost.md`.\n")
        self.write("smith/README.md", "# smith\n\nSee `lost.md`.\n")
        self.list_trees("smith")
        self.commit("maps")
        self.check("smith/docs/design/store/README.md:3: path gone.md (rel-dead): See `gone.md`.")

    def test_a_map_reads_owners(self):
        self.write("jig/docs/design/domain/e.md", "# e\n")
        self.write("jig/docs/design/domain/t.md", "# t\n")
        self.write("smith/docs/design/README.md",
                   "# Map\n\njig's `domain/e.md` and its `domain/t.md`.\n\n"
                   "skein's (`a.md`) and hearth's `gone.md`.\n")
        self.list_trees("smith")
        self.commit("owners")
        self.check("smith/docs/design/README.md:5: path gone.md (cross-dead): skein's (`a.md`) and hearth's `gone.md`.")

    def test_links_resolve_to_tracked_files_with_queries_and_anchors(self):
        self.write("skein/docs/design/page.html", "<p>A page.</p>\n")
        self.write(CONTRACT, CONTRACT_LINE + "\n[p](../../../../skein/docs/design/page.html?x=1#part), "
                   "[here](#wire), [web](https://example.invalid/a.md) and "
                   "[g](../../../../skein/docs/design/gone.html).\n\n```\nSee `fenced.md`.\n```\n")
        self.commit("links")
        self.write("skein/docs/design/gone.html", "<p>Untracked.</p>\n")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual([line.split(" (")[0] for line in result.stdout.splitlines()],
                         [f"{CONTRACT}:3: path ../../../../skein/docs/design/gone.html"])

    def test_another_repositorys_document_is_refused(self):
        self.write(CONTRACT, CONTRACT_LINE + "\nAs the probe repository's `skein/docs/design/a.md` says, and "
                   "the repository's `skein/docs/design/a.md`.\n")
        self.commit("outside")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
        self.assertIn(f"{CONTRACT}:3: path skein/docs/design/a.md (outside)", result.stdout)

    def test_allow_txt_excuses_a_listed_citation(self):
        self.write(CONTRACT, CONTRACT_LINE + "\nThe probe's `CONTRIBUTING.md` and `gone.md`.\n")
        self.write("tools/citations/allow.txt",
                   "# Excused.\ntemper/docs/*/protocol/w*.md CONTRIBUTING.md # the probe's file\n")
        self.commit("allow")
        self.check(f"{CONTRACT}:3: path gone.md (rel-dead): The probe's `CONTRIBUTING.md` and `gone.md`.")
        self.write("tools/citations/allow.txt", f"{CONTRACT} * # every target\n")
        self.commit("allow all")
        self.check()

    def test_an_allow_line_without_a_reason_is_refused(self):
        self.write("tools/citations/allow.txt", f"{CONTRACT} gone.md\n")
        self.commit("allow")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 2)
        self.assertIn("allow.txt:1", result.stderr)

    def test_the_maps_budgets(self):
        area, top = "smith/docs/design/store/README.md", "smith/docs/design/README.md"
        self.write(top, "x" * 16384)
        self.write(area, "x" * 8192)
        self.write("smith/docs/design/store/kv.md", "x" * 70000)
        self.write("hearth/docs/design/README.md", "x" * 20000)
        self.list_trees("smith")
        self.commit("at the budgets")
        self.check()
        self.write(top, "x" * 16385)
        self.write(area, "x" * 8193)
        self.commit("over the budgets")
        result = self.check(f"{top}: size 16,385 bytes, over its 16,384-byte map budget: "
                            "split the area along its concepts (DESIGN.md)",
                            f"{area}: size 8,193 bytes, over its 8,192-byte map budget: "
                            "split the area along its concepts (DESIGN.md)")
        self.assertIn("citations: 2 maps over their budget", result.stderr)

    def test_a_contract_has_no_budget(self):
        self.write("smith/docs/design/README.md", CONTRACT_LINE + "x" * 17000)
        self.write("smith/docs/design/store/README.md", CONTRACT_LINE + "x" * 9000)
        self.list_trees("smith")
        self.commit("contracts as maps")
        self.check()

    def test_the_list_names_only_trees(self):
        self.list_trees("skein", "notes")
        self.commit("list")
        result = self.run_check("--all")
        self.assertEqual(result.returncode, 2)
        self.assertIn("not a tree: notes", result.stderr)

    def test_the_head_is_the_committed_tree(self):
        self.write(CONTRACT, CONTRACT_LINE + "\n[p](../../../../skein/docs/design/page.html).\n")
        self.write("skein/docs/design/page.html", "<p>A page.</p>\n")
        self.commit("linked page")
        self.git("rm", "-q", "skein/docs/design/page.html")
        self.commit("remove page")
        self.write("skein/docs/design/page.html", "<p>Untracked.</p>\n")
        self.assertEqual(self.run_check("--all").returncode, 1)
        result = self.run_check("--all", "--head", "HEAD~1")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stderr, "citations: 0 broken in HEAD~1\n")

    def test_usage(self):
        for args in ((), ("--base", "HEAD"), ("--all", "--base", "HEAD"), ("--all", "--mark-base", "HEAD"),
                     ("--all", "--head"), ("--all", "--head", "--all")):
            with self.subTest(args=args):
                result = self.run_check(*args)
                self.assertEqual(result.returncode, 2)
                self.assertIn("Usage, from the repository root:", result.stderr)
        result = self.run_check("--all", "--head", "nowhere")
        self.assertEqual(result.returncode, 2)
        self.assertTrue(result.stderr.startswith("citations: "), result.stderr)


if __name__ == "__main__":
    unittest.main()
