#!/usr/bin/env python3
"""tools/fuzz/run offline (tools/fuzz/design.md, 8): fakes for cargo, rustc, the targets and the LLVM tools.

No fuzzer, build or toolchain runs. The fakes print the fixtures under tools/fuzz/fixtures/ and record
their arguments, working directories and environments.
"""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
from io import StringIO
import json
import os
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
G = MAIN.__globals__
ROOT = G['ROOT']
FIXTURES = Path(__file__).resolve().with_name('fixtures')
HOST = 'x86_64-unknown-linux-gnu'
HTTP = 'skein/tests/http'
ISSUER = 'skein/tests/oauth-issuer'
NIGHTLY = tomllib.loads((ROOT / 'rust-toolchain.toml').read_text())['toolchain']['channel']
LIMITS = ['-max_len=65536', '-timeout=10', '-malloc_limit_mb=256', '-rss_limit_mb=2048']
PANIC_LINE = 'server: the reference read 2 requests, the server 1'

# One program for every fake: its name says what it stands for.
FAKE = r'''
import hashlib, json, os, signal, sys, time, tomllib
from pathlib import Path

SCENARIO = json.loads(Path(os.environ['FUZZ_FAKE']).read_text())
FIXTURES = Path(SCENARIO['fixtures'])
HOST = 'x86_64-unknown-linux-gnu'
PREFIXES = {'timeout': 'timeout-', 'out-of-memory': 'oom-', 'leak': 'leak-'}
program = Path(sys.argv[0])
args = sys.argv[1:]
role = program.name
mode = None


def record(phase, **extra):
    entry = {'role': role, 'mode': mode, 'phase': phase, 'pid': os.getpid(), 'program': str(program),
             'argv': args, 'cwd': os.getcwd(), 'time': time.time(),
             'env': {key: os.environ.get(key) for key in ('ASAN_OPTIONS', 'LLVM_PROFILE_FILE', 'RUSTFLAGS',
                                                          'RUSTUP_TOOLCHAIN', 'CARGO_NET_OFFLINE')},
             'bundles': {key: value for key, value in os.environ.items() if key.endswith('_BUNDLE')}, **extra}
    with open(SCENARIO['log'], 'a') as stream:
        stream.write(json.dumps(entry) + '\n')


def end(code=0):
    record('end')
    sys.stdout.flush()
    sys.exit(code)


def show(name):
    sys.stdout.write((FIXTURES / name).read_text())


def sha1(data):
    return hashlib.sha1(data).hexdigest()


def cargo():
    global mode
    rest = args[1:] if args and args[0].startswith('+') else args
    mode = ' '.join(rest[:2])
    record('start')
    if rest[:2] == ['fuzz', '--version']:
        if SCENARIO.get('cargo_fuzz') is None:
            print('error: no such command: `fuzz`')
            end(101)
        print(SCENARIO['cargo_fuzz'])
        end()
    if rest[:2] == ['fuzz', 'build']:
        package = rest[rest.index('--fuzz-dir') + 1]
        target_dir = Path(rest[rest.index('--target-dir') + 1] if '--target-dir' in rest else SCENARIO['target_dir'])
        if package in SCENARIO.get('build_fails', []):
            for number in range(1, 31):
                print(f'error: line {number}')
            end(101)
        release = target_dir / HOST / 'release'
        release.mkdir(parents=True, exist_ok=True)
        for binary in tomllib.loads((Path.cwd() / package / 'Cargo.toml').read_text())['bin']:
            (release / binary['name']).write_text(program.read_text())
            (release / binary['name']).chmod(0o755)
        end()
    if rest[:1] == ['metadata']:
        print(json.dumps({'packages': [], 'target_directory': SCENARIO['target_dir']}))
        end()
    end(2)


def rustc():
    record('start')
    if args[-1] == '-vV':
        print(f"rustc 1.101.0-nightly\nhost: {SCENARIO.get('host', HOST)}")
    elif args[-1] == 'sysroot':
        print(SCENARIO['sysroot'])
    end()


def profdata():
    record('start')
    raw, profile = args[2], args[4]
    if not Path(raw).is_file():
        end(1)
    Path(profile).write_bytes(b'profdata')
    end()


def cov():
    record('start')
    if not Path(args[1].split('=', 1)[1]).is_file():
        end(1)
    sys.stdout.write(SCENARIO.get('export_text') or (FIXTURES / 'export.json').read_text())
    end()


def failing(kind, data, prefix):
    Path(prefix + PREFIXES.get(kind, 'crash-') + sha1(data)).write_bytes(data)
    show(f'failure-{kind}.txt')


def target():
    global mode
    spec = SCENARIO['targets'].get(role, {})
    flags = dict(arg[1:].split('=', 1) for arg in args if arg.startswith('-'))
    paths = [arg for arg in args if not arg.startswith('-')]
    prefix = flags.get('artifact_prefix', '')
    if 'fuzz-coverage' in program.parts:
        mode = 'coverage'
    elif 'minimize_crash' in flags:
        mode = 'minimise'
    elif 'max_total_time' in flags:
        mode = 'fuzz'
    elif flags.get('runs') == '0':
        mode = 'seeds'
    else:
        mode = 'replay'
    out = Path(SCENARIO['out'])
    report = out / 'fuzz.json'
    held = [row['name'] for row in json.loads(report.read_text())['targets']] if report.is_file() else None
    record('start', report=held)
    if spec.get('interrupt') == mode:
        os.kill(os.getppid(), signal.SIGINT)
        time.sleep(30)
    time.sleep(spec.get('sleep', {}).get(mode, 0))
    if mode == 'coverage':
        Path(os.environ['LLVM_PROFILE_FILE']).write_bytes(b'profile')
        show('seeds.txt')
        end()
    if mode == 'seeds':
        failure = spec.get('seed_failure')
        if failure:
            failing(failure['kind'], (Path(paths[0]) / failure['sha1']).read_bytes(), prefix)
            end(77)
        show('seeds.txt')
        end()
    if mode == 'fuzz':
        counter = Path(SCENARIO['state']) / f'{role}.fuzz'
        number = int(counter.read_text()) if counter.is_file() else 0
        counter.write_text(str(number + 1))
        steps = spec.get('fuzz', [])
        step = steps[number] if number < len(steps) else {}
        for index in range(step.get('add', 1)):
            data = f'{role} {number} {index}'.encode()
            (Path(paths[0]) / sha1(data)).write_bytes(data)
        if 'fail' in step:
            if step.get('inited', True):
                show('fuzz-start.txt')
            failing(step['fail'], step['input'].encode(), prefix)
            end(77)
        show('fuzz-ends.txt')
        end()
    if mode == 'minimise':
        how = spec.get('minimise', 'write')
        if how == 'write':
            data = Path(paths[0]).read_bytes()
            Path(flags['exact_artifact_path']).write_bytes(data.split(b' ')[0])
            print('CRASH_MIN: failed to minimize beyond the input, exiting')
        end(1 if how == 'fail' else 0)
    data = Path(paths[0]).read_bytes()
    text = data.decode(errors='replace')
    kind = spec.get('replay', {}).get(text, text.split(':')[0] if ':' in text else 'pass')
    if kind == 'pass':
        print(f'Running: {Path(paths[0]).name}\nExecuted {Path(paths[0]).name} in 0 ms')
        end()
    failing(kind, data, prefix)
    end(77)


{'cargo': cargo, 'rustc': rustc, 'llvm-profdata': profdata, 'llvm-cov': cov}.get(role, target)()
'''


