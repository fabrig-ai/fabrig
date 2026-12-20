#!/usr/bin/env python3
"""Offline checks for tools/tests/build's choice of trees."""

from pathlib import Path
import runpy
import unittest

BUILD = runpy.run_path(str(Path(__file__).resolve().with_name('build')))
READ = ['temper/docs/design/client/web/journeys/**', '.temper/ci.toml']
ALL = ['skein', 'smith', 'jig', 'temper', 'hearth']


def trees(*paths):
    return BUILD['reached'](BUILD['touched'](set(paths), READ))


class Trees(unittest.TestCase):
    def test_a_tree_reaches_itself_and_the_trees_built_on_it(self):
        self.assertEqual(trees('temper/crates/a/src/lib.rs'), ['temper'])
        self.assertEqual(trees('jig/crates/a/src/lib.rs'), ['jig', 'temper'])
        self.assertEqual(trees('smith/crates/a/Cargo.toml'), ['smith', 'jig', 'temper'])
        self.assertEqual(trees('hearth/crates/a/src/lib.rs'), ['hearth'])
        self.assertEqual(trees('skein/crates/a/src/lib.rs'), ALL)
        self.assertEqual(trees('hearth/a.rs', 'jig/a.rs'), ['jig', 'temper', 'hearth'])

    def test_docs_reach_no_tree_unless_tests_read_them(self):
        self.assertEqual(trees('temper/docs/design/README.md', 'README.md', 'tools/tiers/run'), [])
        self.assertEqual(trees('temper/docs/design/client/web/journeys/a/walk'), ['temper'])

    def test_the_workspace_the_gate_and_read_files_reach_every_tree(self):
        for path in ('Cargo.lock', 'Cargo.toml', '.cargo/config.toml', 'rust-toolchain.toml',
                     '.forgejo/workflows/gate.yml', 'tools/tests/run', '.temper/ci.toml'):
            self.assertEqual(trees(path), ALL, path)
        self.assertEqual(trees('Cargo.toml.orig', '.temper/ways.toml'), [])

    def test_the_listed_globs_skip_comments_and_test_names(self):
        globs = BUILD['read_globs'](Path(__file__).resolve().parents[2] / BUILD['READ'])
        self.assertIn('.temper/ci.toml', globs)
        self.assertFalse(any(glob.startswith('#') or ' ' in glob for glob in globs))


if __name__ == '__main__':
    unittest.main()
