#!/usr/bin/env python3
"""Check the runner's results command and its JUnit wire form."""

from contextlib import redirect_stderr
import io
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET


COMMAND = Path(__file__).with_name('results.py').resolve()
PASSING_CASE = '<testcase classname="bin-a" name="t::pass"/>'


class ResultsTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.out = self.root / 'results.xml'

    def suite(self, filename, cases):
        (self.root / filename).write_text(f'<testsuite>{cases}</testsuite>', encoding='utf-8')
        return filename

    def cli(self, *args):
        return subprocess.run([sys.executable, '-I', '-B', COMMAND, *args], cwd=self.root,
                              capture_output=True, text=True)

    def collect(self, *inputs):
        return self.cli('--out', self.out.name, *inputs)

    def observations(self):
        return [(f'{case.attrib["classname"]}.{case.attrib["name"]}', [child.tag for child in case])
                for case in ET.parse(self.out).iter('testcase')]

    def test_writes_exact_compact_wire_form_and_replaces_output(self):
        self.out.write_bytes(b'old report')
        suite = self.suite('tests.xml', PASSING_CASE +
                           '<testcase classname="bin-a" name="t::fail" time="1">'
                           '<failure message="x">log</failure><system-out>output</system-out></testcase>'
                           '<testcase classname="bin-a" name="t::skip"><skipped/></testcase>')
        result = self.collect(suite)
        self.assertEqual((result.returncode, result.stderr), (0, ''))
        self.assertEqual(self.out.read_bytes(),
                         b'<?xml version="1.0" encoding="UTF-8"?>\n'
                         b'<testsuites name="results">\n'
                         b'<testsuite name="results">\n'
                         b'<testcase classname="bin-a" name="t::fail"><failure/></testcase>\n'
                         b'<testcase classname="bin-a" name="t::pass"/>\n'
                         b'<testcase classname="bin-a" name="t::skip"><skipped/></testcase>\n'
                         b'</testsuite>\n'
                         b'</testsuites>\n')

    def test_reads_only_direct_outcome_children_of_nested_cases(self):
        suite = self.suite('nested.xml', '<testsuite>'
                           '<testcase classname="bin" name="error"><skipped/><error/></testcase>'
                           '<testcase classname="bin" name="flaky">'
                           '<flakyFailure><failure/></flakyFailure></testcase>'
                           '<testcase classname="bin" name="retried">'
                           '<failure/><rerunFailure/></testcase></testsuite>')
        result = self.collect(suite)
        self.assertEqual((result.returncode, result.stderr), (0, ''))
        self.assertEqual(self.observations(), [('bin.error', ['failure']),
                                               ('bin.flaky', []),
                                               ('bin.retried', ['failure'])])

    def test_merges_duplicate_outcomes_and_sorts_full_utf8_ids(self):
        first = self.suite('first.xml', '<testcase classname="Ω" name="last"/>'
                           '<testcase classname="bin" name="wins"><skipped/></testcase>'
                           '<testcase classname="bin-" name="first"><failure/></testcase>')
        second = self.suite('second.xml', '<testcase classname="bin-" name="first"/>'
                            '<testcase classname="bin" name="wins"/>'
                            '<testcase classname="bin" name="wins"><skipped/></testcase>')
        for inputs in [(first, second), (second, first)]:
            with self.subTest(inputs=inputs):
                result = self.collect(*inputs)
                self.assertEqual((result.returncode, result.stderr), (0, ''))
                self.assertEqual(self.observations(), [('bin-.first', ['failure']),
                                                       ('bin.wins', []),
                                                       ('Ω.last', [])])

    def test_escapes_attributes_without_changing_their_values(self):
        suite = self.suite('escapes.xml', '<testcase classname="&amp;&lt;&gt;&quot;" '
                           'name="&quot;&gt;&lt;&amp;&#9;&#10;&#13;"/>')
        result = self.collect(suite)
        self.assertEqual((result.returncode, result.stderr), (0, ''))
        self.assertIn(b'<testcase classname="&amp;&lt;&gt;&quot;" '
                      b'name="&quot;&gt;&lt;&amp;&#9;&#10;&#13;"/>', self.out.read_bytes())
        self.assertEqual(ET.parse(self.out).find('.//testcase').attrib,
                         {'classname': '&<>"', 'name': '"><&\t\n\r'})

    def test_reports_unreadable_inputs_and_writes_remaining_cases(self):
        good = self.suite('good.xml', PASSING_CASE)
        missing = 'missing.xml'
        malformed = self.suite('malformed.xml', '<testcase classname="discard" name="all"/><unclosed>')
        result = self.collect(missing, malformed, good)
        self.assertEqual(result.returncode, 1)
        self.assertIn(missing, result.stderr)
        self.assertIn(malformed, result.stderr)
        self.assertEqual(self.observations(), [('bin-a.t::pass', [])])

    def test_requires_an_input_and_leaves_no_output(self):
        result = self.collect()
        self.assertEqual(result.returncode, 2)
        self.assertIn('usage:', result.stderr)
        self.assertFalse(self.out.exists())

    def test_reports_an_unwritable_output_and_leaves_no_file(self):
        suite = self.suite('good.xml', PASSING_CASE)
        out = Path('absent-directory') / self.out.name
        result = self.cli('--out', out, suite)
        self.assertEqual(result.returncode, 2)
        self.assertIn(str(out), result.stderr)
        self.assertFalse((self.root / out).exists())

    def test_failed_publication_leaves_neither_stale_nor_partial_report(self):
        suite = self.suite('good.xml', PASSING_CASE)
        self.out.write_bytes(b'old report')
        main = runpy.run_path(str(COMMAND))['main']
        with patch('os.replace', side_effect=OSError('publish failed')), redirect_stderr(io.StringIO()):
            status = main(['--out', str(self.out), str(self.root / suite)])
        self.assertEqual(status, 2)
        self.assertEqual(list(self.root.iterdir()), [self.root / suite])


if __name__ == '__main__':
    unittest.main()