def sha1(data):
    return hashlib.sha1(data).hexdigest()


def committed(path):
    return subprocess.run(['git', 'show', f'HEAD:{path}'], cwd=ROOT, check=True, capture_output=True).stdout


def table_text(table):
    lines = []
    for row in table['target']:
        lines.append('[[target]]')
        lines.extend(f'{key} = {json.dumps(value)}' for key, value in row.items())
        lines.append('')
    return '\n'.join(lines)


class Fakes(unittest.TestCase):
    def setUp(self):
        self.base = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.bin, self.state, self.tmp = (self.base / part for part in ('bin', 'state', 'tmp'))
        self.sysroot = self.base / 'sysroot'
        self.llvm = self.sysroot / 'lib/rustlib' / HOST / 'bin'
        for directory in (self.bin, self.state, self.tmp, self.llvm):
            directory.mkdir(parents=True)
        for path in (self.bin / 'cargo', self.bin / 'rustc', self.llvm / 'llvm-profdata', self.llvm / 'llvm-cov'):
            path.write_text(f'#!{sys.executable} -IB\n{FAKE}')
            path.chmod(0o755)
        self.out = self.base / 'out'
        self.log = self.state / 'calls.jsonl'
        self.scenario = {'fixtures': str(FIXTURES), 'log': str(self.log), 'state': str(self.state),
                         'target_dir': str(self.base / 'target'), 'sysroot': str(self.sysroot),
                         'cargo_fuzz': 'cargo-fuzz 0.13.2', 'out': str(self.out), 'targets': {}}
        self.clean = True
        self.stdout = self.stderr = ''

    def spec(self, name):
        return self.scenario['targets'].setdefault(name, {})

    def invoke(self, *args, out=True, **globals_):
        self.scenario['out'] = str(self.out)
        scenario = self.state / 'scenario.json'
        scenario.write_text(json.dumps(self.scenario))
        argv = [*(['--out', str(self.out)] if out else []), *args]
        env = {'PATH': f'{self.bin}{os.pathsep}{os.environ["PATH"]}', 'FUZZ_FAKE': str(scenario),
               'TMPDIR': str(self.tmp)}
        stdout, stderr = StringIO(), StringIO()
        with (patch.dict(os.environ, env), patch.object(tempfile, 'tempdir', str(self.tmp)),
              patch.dict(G, checkout_clean=lambda root: self.clean, **globals_),
              redirect_stdout(stdout), redirect_stderr(stderr)):
            try:
                code = MAIN(argv)
            except SystemExit as error:
                code = error.code
        self.stdout, self.stderr = stdout.getvalue(), stderr.getvalue()
        return code

    def calls(self, role=None, mode=None, target=None):
        if not self.log.is_file():
            return []
        entries = [json.loads(line) for line in self.log.read_text().splitlines()]
        return [entry for entry in entries if entry['phase'] == 'start'
                and (role is None or entry['role'] == role) and (mode is None or entry['mode'] == mode)
                and (target is None or entry['role'] == target)]

    def report(self):
        data = json.loads((self.out / 'fuzz.json').read_text())
        return data, (self.out / 'summary.txt').read_text()

    def row(self, data, name):
        row, = [row for row in data['targets'] if row['name'] == name]
        return row

    def refused(self, *args, says, **globals_):
        self.assertEqual(self.invoke(*args, **globals_), 2)
        self.assertEqual(self.stderr.count('\n'), 1, self.stderr)
        self.assertIn(says, self.stderr)
        self.assertNotIn('build', [entry['mode'] for entry in self.calls('cargo')])
        self.assertFalse(self.out.exists() and any(self.out.iterdir()))


