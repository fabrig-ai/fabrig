#!/usr/bin/env python3
"""Offline checks for tools/tests/build's choice of trees."""

from pathlib import Path
import runpy
import unittest

BUILD = runpy.run_path(str(Path(__file__).resolve().with_name('build')))
ALL = ['skein', 'smith', 'jig', 'temper', 'hearth']


def trees(*paths):
    return BUILD['reached'](BUILD['touched'](set(paths)))


class Trees(unittest.TestCase):
    def test_a_tree_reaches_itself_and_the_trees_built_on_it(self):
        self.assertEqual(trees('temper/crates/a/src/lib.rs'), ['temper'])
        self.assertEqual(trees('jig/crates/a/src/lib.rs'), ['jig', 'temper'])
        self.assertEqual(trees('smith/crates/a/Cargo.toml'), ['smith', 'jig', 'temper'])
        self.assertEqual(trees('hearth/crates/a/src/lib.rs'), ['hearth'])
        self.assertEqual(trees('skein/crates/a/src/lib.rs'), ALL)
        self.assertEqual(trees('hearth/a.rs', 'jig/a.rs'), ['jig', 'temper', 'hearth'])

    def test_docs_and_other_files_reach_no_tree(self):
        for path in ('temper/docs/design/README.md', 'temper/docs/design/client/web/journeys/a/walk',
                     'README.md', 'tools/tiers/run', '.temper/ci.toml', 'Cargo.toml.orig'):
            self.assertEqual(trees(path), [], path)

    def test_the_workspace_and_the_gate_reach_every_tree(self):
        for path in ('Cargo.lock', 'Cargo.toml', '.cargo/config.toml', 'rust-toolchain.toml',
                     '.forgejo/workflows/gate.yml', 'tools/tests/run'):
            self.assertEqual(trees(path), ALL, path)


if __name__ == '__main__':
    unittest.main()
