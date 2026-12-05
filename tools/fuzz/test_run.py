#!/usr/bin/env python3
"""Offline reporting tests; no Cargo build, LLVM tool, or fuzz target runs."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch


RUN = runpy.run_path(str(Path(__file__).with_name('run')))
MAIN = RUN['main']
ROOT = RUN['ROOT']
PACKAGE = 'skein/tests/http'
SOURCES = ROOT / 'skein/crates/skein-http/src'
PRIVATE = b'SYNTHETIC-DIAGNOSTIC-NOT-FOR-REPORTING'


def export(*files):
    return json.dumps({'type': 'llvm.coverage.json.export', 'data': [{'files': files}]}).encode()


def file_summary(path, hit, count):
    return {'filename': str(path), 'summary': {
        metric: {'covered': hit, 'count': count} for metric in ('lines', 'regions', 'functions')}}


class ToolOutput:
    def __init__(self):
        self.calls = []
        self.overrides = {}
        self.staged = None

    def __call__(self, argv, stage, *, cwd, **options):
        self.calls.append((argv, stage, cwd, options))
        override = self.overrides.get(stage)
        if callable(override):
            return override(cwd)
        if isinstance(override, Exception):
            raise override
        if override is not None:
            return override
        if argv[-1] == '--version':
            return b'cargo-fuzz 0.13.2\n'
        if argv[-1] == '-vV':
            return b'host: x86_64-unknown-linux-gnu\n'
        if argv[-1] == 'sysroot':
            return str(self.sysroot).encode() + b'\n'
        if 'rev-parse' in argv:
            return b'0123456789abcdef\n'
        if 'ls-tree' in argv:
            return b'100644 blob 0123\t' + argv[-1].encode() + b'\0'
        if 'cat-file' in argv:
            return b'synthetic fixture data'
        if stage == 'seed':
            self.staged = [path.read_bytes() for path in argv[7:]]
            return b'Executed fixed inputs\n'
        if stage == 'coverage':
            return export(file_summary(SOURCES / 'a.rs', 3, 5),
                          file_summary(Path('skein/crates/skein-http/src/b.rs'), 2, 4),
                          file_summary(SOURCES.with_name('src-sibling') / 'c.rs', 11, 12))
        return b''


class RunnerTests(unittest.TestCase):
    def setUp(self):
        self.directory = self.enterContext(tempfile.TemporaryDirectory())
        self.scratch = Path(self.directory)
        self.out = self.scratch / 'out'
        self.tool = ToolOutput()
        self.tool.sysroot = self.scratch / 'sysroot'
        self.llvm = self.tool.sysroot / 'lib/rustlib/x86_64-unknown-linux-gnu/bin'
        self.llvm.mkdir(parents=True)
        for name in ('llvm-profdata', 'llvm-cov'):
            (self.llvm / name).touch(mode=0o700)

    def invoke(self, *args, default_out=False):
        stdout, stderr = StringIO(), StringIO()
        argv = ['run', *([] if default_out else ['--out', str(self.out)]), *args]
        with (patch.dict(MAIN.__globals__, command=self.tool), patch.object(sys, 'argv', argv),
              patch.dict('os.environ', {'TMPDIR': self.directory}),
              patch.object(RUN['resource'], 'setrlimit'), patch.object(RUN['signal'], 'signal'),
              redirect_stdout(stdout), redirect_stderr(stderr)):
            try:
                code = MAIN()
            except SystemExit as error:
                code = error.code
        self.assertNotIn(PRIVATE.decode(), stdout.getvalue() + stderr.getvalue())
        return code

    def report(self, out=None):
        out = out or self.out
        self.assertEqual(sorted(p.name for p in out.iterdir()), ['fuzz.json', 'summary.txt'])
        data, summary = ((out / filename).read_text() for filename in ('fuzz.json', 'summary.txt'))
        self.assertNotIn(PRIVATE.decode(), data + summary)
        return json.loads(data), summary

    def test_success_is_scoped_to_fixed_fixtures(self):
        self.assertEqual(self.invoke('--target', f'{PACKAGE}:server', '--seconds', '5'), 0)
        report, summary = self.report()
        rows = report['targets']
        self.assertEqual(report['status'], 'pass')
        self.assertEqual(report['counts'], {'pass': 1})
        self.assertEqual(rows[0]['target'], f'{PACKAGE}:server')
        self.assertEqual(rows[0]['coverage'], {
            name: {'covered': 5, 'count': 9} for name in ('lines', 'regions', 'functions')})
        self.assertIn('lines 5/9', summary)
        self.assertNotIn('a.rs', summary)
        self.assertTrue(self.tool.staged)
        self.assertTrue(all(seed == b'\0' * 8 + b'synthetic fixture data' for seed in self.tool.staged))
        (build, _, build_cwd, options), = [c for c in self.tool.calls if c[1] == 'build']
        self.assertEqual(build_cwd, ROOT)
        self.assertEqual(build[1:4], ['+nightly-2026-10-21', 'fuzz', 'build'])
        self.assertIn('address', build)
        self.assertTrue(build[build.index('--target-dir') + 1].is_relative_to(self.out))
        self.assertEqual(options['env']['CARGO_NET_OFFLINE'], 'true')
        self.assertEqual(options['env']['RUSTFLAGS'], '-Cinstrument-coverage')
        (argv, _, cwd, options), = [c for c in self.tool.calls if c[1] == 'seed']
        self.assertEqual(argv[1:5], ['-runs=1', '-save_artifacts=0', '-exact_artifact_path=/dev/null', '-timeout=5'])
        self.assertEqual(options['seconds'], 5)
        self.assertTrue(cwd.is_relative_to(self.out))
        self.assertTrue(all(p.parent == cwd for p in argv[7:]))
        self.assertNotIn('PATH', options['env'])

    def test_missing_llvm_and_wrong_cargo_fuzz_fail_before_build(self):
        self.tool.overrides['cargo-fuzz'] = b'cargo-fuzz 0.0.0\n'
        self.assertEqual(self.invoke(), 2)
        report, _ = self.report()
        self.assertEqual(report['issue'], {'stage': 'cargo-fuzz', 'category': 'wrong version'})
        self.assertNotIn('build', [c[1] for c in self.tool.calls])
        self.out = self.scratch / 'out-missing'
        self.tool.overrides.clear()
        (self.llvm / 'llvm-cov').unlink()
        self.assertEqual(self.invoke(), 2)
        report, _ = self.report()
        self.assertEqual(report['issue'], {'stage': 'llvm-cov', 'category': 'missing pinned LLVM tool'})
        self.assertNotIn('build', [c[1] for c in self.tool.calls])

    def test_build_failure_prevents_all_fixture_checks(self):
        self.tool.overrides['build'] = RUN['CheckError']('build', 'nonzero exit')
        self.assertEqual(self.invoke(), 2)
        report, _ = self.report()
        self.assertEqual(report['status'], 'error')
        self.assertEqual(report['issue'], {'stage': 'build', 'package': PACKAGE, 'category': 'nonzero exit'})
        self.assertNotIn('seed', [c[1] for c in self.tool.calls])

    def test_seed_failure_stops_and_routes_to_owner(self):
        def seed_output(cwd):
            message = b"thread 'main' panicked at " + PRIVATE
            source = f'import sys; sys.stderr.buffer.write({message!r}); sys.exit(1)'
            return RUN['command']([sys.executable, '-c', source], 'seed', cwd=cwd)

        self.tool.overrides['seed'] = seed_output
        self.assertEqual(self.invoke(), 1)
        report, summary = self.report()
        self.assertEqual(report['status'], 'fail')
        self.assertEqual(report['counts']['seed_failure'], 1)
        first, *rest = report['targets']
        self.assertEqual(first['target'], f'{PACKAGE}:server')
        self.assertEqual(first['category'], 'assertion or panic')
        self.assertTrue(first['owner_review'])
        self.assertNotIn('coverage', first)
        self.assertTrue(all(row['status'] == 'not_run' for row in rest))
        self.assertEqual([c[1] for c in self.tool.calls].count('seed'), 1)
        self.assertNotIn('profile', [c[1] for c in self.tool.calls])
        self.assertIn('manual owner review required', summary)
        self.assertNotIn('.http', summary + json.dumps(report))

    def test_malformed_coverage_is_a_tool_error(self):
        self.tool.overrides['coverage'] = export(file_summary(SOURCES / 'a.rs', 7, 5))
        self.assertEqual(self.invoke(), 2)
        report, _ = self.report()
        self.assertEqual(report['issue'], {'target': f'{PACKAGE}:server', 'stage': 'coverage',
                                           'category': 'invalid coverage totals'})
        self.assertFalse(any(row.get('owner_review') for row in report['targets']))

    def test_interrupt_retains_completed_target(self):
        real_tool = self.tool

        def interrupted(argv, stage, *, cwd, **options):
            if stage == 'seed' and argv[0].name == 'client':
                raise RUN['Interrupted']
            return real_tool(argv, stage, cwd=cwd, **options)

        self.tool = interrupted
        self.assertEqual(self.invoke(), 2)
        report, summary = self.report()
        self.assertEqual(report['status'], 'interrupted')
        self.assertEqual(report['targets'][0]['status'], 'pass')
        self.assertEqual(report['targets'][1]['status'], 'interrupted')
        self.assertIn('Coverage check: interrupted', summary)

    def test_default_and_refused_output_paths(self):
        self.assertEqual(self.invoke('--target', f'{PACKAGE}:server', default_out=True), 0)
        out, = self.scratch.glob('fuzz-*')
        self.report(out)
        self.out.mkdir()
        sentinel = self.out / 'untouched'
        sentinel.write_text('fixture')
        self.assertEqual(self.invoke(), 2)
        self.assertEqual(list(self.out.iterdir()), [sentinel])
        self.out = self.scratch / 'link'
        self.out.symlink_to(ROOT, target_is_directory=True)
        self.assertEqual(self.invoke(), 2)
        with self.assertRaises(ValueError):
            RUN['prepare_out'](self.scratch.resolve(), str(self.scratch / 'new'))
        self.assertFalse((self.scratch / 'new').exists())

    def test_unknown_selection_and_unbounded_seconds_are_refused(self):
        self.assertEqual(self.invoke('--target', 'unknown'), 2)
        self.assertEqual(self.invoke('--seconds', '601'), 2)
        self.assertEqual(self.tool.calls, [])
        self.assertFalse(self.out.exists())

    def test_corpus_rejects_non_blob_before_reading_input(self):
        self.tool.overrides['corpus'] = b'120000 blob 0123\tsymlink\0'
        target = next(iter(RUN['load_targets'](ROOT).values()))
        with patch.dict(MAIN.__globals__, command=self.tool):
            with self.assertRaises(RUN['CheckError']) as error:
                RUN['stage_inputs'](ROOT, 'HEAD', target, self.scratch)
        self.assertEqual(error.exception.category, 'seed not a committed regular file')
        self.assertNotIn('cat-file', [c[0][1] for c in self.tool.calls])

    def test_child_diagnostics_become_categories_not_output(self):
        with redirect_stdout(StringIO()) as stdout, redirect_stderr(StringIO()) as stderr:
            for marker, category in ((b' panicked at ', 'assertion or panic'),
                                     (b'ERROR: AddressSanitizer:', 'sanitizer'),
                                     (b'ERROR: libFuzzer: timeout', 'timeout'),
                                     (b'ERROR: libFuzzer: out-of-memory', 'resource limit'),
                                     (b'', 'unexpected exit')):
                with self.subTest(category=category), self.assertRaises(RUN['CheckError']) as error:
                    script = f'import sys; sys.stderr.buffer.write({(marker + PRIVATE)!r}); sys.exit(1)'
                    RUN['command']([sys.executable, '-c', script], 'seed', cwd=self.scratch)
                self.assertEqual(error.exception.category, category)
                self.assertNotIn(PRIVATE.decode(), repr(error.exception))
        self.assertEqual(stdout.getvalue() + stderr.getvalue(), '')

    def test_process_timeout_and_output_limit(self):
        with self.assertRaises(RUN['CheckError']) as error:
            RUN['command']([sys.executable, '-c', 'import time; time.sleep(10)'], 'seed',
                           cwd=self.scratch, seconds=0.1)
        self.assertEqual(error.exception.category, 'timeout')
        with patch.dict(MAIN.__globals__, MAX_OUTPUT=64), self.assertRaises(RUN['CheckError']) as error:
            RUN['command']([sys.executable, '-c', 'print("x" * 1000)'], 'seed', cwd=self.scratch)
        self.assertEqual(error.exception.category, 'output limit')

    def test_table_covers_marked_bins_and_uses_tracked_fixtures(self):
        targets = RUN['load_targets'](ROOT)
        expected = set()
        for path in (ROOT / 'skein/tests').glob('*/Cargo.toml'):
            manifest = tomllib.loads(path.read_text())
            if manifest.get('package', {}).get('metadata', {}).get('cargo-fuzz') is True:
                expected.update(f'{path.parent.relative_to(ROOT)}:{row["name"]}' for row in manifest['bin'])
        self.assertEqual(set(targets), expected)
        tracked = set(subprocess.check_output(['git', 'ls-files', '-z'], cwd=ROOT).decode().split('\0'))
        self.assertLessEqual({seed for target in targets.values() for seed in target.seeds}, tracked)


if __name__ == '__main__':
    unittest.main()