class TableTests(Fakes):
    def table(self):
        return tomllib.loads(G['TABLE'].read_text())

    def test_committed_table_passes_with_every_bin(self):
        commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        targets = G['load_targets'](ROOT, G['TABLE'], commit)
        expected = []
        listed = subprocess.check_output(['git', 'ls-files', '-z', 'Cargo.toml', '*/Cargo.toml'], cwd=ROOT)
        for path in sorted(os.fsdecode(p) for p in listed.split(b'\0') if p):
            manifest = tomllib.loads((ROOT / path).read_text())
            if manifest.get('package', {}).get('metadata', {}).get('cargo-fuzz') is True:
                expected += [f'{Path(path).parent}:{binary["name"]}' for binary in manifest['bin']]
        self.assertEqual(sorted(target.key for target in targets), sorted(expected))
        self.assertEqual(len(targets), 7)
        for target in targets:
            dictionary = {HTTP: 'fuzz/http.dict', ISSUER: 'fuzz/oauth.dict'}[target.package]
            self.assertEqual(target.dictionary, f'{target.package}/{dictionary}')
            self.assertEqual(target.max_len, 65536)

    def test_each_check_refuses_alone(self):
        sizes = {seed: len(committed(f'{HTTP}/{seed}')) for seed in self.table()['target'][0]['seeds']}
        largest = max(sizes, key=sizes.get)

        def drop(key):
            return lambda row: row.pop(key)

        def put(key, value):
            return lambda row: row.__setitem__(key, value)

        server = f'{HTTP}:server'
        cases = [
            ('dictionary missing', drop('dictionary'), server, "missing key 'dictionary'"),
            ('max_len missing', drop('max_len'), server, "missing key 'max_len'"),
            ('an extra key', put('speed', 1), server, "unknown key 'speed'"),
            ('max_len a string', put('max_len', '65536'), server, "'max_len' is not of its type"),
            ('max_len a bool', put('max_len', True), server, "'max_len' is not of its type"),
            ('dictionary a number', put('dictionary', 7), server, "'dictionary' is not of its type"),
            ('lead a string', put('lead', '8'), server, "'lead' is not of its type"),
            ('max_len nought', put('max_len', 0), server, "'max_len' is not a positive integer"),
            ('max_len negative', put('max_len', -1), server, "'max_len' is not a positive integer"),
            ('dictionary uncommitted', put('dictionary', 'fuzz/absent.dict'), server,
             "dictionary 'fuzz/absent.dict' is not a committed regular file in the package"),
            ('dictionary a directory', put('dictionary', 'fuzz/seeds'), server,
             "dictionary 'fuzz/seeds' is not a committed regular file in the package"),
            ('dictionary outside', put('dictionary', '../oauth-issuer/fuzz/oauth.dict'), server,
             "dictionary '../oauth-issuer/fuzz/oauth.dict' is not a committed regular file in the package"),
            ('a seed past max_len', put('max_len', sizes[largest] + 7), server,
             f"seed '{largest}' is {sizes[largest] + 8} bytes once led, past max_len {sizes[largest] + 7}"),
            ('a seed uncommitted', put('seeds', ['transcripts/absent.http']), server,
             "seed 'transcripts/absent.http' is not a committed regular file in the package"),
            ('a seed twice', lambda row: row['seeds'].append(row['seeds'][0]), server, 'a seed is named twice'),
            ('lead negative', put('lead', -1), server, "'lead' is not a non-negative integer"),
            ('no such bin', put('name', 'nobody'), f'{HTTP}:nobody', "'name' is no [[bin]] of the package"),
            ('not a fuzz package', put('package', 'skein/crates/skein-http'), 'skein/crates/skein-http:server',
             "'package' is not marked cargo-fuzz = true"),
            ('sources absent', put('sources', 'skein/crates/absent/src'), server,
             "'sources' is not a directory in the checkout"),
        ]
        for title, change, label, check in cases:
            with self.subTest(title):
                table = self.table()
                change(table['target'][0])
                path = self.base / 'targets.toml'
                path.write_text(table_text(table))
                self.refused(says=f'target {label}: {check}', TABLE=path)
        with self.subTest('a name used twice'):
            table = self.table()
            table['target'][1]['name'] = 'server'
            path = self.base / 'targets.toml'
            path.write_text(table_text(table))
            self.refused(says=f"target {HTTP}:server: name 'server' is used twice", TABLE=path)
        self.assertEqual(self.calls(), [])


class StepTests(Fakes):
    def test_steps_in_order_with_their_flags(self):
        self.spec('server')['fuzz'] = [{'fail': 'panic', 'input': 'panic: a longer input'}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
        out = self.out
        builds = self.calls('cargo', 'fuzz build')
        self.assertEqual([entry['argv'] for entry in builds], [
            [f'+{NIGHTLY}', 'fuzz', 'build', '--fuzz-dir', HTTP, '--target-dir', str(self.base / 'target')],
            [f'+{NIGHTLY}', 'fuzz', 'build', '--fuzz-dir', HTTP, '--target-dir',
             str(self.base / 'target/fuzz-coverage')]])
        self.assertTrue(all(entry['cwd'] == str(ROOT) for entry in builds))
        self.assertIsNone(builds[0]['env']['RUSTFLAGS'])
        self.assertIn('-Cinstrument-coverage', builds[1]['env']['RUSTFLAGS'])
        self.assertTrue(all(entry['env']['RUSTUP_TOOLCHAIN'] == NIGHTLY for entry in builds))
        self.assertTrue(all(entry['env']['CARGO_NET_OFFLINE'] == 'true' for entry in builds))
        steps = [(entry['role'], entry['mode']) for entry in self.calls()
                 if entry['role'] not in ('cargo', 'rustc')]
        self.assertEqual(steps, [
            ('server', 'seeds'), ('server', 'coverage'), ('llvm-profdata', None), ('llvm-cov', None),
            ('server', 'fuzz'), ('server', 'fuzz'), ('server', 'replay'), ('server', 'minimise'),
            ('server', 'replay'), ('server', 'coverage'), ('llvm-profdata', None), ('llvm-cov', None)])
        for entry in self.calls(target='server'):
            self.assertTrue(Path(entry['cwd']).is_relative_to(out), entry)
            self.assertEqual(entry['env']['ASAN_OPTIONS'], 'detect_odr_violation=0')
        seeds, = self.calls('server', 'seeds')
        self.assertEqual(seeds['argv'], [str(out / 'seeds/server'), '-runs=0', *LIMITS,
                                         f'-artifact_prefix={out}/artifacts/server/seeds/'])
        coverage = self.calls('server', 'coverage')
        self.assertEqual([entry['argv'][0] for entry in coverage], [str(out / 'seeds/server'),
                                                                    str(out / 'corpus/server')])
        self.assertTrue(all(Path(entry['env']['LLVM_PROFILE_FILE']).is_relative_to(out / 'coverage/server')
                            for entry in coverage))
        self.assertTrue(all(Path(entry['program']).is_relative_to(self.base / 'target/fuzz-coverage')
                            for entry in coverage))

    def test_builds_skip_the_browser_bundle(self):
        with patch.dict(os.environ):
            for key in [key for key in os.environ if key.endswith('_BUNDLE')]:
                del os.environ[key]
            self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seeds-only'), 0)
        builds = self.calls('cargo', 'fuzz build')
        self.assertEqual(len(builds), 2)
        for entry in builds:
            self.assertEqual(entry['bundles'], {'TEMPER_INTERNAL_BUNDLE': 'none'})

    def test_fuzzing_flags_and_starting_again(self):
        self.spec('server')['fuzz'] = [{'fail': 'panic', 'input': 'panic: one'}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{ISSUER}:authorize',
                                     '--seconds', '30'), 1)
        first, second = self.calls('server', 'fuzz')
        corpus = self.out / 'corpus/server'
        self.assertEqual(first['argv'], [
            str(corpus), '-max_total_time=30', f'-dict={ROOT}/{HTTP}/fuzz/http.dict', *LIMITS,
            '-print_final_stats=1', f'-artifact_prefix={self.out}/artifacts/server/'])
        self.assertEqual(first['cwd'], str(self.out / 'artifacts/server'))
        left = int(second['argv'][1].removeprefix('-max_total_time='))
        self.assertIn(left, (29, 30))
        self.assertEqual(second['argv'][2:], first['argv'][2:])
        authorize, = self.calls('authorize', 'fuzz')
        self.assertEqual(authorize['argv'][2], f'-dict={ROOT}/{ISSUER}/fuzz/oauth.dict')
        data, _ = self.report()
        row = self.row(data, 'server')
        self.assertEqual(row['executions'], 77 + 280123)
        self.assertEqual((row['cov'], row['ft']), (1612, 5188))
        self.assertEqual(row['corpus']['start']['files'], 33)
        self.assertEqual(row['corpus']['end']['files'], 35)

    def test_failure_before_inited_ends_fuzzing(self):
        self.spec('server')['fuzz'] = [{'fail': 'crash', 'input': 'crash: kept corpus', 'inited': False}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
        self.assertEqual(len(self.calls('server', 'fuzz')), 1)
        data, _ = self.report()
        finding, = self.row(data, 'server')['findings']
        self.assertEqual((finding['kind'], finding['first_line']), ('crash', 'ERROR: libFuzzer: deadly signal'))

    def test_seed_failure_names_its_seed_and_the_next_target_runs(self):
        seed = 'transcripts/requests/curl-get.http'
        self.spec('server')['seed_failure'] = {'kind': 'panic', 'sha1': sha1(b'\0' * 8 + committed(f'{HTTP}/{seed}'))}
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client',
                                     '--seconds', '5'), 1)
        data, summary = self.report()
        server, client = data['targets']
        self.assertEqual(server['outcome'], 'seed-failure')
        self.assertEqual(server['seed_failures'], [{'kind': 'panic', 'first_line': PANIC_LINE,
                                                    'seeds': [f'{HTTP}/{seed}']}])
        self.assertEqual([entry['mode'] for entry in self.calls(target='server')], ['seeds'])
        self.assertEqual(len(self.calls('llvm-profdata')), 2)
        self.assertEqual(client['outcome'], 'passed')
        self.assertIn(f'seed: {HTTP}/{seed}', summary)

    def test_seeds_led_and_named_by_their_sha1(self):
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{ISSUER}:token',
                                     '--seeds-only'), 0)
        for name, lead in (('server', 8), ('token', 0)):
            files = list((self.out / 'seeds' / name).iterdir())
            self.assertTrue(files)
            for path in files:
                data = path.read_bytes()
                self.assertEqual(path.name, sha1(data))
                self.assertEqual(data[:lead], b'\0' * lead)
        token = [committed(f'{ISSUER}/{seed}') for seed in tomllib.loads(G['TABLE'].read_text())['target'][4]['seeds']]
        self.assertEqual({path.read_bytes() for path in (self.out / 'seeds/token').iterdir()}, set(token))


class FindingTests(Fakes):
    def test_replayed_alone_or_unreplayed(self):
        self.spec('server')['fuzz'] = [{'fail': 'panic', 'input': 'panic: kept'},
                                       {'fail': 'leak', 'input': 'gone alone'}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
        data, summary = self.report()
        row = self.row(data, 'server')
        self.assertEqual([finding['kind'] for finding in row['findings']], ['panic'])
        unreplayed, = row['unreplayed']
        self.assertEqual(unreplayed['kind'], 'leak')
        self.assertEqual(unreplayed['first_line'], 'ERROR: LeakSanitizer: detected memory leaks')
        self.assertEqual(Path(unreplayed['input']).read_bytes(), b'gone alone')
        self.assertIn('failure that does not replay: leak', summary)

    def test_unreplayed_alone_exits_nought(self):
        self.spec('server')['fuzz'] = [{'fail': 'leak', 'input': 'gone alone'}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 0)
        data, _ = self.report()
        self.assertEqual(self.row(data, 'server')['outcome'], 'passed')
        self.assertEqual(data['totals']['unreplayed'], 1)

    def test_minimising(self):
        original = b'panic: a longer input'
        minimised = self.out / f'artifacts/server/minimized-from-{sha1(original)}'
        for title, setting, kept in (('fails the same way', {}, False),
                                     ('fails otherwise', {'replay': {'panic:': 'crash'}}, True),
                                     ('passes', {'replay': {'panic:': 'pass'}}, True),
                                     ('writes none', {'minimise': 'none'}, True),
                                     ('fails', {'minimise': 'fail'}, True)):
            with self.subTest(title):
                self.setUp()
                minimised = self.out / f'artifacts/server/minimized-from-{sha1(original)}'
                self.spec('server').update(setting, fuzz=[{'fail': 'panic', 'input': original.decode()}])
                self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
                call, = self.calls('server', 'minimise')
                self.assertEqual(call['argv'][:4], [
                    str(self.out / f'artifacts/server/crash-{sha1(original)}'), '-minimize_crash=1', '-runs=255',
                    f'-exact_artifact_path={minimised}'])
                self.assertEqual(call['argv'][4:8], LIMITS)
                data, _ = self.report()
                finding, = self.row(data, 'server')['findings']
                self.assertEqual(finding['minimised'], not kept)
                if kept:
                    self.assertEqual(finding['input'], str(self.out / f'artifacts/server/crash-{sha1(original)}'))
                    self.assertEqual(finding['bytes'], len(original))
                else:
                    self.assertEqual(finding['input'], str(minimised))
                    self.assertEqual((finding['bytes'], finding['text']), (6, 'panic:'))
                self.assertEqual(finding['replay'], f'cargo fuzz run --fuzz-dir {HTTP} server {finding["input"]}')

    def test_each_kind_read_from_its_fixture(self):
        for kind, first, line in (
                ('timeout', 'ERROR: libFuzzer: timeout after 10 seconds', 'ERROR: libFuzzer: timeout after N seconds'),
                ('out-of-memory', 'ERROR: libFuzzer: out-of-memory (malloc(4294967296))',
                 'ERROR: libFuzzer: out-of-memory (malloc(N))'),
                ('leak', 'ERROR: LeakSanitizer: detected memory leaks', 'ERROR: LeakSanitizer: detected memory leaks'),
                ('memory', 'ERROR: AddressSanitizer: heap-buffer-overflow on address',
                 'ERROR: AddressSanitizer: heap-buffer-overflow on address'),
                ('panic', PANIC_LINE, 'server: the reference read N requests, the server N'),
                ('crash', 'ERROR: libFuzzer: deadly signal', 'ERROR: libFuzzer: deadly signal')):
            with self.subTest(kind):
                text = (FIXTURES / f'failure-{kind}.txt').read_text()
                self.assertEqual(G['failure'](text, 77), (kind, first))
                self.assertEqual(G['signature'](first), line)
        self.assertIn('ERROR: libFuzzer: deadly signal', (FIXTURES / 'failure-panic.txt').read_text())
        self.assertEqual(G['failure']('', 1), ('crash', 'exited with status 1'))
        self.assertEqual(G['failure']('', -9), ('crash', 'killed by signal 9'))

    def test_one_signature_one_finding(self):
        self.spec('server')['fuzz'] = [{'fail': 'timeout', 'input': 'timeout: one'},
                                       {'fail': 'timeout', 'input': 'timeout: two!'},
                                       {'fail': 'panic', 'input': 'panic: three'}]
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
        data, summary = self.report()
        timeout, panic = self.row(data, 'server')['findings']
        self.assertEqual((timeout['kind'], timeout['signature'], timeout['count']),
                         ('timeout', 'ERROR: libFuzzer: timeout after N seconds', 2))
        self.assertEqual(timeout['first_line'], 'ERROR: libFuzzer: timeout after 10 seconds')
        self.assertEqual((panic['kind'], panic['count']), ('panic', 1))
        self.assertTrue(Path(timeout['log']).is_relative_to(self.out / 'logs/server'))
        self.assertIn('finding: timeout: ERROR: libFuzzer: timeout after N seconds', summary)
        self.assertEqual(data['totals']['findings'], 2)

    def test_text_escaped_and_null_past_512_bytes(self):
        escape = G['escape']
        self.assertEqual(escape(b'a\\b\t\n\r\x00\x7f~ \xff'), 'a\\\\b\\t\\n\\r\\x00\\x7f~ \\xff')
        self.assertEqual(escape(b'x' * 512), 'x' * 512)
        self.assertIsNone(escape(b'x' * 513))
        self.spec('server').update(minimise='none', fuzz=[{'fail': 'panic', 'input': 'panic: ' + 'x' * 600}])
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '30'), 1)
        data, _ = self.report()
        finding, = self.row(data, 'server')['findings']
        self.assertEqual((finding['bytes'], finding['text']), (607, None))


class ReadingTests(Fakes):
    def test_gaps_and_totals_from_the_export(self):
        totals, gaps = G['coverage'](FIXTURES / 'export.json', ROOT, 'skein/crates/skein-http/src')
        self.assertEqual(totals, {'functions': {'covered': 3, 'total': 5}, 'lines': {'covered': 150, 'total': 220},
                                  'regions': {'covered': 220, 'total': 350}})
        self.assertEqual(gaps, [
            {'file': 'skein/crates/skein-http/src/client.rs',
             'function': '<skein_http::client::Body as core::fmt::Debug>::fmt'},
            {'file': 'skein/crates/skein-http/src/server.rs', 'function': 'skein_http::server::unused_frame'}])
        _, gaps = G['coverage'](FIXTURES / 'export.json', ROOT, 'skein/crates/skein-oauth-issuer/src')
        self.assertEqual(gaps, [{'file': 'skein/crates/skein-oauth-issuer/src/token.rs',
                                 'function': 'skein_oauth_issuer::token::refuse'}])

    def test_invalid_coverage_is_the_targets_error(self):
        export = json.loads((FIXTURES / 'export.json').read_text())
        export['data'][0]['files'][0]['summary']['lines']['covered'] = 1000
        self.scenario['export_text'] = json.dumps(export)
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '5'), 2)
        data, _ = self.report()
        row = self.row(data, 'server')
        self.assertEqual((row['outcome'], row['error']), ('error', {'step': 'coverage', 'returncode': 0}))

    def test_counts_with_final_stats_and_without(self):
        text = (FIXTURES / 'fuzz-ends.txt').read_text()
        self.assertEqual(G['counts'](text), {'executions': 280123, 'cov': 1612, 'ft': 5188, 'inited': True})
        stats = '\n'.join(line for line in text.splitlines() if not line.startswith('#280123'))
        self.assertEqual(G['counts'](stats), {'executions': 280123, 'cov': 1601, 'ft': 5120, 'inited': True})
        cut = '\n'.join(line for line in text.splitlines()
                        if not line.startswith(('stat::', '#280123')))
        self.assertEqual(G['counts'](cut), {'executions': 262144, 'cov': 1601, 'ft': 5120, 'inited': True})
        start = (FIXTURES / 'fuzz-start.txt').read_text()
        self.assertFalse(G['counts'](start.replace('INITED', 'NEW   '))['inited'])


class OptionTests(Fakes):
    def test_corpus_kept_and_grown(self):
        corpora = self.base / 'corpora'
        (corpora / 'server').mkdir(parents=True)
        (corpora / 'server/kept').write_bytes(b'what the caller kept')
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seconds', '5', '--corpus', str(corpora)), 0)
        self.assertEqual((corpora / 'server/kept').read_bytes(), b'what the caller kept')
        fuzz, = self.calls('server', 'fuzz')
        self.assertEqual(fuzz['argv'][0], str(corpora / 'server'))
        data, _ = self.report()
        self.assertEqual(data['corpus'], str(corpora))
        row = self.row(data, 'server')
        self.assertEqual(row['corpus']['start']['files'], 34)
        self.assertEqual(row['corpus']['end']['files'], 35)
        self.assertFalse((self.out / 'corpus').exists())

    def test_jobs_overlap_and_keep_the_tables_order(self):
        self.spec('server')['sleep'] = {'fuzz': 1.5}
        self.spec('client')['sleep'] = {'fuzz': 0.5}
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client', '--jobs', '2',
                                     '--seconds', '5'), 0)
        entries = [json.loads(line) for line in self.log.read_text().splitlines()]
        spans = {}
        for entry in entries:
            if entry['mode'] == 'fuzz':
                spans.setdefault(entry['role'], []).append(entry['time'])
        (server_start, server_end), (client_start, client_end) = spans['server'], spans['client']
        self.assertLess(max(server_start, client_start), min(server_end, client_end))
        self.assertLess(client_end, server_end)
        data, _ = self.report()
        self.assertEqual([row['name'] for row in data['targets']], ['server', 'client'])
        self.assertEqual(data['jobs'], 2)

    def test_seeds_only(self):
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--seeds-only'), 0)
        self.assertEqual([entry['mode'] for entry in self.calls(target='server')], ['seeds', 'coverage'])
        data, summary = self.report()
        self.assertEqual((data['mode'], data['seconds'], data['corpus']), ('seeds-only', None, None))
        row = self.row(data, 'server')
        self.assertIsNone(row['coverage']['final'])
        self.assertEqual(row['coverage']['seeds']['lines'], {'covered': 150, 'total': 220})
        self.assertEqual(len(row['gaps']), 2)
        self.assertEqual((row['seconds'], row['executions'], row['corpus']), (None, None, None))
        self.assertFalse((self.out / 'corpus').exists())
        self.assertIn('mode seeds-only', summary)

    def test_seeds_only_refuses_seconds_and_corpus(self):
        self.refused('--seeds-only', '--seconds', '5', says='--seconds with --seeds-only')
        self.refused('--seeds-only', '--corpus', str(self.base / 'corpora'), says='--corpus with --seeds-only')
        self.assertEqual(self.calls(), [])

    def test_default_out(self):
        self.assertEqual(self.invoke('--target', f'{ISSUER}:state', '--seeds-only', out=False), 0)
        out, = self.tmp.iterdir()
        self.assertRegex(out.name, r'^fabrig-fuzz-\d{8}T\d{6}Z-\d+$')
        self.assertTrue(self.stdout.startswith(f'Out: {out}\n'))
        self.assertTrue((out / 'fuzz.json').is_file())


class FileTests(Fakes):
    def test_nothing_written_in_the_checkout(self):
        def status():
            return subprocess.check_output(['git', 'status', '--porcelain', '--ignored', '--', 'tools/fuzz', HTTP,
                                            ISSUER], cwd=ROOT)
        before = subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT), status()
        corpora = self.base / 'corpora'
        self.spec('server')['fuzz'] = [{'fail': 'panic', 'input': 'panic: one'}]
        self.spec('token')['fuzz'] = [{'fail': 'leak', 'input': 'gone alone'}]
        self.assertEqual(self.invoke('--seconds', '5', '--corpus', str(corpora)), 1)
        self.assertEqual((subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT), status()), before)
        made = {path.relative_to(self.base).parts[0] for path in self.base.rglob('*')}
        self.assertEqual(made, {'bin', 'state', 'tmp', 'sysroot', 'target', 'out', 'corpora'})
        self.assertEqual(list(self.tmp.iterdir()), [])
        data, _ = self.report()
        self.assertEqual(len(data['targets']), 7)

    def test_fields_and_summary(self):
        self.spec('server')['fuzz'] = [{'fail': 'panic', 'input': 'panic: one'}]
        self.spec('client')['fuzz'] = [{'fail': 'leak', 'input': 'gone alone'}]
        self.spec('authorize')['seed_failure'] = {
            'kind': 'memory', 'sha1': sha1(committed(f'{ISSUER}/fuzz/seeds/authorize/valid'))}
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client',
                                     '--target', f'{ISSUER}:authorize', '--seconds', '5'), 1)
        data, summary = self.report()
        self.assertEqual(set(data), {'commit', 'cargo_fuzz', 'mode', 'seconds', 'jobs', 'corpus', 'targets', 'totals',
                                     'ended'})
        commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
        self.assertEqual((data['commit'], data['cargo_fuzz'], data['mode'], data['seconds'], data['jobs']),
                         (commit, '0.13.2', 'fuzz', 5, 1))
        self.assertEqual(data['corpus'], str(self.out / 'corpus'))
        self.assertIsNone(data['ended'])
        server, client, authorize = data['targets']
        self.assertEqual(set(server), {'package', 'name', 'outcome', 'seconds', 'executions', 'executions_per_second',
                                       'corpus', 'cov', 'ft', 'coverage', 'gaps', 'findings', 'unreplayed',
                                       'seed_failures', 'error'})
        self.assertEqual([row['outcome'] for row in data['targets']], ['found', 'passed', 'seed-failure'])
        self.assertEqual(set(server['corpus']), {'start', 'end'})
        self.assertEqual(set(server['corpus']['start']), {'files', 'bytes'})
        self.assertEqual(set(server['coverage']), {'seeds', 'final'})
        self.assertEqual(set(server['coverage']['final']), {'functions', 'lines', 'regions'})
        self.assertEqual(set(server['gaps'][0]), {'file', 'function'})
        self.assertEqual(set(server['findings'][0]), {'kind', 'signature', 'first_line', 'count', 'input', 'bytes',
                                                      'text', 'minimised', 'replay', 'log'})
        self.assertEqual(set(client['unreplayed'][0]), {'kind', 'first_line', 'input'})
        self.assertEqual(authorize['seed_failures'], [{
            'kind': 'memory', 'first_line': 'ERROR: AddressSanitizer: heap-buffer-overflow on address',
            'seeds': [f'{ISSUER}/fuzz/seeds/authorize/valid']}])
        self.assertIsInstance(server['seconds'], float)
        self.assertIsInstance(server['executions_per_second'], int)
        self.assertEqual(set(data['totals']), {'outcomes', 'findings', 'unreplayed', 'seed_failures', 'executions',
                                               'seconds', 'wall_seconds', 'cpu_seconds'})
        self.assertEqual(data['totals']['outcomes'], {'passed': 1, 'found': 1, 'seed-failure': 1, 'error': 0})
        self.assertEqual((data['totals']['findings'], data['totals']['unreplayed'], data['totals']['seed_failures']),
                         (1, 1, 1))
        self.assertEqual(data['totals']['executions'], server['executions'] + client['executions'])
        for item in (commit, 'cargo-fuzz 0.13.2', 'mode fuzz', '5 seconds of fuzzing per target',
                     f'{HTTP}:server: found', 'executions', 'per second', 'corpus: 33 files', 'cov 1612, ft 5188',
                     'functions', 'lines', 'regions', 'gaps: 2', 'skein_http::server::unused_frame',
                     'finding: panic: server: the reference read N requests, the server N', '1 failures',
                     'text: panic:', f'replay: cargo fuzz run --fuzz-dir {HTTP} server',
                     'failure that does not replay: leak', 'seed failure: memory',
                     f'seed: {ISSUER}/fuzz/seeds/authorize/valid', 'Totals:', 'wall', 'CPU'):
            self.assertIn(item, summary)

    def test_rewritten_as_each_target_ends(self):
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client', '--seeds-only'), 0)
        self.assertEqual([entry['report'] for entry in self.calls(mode='seeds')], [[], ['server']])

    def test_exit_nought(self):
        self.assertEqual(self.invoke('--target', f'{ISSUER}:bearer', '--seconds', '5'), 0)
        data, _ = self.report()
        self.assertEqual(data['totals']['outcomes']['passed'], 1)

    def test_refusals(self):
        inside = ROOT / 'tools/fuzz/absent-out'
        not_empty = self.base / 'full'
        not_empty.mkdir()
        (not_empty / 'kept').write_text('kept')
        a_file = self.base / 'a-file'
        a_file.write_text('kept')
        for args, says in ((['--unknown'], 'unrecognized arguments'),
                           (['--jobs', '0'], "'0' is not a positive integer"),
                           (['--seconds', 'x'], "'x' is not a positive integer"),
                           (['--target', f'{HTTP}:absent'], f'--target {HTTP}:absent: the table holds no such target'),
                           (['--target', f'{HTTP}:server', '--target', f'{HTTP}:server'], 'is named twice'),
                           (['--corpus', str(ROOT / 'tools/fuzz/corpus')], 'lies inside the checkout'),
                           (['--corpus', str(a_file)], 'exists and is not a directory')):
            with self.subTest(args):
                self.refused(*args, says=says)
        for out, says in ((inside, 'lies inside the checkout'), (not_empty, 'is not an empty directory')):
            with self.subTest(out):
                self.out = out
                self.assertEqual(self.invoke(), 2)
                self.assertIn(says, self.stderr)
        self.assertFalse(inside.exists())
        self.assertEqual(list(not_empty.iterdir()), [not_empty / 'kept'])
        self.out = self.base / 'out'
        with self.subTest('host'):
            self.scenario['host'] = 'aarch64-unknown-linux-gnu'
            self.refused(says='host aarch64-unknown-linux-gnu')
            del self.scenario['host']
        with self.subTest('cargo fuzz absent'):
            self.scenario['cargo_fuzz'] = None
            self.refused(says='cargo fuzz is absent')
        with self.subTest('cargo fuzz of another version'):
            self.scenario['cargo_fuzz'] = 'cargo-fuzz 0.12.0'
            self.refused(says="cargo fuzz is 'cargo-fuzz 0.12.0'; the run takes cargo-fuzz 0.13.2")
            self.scenario['cargo_fuzz'] = 'cargo-fuzz 0.13.2'
        with self.subTest('llvm-tools absent'):
            (self.llvm / 'llvm-cov').rename(self.base / 'llvm-cov')
            self.refused(says=f'no llvm-cov at {self.llvm}')
            (self.base / 'llvm-cov').rename(self.llvm / 'llvm-cov')
        with self.subTest('a tool cache inside the checkout'):
            with patch.dict(os.environ, CARGO_HOME=str(ROOT / '.cargo-home')):
                self.refused(says='CARGO_HOME lies inside the checkout')
        with self.subTest('a checkout that differs from its commit'):
            self.clean = False
            self.refused(says='tracked files differ from its commit')

    def test_checkout_clean_reads_tracked_files(self):
        repository = self.base / 'repository'
        repository.mkdir()
        git = ['git', '-c', 'user.name=fuzz', '-c', 'user.email=', '-c', 'commit.gpgsign=false']
        subprocess.run([*git, 'init', '-q'], cwd=repository, check=True)
        (repository / 'tracked').write_text('one')
        subprocess.run([*git, 'add', 'tracked'], cwd=repository, check=True)
        subprocess.run([*git, 'commit', '-q', '-m', 'one'], cwd=repository, check=True)
        (repository / 'untracked').write_text('kept')
        self.assertTrue(G['checkout_clean'](repository))
        (repository / 'tracked').write_text('two')
        self.assertFalse(G['checkout_clean'](repository))

    def test_failed_build_ends_the_run(self):
        self.scenario['build_fails'] = [ISSUER]
        self.assertEqual(self.invoke('--seconds', '5'), 2)
        data, summary = self.report()
        self.assertEqual(data['targets'], [])
        ended = data['ended']
        self.assertEqual((ended['step'], ended['package'], ended['returncode']), ('build', ISSUER, 101))
        self.assertEqual(ended['output'], [f'error: line {number}' for number in range(11, 31)])
        self.assertEqual(self.calls(mode='seeds'), [])
        self.assertIn(f'Ended early: build of {ISSUER}, return code 101', summary)

    def test_target_error_and_process_past_its_bound(self):
        self.spec('server')['sleep'] = {'seeds': 5}
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client', '--seconds', '5',
                                     TOOL_SECONDS=1.5), 2)
        data, summary = self.report()
        server, client = data['targets']
        self.assertEqual((server['outcome'], server['error']), ('error', {'step': 'seeds', 'returncode': None}))
        self.assertEqual(client['outcome'], 'passed')
        self.assertIn('error: step seeds, return code unknown', summary)

    def test_interruption_keeps_the_targets_ended(self):
        self.spec('client')['interrupt'] = 'seeds'
        self.assertEqual(self.invoke('--target', f'{HTTP}:server', '--target', f'{HTTP}:client',
                                     '--target', f'{HTTP}:events', '--seconds', '5'), 2)
        data, summary = self.report()
        self.assertEqual([row['name'] for row in data['targets']], ['server'])
        self.assertEqual(data['ended'], {'step': 'interrupted', 'package': None, 'returncode': None})
        self.assertEqual(self.calls(target='events'), [])
        self.assertIn('Ended early: interrupted', summary)


if __name__ == '__main__':
    unittest.main()
