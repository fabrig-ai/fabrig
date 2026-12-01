"""Scratch merges for temper/docs/design/protocol/tooling.md, 4.1."""
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest


ROOT = Path(__file__).resolve().parents[2]
BASELINE = 'temper/scripts/old-forms.txt'
RECORDING = 'temper/crates/temper-playground/stories/a/story-a.log'
GENERATOR = 'temper/tests/playground/tests/suite/walk.rs'
WALK = 'walk::story_a_walks_from_the_welcome_to_the_csv_change_landed'
CODEC = 'a/src/generated/note.rs'
SCHEMAS = ['b/schema/note-v1.schema', 'b/schema/note-v1-part1.schema']
CODEC_SOURCES = ['skein/testing/skein-codegen/src/lib.rs', 'skein/crates/skein-codec/src/schema.rs']
CODEC_LIST = 'tools/merge/codecs.txt'
JOURNEYS = 'temper/docs/design/client/web/journeys/'
IMAGE = 'temper/tests/one-process/golden/settled-current/'
IMAGE_TEST = 'upgrade::the_settled_image_matches_the_story'
IMAGE_ADDED = IMAGE + 'add.txt'
IMAGE_DELETED = IMAGE + 'deleted.txt'
IMAGE_MODIFIED = IMAGE + 'story.txt'
IMAGE_STABLE = IMAGE + 'state/clean'
IMAGE_BINARY = IMAGE + 'worker/forge.image'
BINARY_WITH_MARKER = b'opaque\x00data\n<<<<<<< only bytes\n'
HOOK_CONFIG = '.temper/hooks/config.toml'


def counts(first, second, comment='# Head baseline\n'):
    return (f'{comment}max_out {first}\nJournalRoom {second}\ntakes 0\n'
            'worst_case 0\ncore_call 0\nchild_state 0\nchild_event 0\ncomment:actual 0\ncomment:genuine 0\n')


class Merge(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='merge-')
        self.addCleanup(temporary.cleanup)
        self.job = Path(temporary.name)
        self.repository = self.job / 'fabrig'
        self.repository.mkdir()
        self.env = {'PATH': '/usr/bin:/bin', 'HOME': str(self.job),
                    'LANG': 'C.UTF-8', 'TEMPER_JOB': str(self.job)}
        self.git('init', '-q', '-b', 'head', '--object-format=sha1')
        self.git('config', 'user.name', 'Merge test')
        self.git('config', 'user.email', 'merge@example.test')
        self.git('config', 'commit.gpgsign', 'false')
        for name in ('.temper/hooks/merge', 'tools/merge/merge.py',
                     'tools/old_forms/old_forms.py', 'temper/scripts/old_forms.py'):
            target = self.repository / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, target)
        self.write(BASELINE, counts(12, 12))
        self.write('temper/uses.rs', 'const WORDS: &str = "' +
                   ' '.join(['max_out'] * 6 + ['JournalRoom'] * 6) + '";\n')
        self.write('temper/x.rs', 'const X: u8 = 0;\n')

    def git(self, *args, check=True):
        return subprocess.run(['git', *args], cwd=self.repository, env=self.env,
                              check=check, capture_output=True)

    def write(self, name, content):
        path = self.repository / name
        path.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(content, bytes):
            path.write_bytes(content)
        else:
            path.write_text(content, encoding='utf-8')

    def commit(self, message):
        self.git('add', '.')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD').stdout.decode().strip()

    def conflict(self, baseline=True, other=False, head_comment='# Head baseline\n',
                 base_comment='# Incoming baseline\n', trees=('temper',), delete=None,
                 other_path='temper/x.rs', other_paths=(), head_files=(), base_files=()):
        self.commit('common')
        self.git('branch', 'base')
        if baseline:
            for tree in trees:
                self.write(f'{tree}/scripts/old-forms.txt', counts(8, 4, head_comment))
            if delete == 'head':
                self.git('rm', '-f', BASELINE)
        if other:
            for path in (other_path, *other_paths):
                self.write(path, 'const X: u8 = 1;\n')
        for path, content in head_files:
            self.write(path, content)
        self.commit('head')
        head = self.git('rev-parse', 'HEAD').stdout.decode().strip()
        self.git('checkout', '-q', 'base')
        if baseline:
            for tree in trees:
                self.write(f'{tree}/scripts/old-forms.txt', counts(4, 8, base_comment))
            if delete == 'base':
                self.git('rm', '-f', BASELINE)
        if other:
            for path in (other_path, *other_paths):
                self.write(path, 'const X: u8 = 2;\n')
        for path, content in base_files:
            self.write(path, content)
        self.commit('base')
        base = self.git('rev-parse', 'HEAD').stdout.decode().strip()
        self.merge_conflict(head, base)

    def merge_conflict(self, head, base):
        self.git('checkout', '-q', 'head')
        merge = self.git('merge', '--no-edit', base, check=False)
        self.assertEqual(merge.returncode, 1, merge.stderr)
        (self.job / 'request.json').write_text(json.dumps(
            {'version': 1, 'head': head, 'base': base}), encoding='utf-8')

    def execute_merge(self):
        return subprocess.run(['fabrig/.temper/hooks/merge', 'merge', 'request.json'],
                              cwd=self.job, env=self.env, capture_output=True)

    def run_merge(self, settled, left, truncated=False):
        left = [{'path': item, 'kind': 'modified'} if isinstance(item, str) else item
                for item in left]
        paths = [item['path'] for item in left]
        previous = self.snapshot() if not settled else None
        left_before = {path: ((self.repository / path).read_bytes()
                              if (self.repository / path).is_file() else None,
                              self.git('--literal-pathspecs', 'ls-files', '--stage', '-z',
                                       '--', path).stdout) for path in paths}
        head = self.git('rev-parse', 'HEAD').stdout
        base = self.git('rev-parse', 'MERGE_HEAD').stdout
        execution = self.execute_merge()
        self.assertEqual(execution.returncode, 3 if left else 0, execution.stderr.decode())
        encoded = (self.job / 'result.json').read_bytes()
        self.assertLessEqual(len(encoded), 512)
        result = json.loads(encoded)
        if truncated:
            listed_left = result.get('left', [])
            self.assertEqual(listed_left, left[:len(listed_left)])
            self.assertEqual(result['settled'], settled[:len(result['settled'])])
            more = {'left': len(left) - len(listed_left),
                    'settled': len(settled) - len(result['settled']),
                    'read': 'git status --short; git log --name-status '
                            '--diff-filter=DR HEAD...MERGE_HEAD'}
            self.assertEqual(result['more'], more)
            self.assertGreater(more['left'] + more['settled'], 0)
            expected = {'settled': result['settled']}
            if listed_left:
                expected['left'] = listed_left
            expected['more'] = more
            for group, entries in (('left', left), ('settled', settled)):
                kept = len(result.get(group, []))
                if kept < len(entries):
                    candidate = json.loads(encoded)
                    candidate.setdefault(group, []).append(entries[kept])
                    candidate['more'][group] -= 1
                    if not (candidate['more']['left'] or candidate['more']['settled']):
                        del candidate['more']
                    self.assertGreater(len(self.encode(candidate)), 512)
        else:
            expected = {'settled': settled}
            if left:
                expected['left'] = left
        self.assertEqual(encoded, self.encode(expected))
        self.assertEqual(self.git('diff', '--name-only', '--diff-filter=U', '-z').stdout,
                         b''.join(os.fsencode(path) + b'\0' for path in paths))
        self.assertEqual(self.git('rev-parse', 'HEAD').stdout, head)
        self.assertEqual(self.git('rev-parse', 'MERGE_HEAD').stdout, base)
        for path in paths:
            self.assertEqual(((self.repository / path).read_bytes()
                              if (self.repository / path).is_file() else None,
                              self.git('--literal-pathspecs', 'ls-files', '--stage', '-z',
                                       '--', path).stdout), left_before[path])
        if previous is not None:
            self.assertEqual(self.snapshot(), previous)
        return execution

    @staticmethod
    def encode(result):
        return (json.dumps(result, ensure_ascii=True, separators=(',', ':')) + '\n').encode('ascii')

    def assert_stages(self, expected):
        stages = {}
        for entry in self.git('ls-files', '--unmerged', '-z').stdout.split(b'\0'):
            if entry:
                metadata, path = entry.split(b'\t', 1)
                stages.setdefault(os.fsdecode(path), set()).add(int(metadata.split()[2]))
        self.assertEqual(stages, expected)

    def snapshot(self):
        paths = set(self.git('ls-files', '-z').stdout.split(b'\0')) - {b''}
        files = {name: (self.repository / os.fsdecode(name)).read_bytes()
                 for name in paths if (self.repository / os.fsdecode(name)).is_file()}
        return self.git('ls-files', '--stage', '-z').stdout, files

    def assert_recounted(self, path=BASELINE, comment='# Head baseline\n'):
        expected = counts(6, 6, comment).encode()
        self.assertEqual((self.repository / path).read_bytes(), expected)
        self.assertEqual(self.git('show', f':0:{path}').stdout, expected)

    def forbid_journey_generation(self):
        executable = self.job / 'bin/cargo'
        executable.parent.mkdir()
        executable.write_text('#!/bin/sh\ntouch "$TEMPER_JOB/unexpected-cargo"\nexit 1\n',
                              encoding='utf-8')
        executable.chmod(0o755)
        self.env['PATH'] = str(executable.parent) + ':' + self.env['PATH']
        self.addCleanup(lambda: self.assertFalse((self.job / 'unexpected-cargo').exists()))

    def assert_base_entry(self, path):
        base = self.git('rev-parse', 'MERGE_HEAD').stdout.decode().strip()
        self.assertEqual((self.repository / path).read_bytes(),
                         self.git('show', f'{base}:{path}').stdout)
        self.assertEqual(self.git('show', f':0:{path}').stdout,
                         self.git('show', f'{base}:{path}').stdout)
        entry = self.git('ls-tree', base, '--', path).stdout.split()[0]
        self.assertEqual(self.git('ls-files', '--stage', '--', path).stdout.split()[0], entry)
        # The owner's bit alone: git leaves the rest to the umask, 022 or 077.
        self.assertEqual((self.repository / path).stat().st_mode & 0o100,
                         0o100 if entry == b'100755' else 0)

    def test_journey_written_conflicts_take_base_bytes_and_mode_without_generation(self):
        paths = (JOURNEYS + 'x/01.html',
                 JOURNEYS.replace('/web/', '/tui/') + 'x/123.txt',
                 JOURNEYS + 'x/recording', JOURNEYS + 'skein-ui.css',
                 JOURNEYS + 'journey.js',
                 JOURNEYS.replace('/web/', '/tui/') + 'theme.css',
                 JOURNEYS.replace('/web/', '/tui/') + 'tui-journey.js',
                 JOURNEYS + 'looks.html',
                 JOURNEYS.replace('/web/', '/tui/') + 'looks.html')
        for index, path in enumerate(paths):
            with self.subTest(path=path):
                self.setUp()
                self.forbid_journey_generation()
                self.write(path, 'common\n')
                # Alternate which side supplies an executable file.
                head_mode, base_mode = ((0o644, 0o755) if index % 2 == 0
                                        else (0o755, 0o644))
                (self.repository / path).chmod(head_mode)
                self.commit('common')
                self.git('branch', 'base')
                self.write(path, b'head\r\n\x00\xff\n')
                head = self.commit('head')
                self.git('checkout', '-q', 'base')
                self.write(path, b'base\r\n\x00\xfe\n')
                (self.repository / path).chmod(base_mode)
                base = self.commit('base')
                self.merge_conflict(head, base)
                self.run_merge([path], [])
                self.assert_base_entry(path)

    def test_journey_base_deletion_removes_tree_and_all_index_stages(self):
        path = JOURNEYS + 'x/01.html'
        self.forbid_journey_generation()
        self.write(path, 'common\n')
        self.commit('common')
        self.git('branch', 'base')
        self.write(path, 'head\n')
        head = self.commit('head')
        self.git('checkout', '-q', 'base')
        self.git('rm', path)
        base = self.commit('base deletes page')
        self.merge_conflict(head, base)
        self.assert_stages({path: {1, 2}})
        self.run_merge([path], [])
        self.assertFalse((self.repository / path).exists())
        self.assertEqual(self.git('ls-files', '--stage', '--', path).stdout, b'')

    def test_journey_head_deletion_restores_base_copy(self):
        path = JOURNEYS + 'x/01.html'
        self.forbid_journey_generation()
        self.write(path, 'common\n')
        self.commit('common')
        self.git('branch', 'base')
        self.git('rm', path)
        head = self.commit('head deletes page')
        self.git('checkout', '-q', 'base')
        self.write(path, 'base\n')
        (self.repository / path).chmod(0o755)
        base = self.commit('base')
        self.merge_conflict(head, base)
        self.assert_stages({path: {1, 3}})
        self.run_merge([path], [])
        self.assert_base_entry(path)

    def test_journey_renames_use_base_tree_at_each_conflicted_path(self):
        old, head_path, base_path = (JOURNEYS + 'x/' + name
                                     for name in ('01.html', '02.html', '03.html'))
        self.forbid_journey_generation()
        self.write(old, 'common\n' * 10)
        self.commit('common')
        self.git('branch', 'base')
        self.git('mv', old, head_path)
        head = self.commit('head renames page')
        self.git('checkout', '-q', 'base')
        self.git('mv', old, base_path)
        base = self.commit('base renames page')
        self.merge_conflict(head, base)
        self.assert_stages({old: {1}, head_path: {2}, base_path: {3}})
        self.run_merge(sorted([old, head_path, base_path]), [])
        for path in (old, head_path):
            self.assertFalse((self.repository / path).exists())
            self.assertEqual(self.git('ls-files', '--stage', '--', path).stdout, b'')
        self.assert_base_entry(base_path)

    def test_journey_sources_and_near_matches_are_left_with_their_records(self):
        for relative in ('x/README.md', 'x/setup', 'x/walk', 'overlay.css',
                         'x/1.html', 'x/01.html.bak', 'x/nested/01.html',
                         'x/skein-ui.css', 'x/looks.html', 'recording'):
            with self.subTest(path=relative):
                self.setUp()
                self.forbid_journey_generation()
                path = JOURNEYS + relative
                self.write(path, 'common\n')
                self.conflict(baseline=False, head_files=[(path, 'head\n')],
                              base_files=[(path, 'base\n')])
                self.run_merge([], [path])

    def test_journey_page_preserves_other_merge_rules(self):
        self.recording_generator()
        path = JOURNEYS + 'x/01.html'
        self.write(path, 'common\n')
        self.conflict(other=True,
                      head_files=[(path, 'head\n'), (RECORDING, 'head recording\n')],
                      base_files=[(path, 'base\n'), (RECORDING, 'base recording\n')])
        self.run_merge(sorted([BASELINE, RECORDING, path]), ['temper/x.rs'])
        self.assert_base_entry(path)
        self.assert_recounted()
        self.assert_generator_called()
        self.assertEqual((self.repository / RECORDING).read_text(),
                         'merged generator\ncommon left\ncommon right\n')

    def recording_generator(self, outcome='write'):
        self.write(RECORDING, 'common recording\n')
        self.write(GENERATOR, 'merged generator\n')
        self.write('left-input', 'common left\n')
        self.write('right-input', 'common right\n')
        executable = self.job / 'bin/cargo'
        executable.parent.mkdir()
        executable.write_text(
            '#!/usr/bin/python3\n'
            'import json, os, sys\nfrom pathlib import Path\n'
            'root = Path.cwd()\n'
            'job = Path(os.environ["TEMPER_JOB"])\n'
            '(job / "generator-call.json").write_text(json.dumps({\n'
            '    "args": sys.argv[1:], "cwd": str(root),\n'
            '    "write": os.environ.get("SKEIN_CODEGEN_WRITE"),\n'
            '    "bundle": os.environ.get("TEMPER_INTERNAL_BUNDLE")}))\n'
            f'target = root / {RECORDING!r}\n'
            'assert target.read_bytes() == b"", "the build needs an empty recording input"\n'
            f'outcome = {outcome!r}\n'
            'if outcome == "write":\n'
            f'    target.write_text((root / {GENERATOR!r}).read_text() +\n'
            '                      (root / "left-input").read_text() +\n'
            '                      (root / "right-input").read_text())\n'
            'elif outcome == "fail":\n'
            '    target.write_text("partial recording")\n    sys.exit(1)\n'
            'elif outcome == "markers":\n'
            '    target.write_text("<<<<<<< head\\n=======\\n>>>>>>> base\\n")\n',
            encoding='utf-8')
        executable.chmod(0o755)
        self.env['PATH'] = str(executable.parent) + ':' + self.env['PATH']

    def assert_generator_called(self):
        call_path = self.job / 'generator-call.json'
        self.assertTrue(call_path.is_file(), 'the recording generator was invoked')
        call = json.loads(call_path.read_bytes())
        self.assertEqual(call, {
            'args': ['nextest', 'run', '-p', 'temper-playground-world', '--test', 'suite',
                     '-E', f'test(={WALK})'],
            'cwd': str(self.repository), 'write': '1', 'bundle': 'none'})

    def test_recording_is_generated_on_the_merged_tree_and_only_known_paths_are_staged(self):
        self.recording_generator()
        unknown = ['temper/crates/temper-playground/stories/a/other.log',
                   'temper/testing/temper-recordings/b0/llm.json',
                   'temper/testing/temper-recordings/b1/llm.json']
        for path in unknown:
            self.write(path, 'common fixture\n')
        self.conflict(other=True, other_path=RECORDING, other_paths=unknown,
                      head_files=[('left-input', 'head input\n')],
                      base_files=[('right-input', 'base input\n'),
                                  (GENERATOR, 'incoming generator\n')])
        previous = {path: ((self.repository / path).read_bytes(),
                          self.git('ls-files', '--stage', '--', path).stdout) for path in unknown}
        self.run_merge(sorted([BASELINE, RECORDING]), sorted(unknown))
        expected = b'incoming generator\nhead input\nbase input\n'
        self.assertEqual((self.repository / RECORDING).read_bytes(), expected)
        self.assertEqual(self.git('show', f':0:{RECORDING}').stdout, expected)
        self.assert_recounted()
        self.assert_generator_called()
        for path in unknown:
            self.assertEqual(((self.repository / path).read_bytes(),
                              self.git('ls-files', '--stage', '--', path).stdout), previous[path])

    def test_failed_recording_generator_restores_conflict_and_index(self):
        self.recording_generator('fail')
        self.conflict(baseline=False, other=True, other_path=RECORDING)
        previous = self.snapshot()
        self.run_merge([], [RECORDING])
        self.assert_generator_called()
        self.assertEqual(self.snapshot(), previous)

    def test_recording_generator_must_produce_a_fresh_file(self):
        self.recording_generator('no-output')
        self.conflict(baseline=False, other=True, other_path=RECORDING)
        previous = self.snapshot()
        self.run_merge([], [RECORDING])
        self.assert_generator_called()
        self.assertEqual(self.snapshot(), previous)

    def test_recording_generator_cannot_leave_conflict_markers(self):
        self.recording_generator('markers')
        self.conflict(baseline=False, other=True, other_path=RECORDING)
        previous = self.snapshot()
        self.run_merge([], [RECORDING])
        self.assert_generator_called()
        self.assertEqual(self.snapshot(), previous)

    def test_unavailable_recording_generator_leaves_conflict(self):
        self.recording_generator()
        (self.job / 'bin/cargo').unlink()
        self.conflict(baseline=False, other=True, other_path=RECORDING)
        previous = self.snapshot()
        execution = self.run_merge([], [RECORDING])
        self.assertIn(b'No such file or directory', execution.stderr)
        self.assertEqual(self.snapshot(), previous)

    def test_conflicted_recording_generator_is_not_run(self):
        self.recording_generator()
        self.conflict(baseline=False, other=True, other_path=RECORDING, other_paths=[GENERATOR])
        previous = self.snapshot()
        execution = self.run_merge([], sorted([RECORDING, GENERATOR]))
        self.assertIn(b'generator source is missing or unmerged', execution.stderr)
        self.assertFalse((self.job / 'generator-call.json').exists())
        self.assertEqual(self.snapshot(), previous)

    def test_missing_recording_generator_is_not_run(self):
        self.recording_generator()
        (self.repository / GENERATOR).unlink()
        self.conflict(baseline=False, other=True, other_path=RECORDING)
        previous = self.snapshot()
        execution = self.run_merge([], [RECORDING])
        self.assertIn(b'generator source is missing or unmerged', execution.stderr)
        self.assertFalse((self.job / 'generator-call.json').exists())
        self.assertEqual(self.snapshot(), previous)

    def image_generator(self, outcome='write'):
        self.write('tools/merge/codecs.txt', '# No codecs in this merge.\n')
        self.write('left-input', 'common left\n')
        self.write('right-input', 'common right\n')
        executable = self.job / 'bin/cargo'
        executable.parent.mkdir()
        child = textwrap.dedent('''\
            import json, os, sys, time
            from pathlib import Path

            os.setpgrp()
            pid = os.getpid()
            Path(sys.argv[1]).write_text(json.dumps({
                'pid': pid, 'group': os.getpgrp(), 'session': os.getsid(pid)}))
            target = Path(sys.argv[2])
            end = time.monotonic() + 10
            while time.monotonic() < end:
                target.write_text('child still writing\\n')
                time.sleep(0.01)
            ''')
        executable.write_text('#!/usr/bin/python3\n' + textwrap.dedent(f'''\
            import json, os, shutil, subprocess, sys, time
            from pathlib import Path

            root = Path.cwd()
            job = Path(os.environ['TEMPER_JOB'])
            (job / 'image-call.json').write_text(json.dumps({{
                'args': sys.argv[1:], 'cwd': str(root),
                'write': os.environ.get('SKEIN_CODEGEN_WRITE'),
                'bundle': os.environ.get('TEMPER_INTERNAL_BUNDLE'),
                'image': os.environ.get('TEMPER_TEST_UPGRADE_IMAGE')}}))
            directory = root / {IMAGE!r}
            if directory.is_dir():
                shutil.rmtree(directory)
            directory.mkdir()
            target = root / {IMAGE_MODIFIED!r}
            target.write_bytes((root / 'left-input').read_bytes() +
                               (root / 'right-input').read_bytes())
            outcome = {outcome!r}
            if outcome == 'fail':
                print('partial output failed', file=sys.stderr)
                sys.exit(101)
            (directory / 'recount.txt').write_bytes((root / {BASELINE!r}).read_bytes())
            (root / {IMAGE_STABLE!r}).parent.mkdir()
            (root / {IMAGE_STABLE!r}).write_bytes(b'changed mode and bytes\\n')
            (root / {IMAGE_BINARY!r}).parent.mkdir()
            (root / {IMAGE_BINARY!r}).write_bytes({BINARY_WITH_MARKER!r})
            if outcome == 'timer':
                subprocess.Popen([sys.executable, '-c', {child!r},
                                  str(job / 'image-child.json'), str(directory / 'late.txt')])
                time.sleep(10)
            if outcome == 'markers':
                target.write_text('prefix\\n<<<<<<< head\\n=======\\n>>>>>>> base\\n')
            if outcome == 'stage-fails':
                (root / '.git/index.lock').touch()
            if outcome == 'zero':
                print('     Summary [   0.000s] 0 tests run: 0 passed, 42 skipped', file=sys.stderr)
                sys.exit(4)
            print('     Summary [   0.010s] 1 test run: 1 passed, 41 skipped', file=sys.stderr)
            if outcome == 'two':
                print('     Summary [   0.020s] 2 tests run: 2 passed, 40 skipped', file=sys.stderr)
            '''), encoding='utf-8')
        executable.chmod(0o755)
        self.env['PATH'] = str(executable.parent) + ':' + self.env['PATH']

    def assert_image_called(self):
        call = self.job / 'image-call.json'
        self.assertTrue(call.is_file(), 'the image generator was invoked')
        self.assertEqual(json.loads(call.read_bytes()), {
            'args': ['nextest', 'run', '--locked', '--profile', 'worlds-temper',
                     '-p', 'temper-one-process-world', '--test', 'suite', '-E', f'test(={IMAGE_TEST})'],
            'cwd': str(self.repository), 'write': '1', 'bundle': 'none', 'image': '1'})

    def image_conflict(self):
        self.write(IMAGE_MODIFIED, 'common story\n')
        self.write(IMAGE_DELETED, 'common file removed on base\n')
        self.write(IMAGE_STABLE, 'clean executable\n')
        (self.repository / IMAGE_STABLE).chmod(0o755)
        self.commit('common')
        self.git('branch', 'base')
        self.write(IMAGE_MODIFIED, 'head story\n')
        self.write(IMAGE_DELETED, 'head version of deleted file\n')
        self.write(IMAGE_ADDED, 'added on head\n')
        self.write('left-input', 'head input\n')
        head = self.commit('head')
        self.git('checkout', '-q', 'base')
        self.write(IMAGE_MODIFIED, 'base story\n')
        self.git('rm', '--', IMAGE_DELETED)
        self.write(IMAGE_ADDED, 'added on base\n')
        self.write('right-input', 'base input\n')
        base = self.commit('base')
        self.merge_conflict(head, base)
        self.assert_stages({IMAGE_ADDED: {2, 3}, IMAGE_DELETED: {1, 2}, IMAGE_MODIFIED: {1, 2, 3}})
        return [{'path': IMAGE_ADDED, 'kind': 'added'},
                {'path': IMAGE_DELETED, 'kind': 'deleted', 'by': 'base', 'commit': base[:12]},
                {'path': IMAGE_MODIFIED, 'kind': 'modified'}]

    def image_snapshot(self):
        directory = self.repository / IMAGE
        return {str(path.relative_to(directory)): (path.read_bytes(), stat.S_IMODE(path.stat().st_mode))
                for path in directory.rglob('*') if path.is_file()}

    def assert_image_restored(self, left, diagnostic):
        previous = self.image_snapshot()
        index = self.git('ls-files', '-s', '-z').stdout
        execution = self.run_merge([], left)
        self.assertIn(diagnostic, execution.stderr)
        self.assert_image_called()
        self.assertEqual(self.image_snapshot(), previous)
        self.assertEqual(self.git('ls-files', '-s', '-z').stdout, index)
        self.assertFalse(list(self.job.glob('.merge-image-*')))
        return previous

    def test_image_is_rebuilt_from_the_merged_tree_and_only_its_directory_is_staged(self):
        self.image_generator()
        conflicts = self.image_conflict()
        outside = ('--', '.', f':(exclude){IMAGE}')
        index = self.git('ls-files', '-s', '-z', *outside).stdout
        status = self.git('status', '--porcelain', '-z', *outside).stdout
        tree = {path: content for path, content in self.snapshot()[1].items()
                if not path.startswith(os.fsencode(IMAGE))}
        execution = self.run_merge([item['path'] for item in conflicts], [])
        self.assertIn(b'Summary [   0.010s] 1 test run', execution.stderr)
        self.assert_image_called()
        expected = {IMAGE_MODIFIED: b'head input\nbase input\n',
                    IMAGE_STABLE: b'changed mode and bytes\n', IMAGE_BINARY: BINARY_WITH_MARKER,
                    IMAGE + 'recount.txt': counts(12, 12).encode()}
        self.assertEqual(self.git('ls-files', '-z', '--', IMAGE).stdout,
                         b''.join(os.fsencode(path) + b'\0' for path in sorted(expected)))
        for path, content in expected.items():
            self.assertEqual((self.repository / path).read_bytes(), content)
            self.assertEqual(self.git('show', f':0:{path}').stdout, content)
            self.assertEqual(self.git('ls-files', '-s', '--', path).stdout.split()[0], b'100644')
        self.assertEqual(self.git('ls-files', '-s', '-z', *outside).stdout, index)
        self.assertEqual(self.git('status', '--porcelain', '-z', *outside).stdout, status)
        self.assertEqual({path: content for path, content in self.snapshot()[1].items()
                          if not path.startswith(os.fsencode(IMAGE))}, tree)
        self.assertFalse(list(self.job.glob('.merge-image-*')))

    def test_image_runs_after_the_baseline_recount(self):
        self.image_generator()
        self.write(IMAGE_MODIFIED, 'common story\n')
        self.conflict(other=True, other_path=IMAGE_MODIFIED)
        self.run_merge([BASELINE, IMAGE_MODIFIED], [])
        self.assert_image_called()
        self.assert_recounted()
        self.assertEqual(self.git('show', f':0:{IMAGE}recount.txt').stdout, counts(6, 6).encode())

    def test_image_does_not_run_beside_source_or_kept_image_conflicts(self):
        for path in ('temper/x.rs', 'temper/tests/one-process/golden/settled/story.txt'):
            with self.subTest(path=path):
                self.setUp()
                self.image_generator()
                self.write(IMAGE_MODIFIED, 'common story\n')
                self.write(path, 'common other file\n')
                self.conflict(baseline=False, other=True, other_path=IMAGE_MODIFIED, other_paths=[path])
                previous = self.image_snapshot()
                self.run_merge([], sorted([path, IMAGE_MODIFIED]))
                self.assertEqual(self.image_snapshot(), previous)
                self.assertFalse((self.job / 'image-call.json').exists())

    def image_rename(self, source, target):
        self.write(source, 'common file\n' * 10)
        self.commit('common')
        self.git('branch', 'base')
        self.write(source, 'head edits the source\n')
        head = self.commit('head edits the source')
        self.git('checkout', '-q', 'base')
        (self.repository / target).parent.mkdir(parents=True, exist_ok=True)
        self.git('mv', '--', source, target)
        rename = self.commit('base renames the source')
        # The net diff looks like a deletion to the merge. The separate rename
        # commit is still visible to the hook's history check.
        self.write(target, 'base rewrites the destination\n')
        base = self.commit('rewrite destination')
        self.merge_conflict(head, base)
        self.assert_stages({source: {1, 2}})
        return {'path': source, 'kind': 'renamed', 'by': 'base', 'to': target, 'commit': rename[:12]}

    def test_image_rejects_a_rename_out(self):
        self.image_generator()
        record = self.image_rename(IMAGE_MODIFIED, 'outside.txt')
        self.run_merge([], [record])
        self.assertFalse((self.job / 'image-call.json').exists())

    def test_image_rejects_a_rename_in(self):
        self.image_generator()
        source = 'outside.txt'
        self.write(source, 'common file\n')
        self.commit('common')
        self.git('branch', 'base')
        (self.repository / IMAGE).mkdir(parents=True)
        self.git('mv', '--', source, IMAGE_MODIFIED)
        head = self.commit('head renames into the image')
        self.git('checkout', '-q', 'base')
        self.write(IMAGE_MODIFIED, 'base adds the same destination\n')
        base = self.commit('base adds the destination')
        self.merge_conflict(head, base)
        self.assert_stages({IMAGE_MODIFIED: {2, 3}})
        self.run_merge([], [{'path': IMAGE_MODIFIED, 'kind': 'renamed', 'by': 'head',
                             'from': source, 'commit': head[:12]}])
        self.assertFalse((self.job / 'image-call.json').exists())

    def test_image_settles_a_rename_within_its_directory(self):
        self.image_generator()
        self.image_rename(IMAGE_MODIFIED, IMAGE + 'inside.txt')
        self.run_merge([IMAGE_MODIFIED], [])
        self.assert_image_called()
        self.assertEqual(self.git('show', f':0:{IMAGE_MODIFIED}').stdout, b'common left\ncommon right\n')
        self.assertFalse((self.repository / IMAGE / 'inside.txt').exists())

    def test_image_requires_exactly_one_test_in_the_last_summary(self):
        for outcome, diagnostic in (('zero', b'image generator exited 4'),
                                    ('two', b'did not report exactly one test run')):
            with self.subTest(outcome=outcome):
                self.setUp()
                self.image_generator(outcome)
                self.assert_image_restored(self.image_conflict(), diagnostic)

    def test_failed_image_run_restores_the_directory_and_index(self):
        self.image_generator('fail')
        self.assert_image_restored(self.image_conflict(), b'image generator exited 101')

    def test_image_timer_stops_a_writer_in_its_own_process_group_before_restore(self):
        try:
            (Path('/proc') / str(os.getpid()) / 'stat').read_bytes()
            for entry in Path('/proc').iterdir():
                if entry.name.isdecimal():
                    try:
                        (entry / 'stat').read_bytes()
                    except (FileNotFoundError, ProcessLookupError):
                        pass
            session = os.getsid(0)
        except (OSError, AttributeError) as error:
            self.skipTest(f'cannot list session processes: {error}')
        self.image_generator('timer')
        self.write(HOOK_CONFIG, 'format = 1\n[ merge ] # for this test\n timeout_seconds = 62\n')
        conflicts = self.image_conflict()
        started = time.monotonic()
        previous = self.assert_image_restored(conflicts, b'image generator timed out')
        self.assertLess(time.monotonic() - started, 5)
        child = json.loads((self.job / 'image-child.json').read_bytes())
        self.assertEqual(child['pid'], child['group'])
        self.assertNotEqual(child['session'], child['group'])
        self.assertNotEqual(child['session'], session)
        time.sleep(1)
        self.assertEqual(self.image_snapshot(), previous)
        try:
            fields = Path(f'/proc/{child["pid"]}/stat').read_bytes().rpartition(b')')[2].split()
        except FileNotFoundError:
            pass
        else:
            self.assertIn(fields[0], (b'Z', b'X'), 'the separate group still has a live writer')

    def test_image_never_starts_without_time_to_restore(self):
        self.image_generator()
        self.write(HOOK_CONFIG, '[merge]\ntimeout_seconds = 60\n')
        conflicts = self.image_conflict()
        previous = self.image_snapshot()
        execution = self.run_merge([], conflicts)
        self.assertIn(b'no time left for the image generator', execution.stderr)
        self.assertFalse((self.job / 'image-call.json').exists())
        self.assertEqual(self.image_snapshot(), previous)

    def test_image_with_a_text_marker_is_left_and_restored(self):
        self.image_generator('markers')
        self.assert_image_restored(self.image_conflict(), b'conflict marker in story.txt')

    def test_image_is_restored_when_staging_fails(self):
        self.image_generator('stage-fails')
        self.assert_image_restored(self.image_conflict(), b'index.lock')

    def codec_generator(self, outcome='write'):
        self.write(CODEC_LIST, '# Module, then ordered schema texts\n' + CODEC + ' ' + ' '.join(SCHEMAS) + '\n')
        self.write(CODEC, 'common generated module\n')
        self.write(SCHEMAS[0], self.codec_schema())
        self.write(SCHEMAS[1], '// schema fragment\n')
        for source in CODEC_SOURCES:
            self.write(source, 'common generator source\n')
        executable = self.job / 'bin/cargo'
        executable.parent.mkdir()
        executable.write_text(
            '#!/usr/bin/python3\n'
            'import json, os, sys\nfrom pathlib import Path\n'
            'root = Path.cwd()\n'
            'job = Path(os.environ["TEMPER_JOB"])\n'
            'log = job / "codec-call.json"\n'
            'calls = json.loads(log.read_bytes()) if log.exists() else []\n'
            'calls.append({"args": sys.argv[1:], "cwd": str(root),\n'
            '    "write": os.environ.get("SKEIN_CODEGEN_WRITE"),\n'
            '    "bundle": os.environ.get("TEMPER_INTERNAL_BUNDLE")})\n'
            'log.write_text(json.dumps(calls))\n'
            'assert sys.argv[1:8] == ["run", "-p", "skein-codegen", "--bin", "skein-codegen", "--", '
            f'{SCHEMAS[0]!r}]\n'
            f'outcome = {outcome!r}\n'
            'if outcome == "build-fail":\n    sys.exit(1)\n'
            'directory = Path(sys.argv[-1])\n'
            'assert directory.is_dir()\n'
            'target = directory / "note.rs"\n'
            'assert not target.exists(), "a fresh output is required"\n'
            'if outcome == "write":\n'
            '    target.write_text("// stub output\\n" + "".join((root / path).read_text() '
            'for path in sys.argv[7:-1]))\n'
            'elif outcome == "fail":\n'
            '    target.write_text("partial codec")\n    sys.exit(1)\n'
            'elif outcome == "empty":\n    target.write_bytes(b"")\n'
            'elif outcome == "markers":\n'
            '    target.write_text("<<<<<<< head\\n=======\\n>>>>>>> base\\n")\n',
            encoding='utf-8')
        executable.chmod(0o755)
        self.env['PATH'] = str(executable.parent) + ':' + self.env['PATH']

    @staticmethod
    def codec_schema(left='u8', right='u8'):
        return ('family note version 1\n'
                f'record Left = 1 {{\n    value: {left} = 1\n}}\n'
                '// Separate records change on separate branches.\n\n\n\n'
                f'record Right = 2 {{\n    value: {right} = 1\n}}\n')

    def codec_conflict(self, **kwargs):
        self.conflict(baseline=False, other=True, other_path=CODEC,
                      head_files=[(SCHEMAS[0], self.codec_schema(left='u16'))],
                      base_files=[(SCHEMAS[0], self.codec_schema(right='u32'))], **kwargs)

    def assert_codec_called(self):
        calls = json.loads((self.job / 'codec-call.json').read_bytes())
        self.assertEqual(len(calls), 1, 'only the listed module runs')
        call = calls[0]
        temporary = call['args'][-1]
        self.assertEqual(call, {
            'args': ['run', '-p', 'skein-codegen', '--bin', 'skein-codegen', '--', *SCHEMAS, temporary],
            'cwd': str(self.repository), 'write': '1', 'bundle': 'none'})
        self.assertEqual(Path(temporary).parent, (self.repository / CODEC).parent)
        self.assertFalse(Path(temporary).exists(), 'scratch output removed')

    def test_codec_is_regenerated_from_clean_merged_texts_and_staged(self):
        self.codec_generator()
        self.codec_conflict()
        target = self.repository / CODEC
        target.chmod(0o755)
        self.run_merge([CODEC], [])
        self.assert_codec_called()
        expected = ('// stub output\n' + self.codec_schema(left='u16', right='u32') +
                    '// schema fragment\n').encode()
        self.assertEqual(target.read_bytes(), expected)
        self.assertEqual(self.git('show', f':0:{CODEC}').stdout, expected)
        self.assertEqual(target.stat().st_mode & 0o777, 0o755)
        self.assertTrue(self.git('ls-files', '--stage', '--', CODEC).stdout.startswith(b'100755 '))

    def test_real_generator_settles_translation_from_merged_schema_and_maps(self):
        module = 'skein/tests/codec/src/generated/maps/mapped.rs'
        rows = [line for line in (ROOT / CODEC_LIST).read_text().splitlines()
                if line.split()[:1] == [module]]
        self.assertEqual(len(rows), 1)
        schema, maps = rows[0].split()[1:]
        for path in (schema, maps, module):
            self.write(path, (ROOT / path).read_bytes())
        self.write(CODEC_LIST, rows[0] + '\n')

        # Build the checkout's generator once; the scratch cargo command below
        # forwards to this binary, not a copy of the generated output.
        started = time.monotonic()
        build = subprocess.run(
            ['cargo', 'build', '--offline', '-p', 'skein-codegen', '--bin', 'skein-codegen',
             '--message-format=json'], cwd=ROOT, capture_output=True, text=True)
        print(f'merge: skein-codegen build: {time.monotonic() - started:.3f} s',
              file=sys.stderr, flush=True)
        self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
        binaries = [row['executable'] for line in build.stdout.splitlines()
                    if line.startswith('{') and (row := json.loads(line)).get('reason') == 'compiler-artifact'
                    and row.get('target', {}).get('name') == 'skein-codegen' and row.get('executable')]
        self.assertEqual(len(binaries), 1, build.stdout + build.stderr)
        executable = self.job / 'bin/cargo'
        executable.parent.mkdir()
        executable.write_text(
            '#!/usr/bin/python3\n'
            'import os, sys\n'
            'assert sys.argv[1:7] == ["run", "-p", "skein-codegen", "--bin", "skein-codegen", "--"]\n'
            f'os.execv({binaries[0]!r}, [{binaries[0]!r}, *sys.argv[7:]])\n', encoding='utf-8')
        executable.chmod(0o755)
        self.env['PATH'] = str(executable.parent) + ':' + self.env['PATH']

        def generate(directory):
            directory.mkdir(parents=True, exist_ok=True)
            run = subprocess.run(
                ['cargo', 'run', '-p', 'skein-codegen', '--bin', 'skein-codegen', '--',
                 schema, maps, str(directory)], cwd=self.repository, env=self.env,
                capture_output=True)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            return (directory / 'mapped.rs').read_bytes()

        original_schema = (self.repository / schema).read_text()
        original_maps = (self.repository / maps).read_text()
        changed_schema = original_schema.replace('record Empty {}', 'record Empty { count: u32 }')
        changed_maps = original_maps.replace('record Empty = d::Empty', 'record Empty = d::Vacant')
        self.assertNotEqual(changed_schema, original_schema)
        self.assertNotEqual(changed_maps, original_maps)
        self.commit('common mapped fixture')
        self.git('branch', 'base')
        self.write(schema, changed_schema)
        self.write(module, generate(self.job / 'head-output'))
        head = self.commit('schema adds a field to Empty')
        self.git('checkout', '-q', 'base')
        self.write(maps, changed_maps)
        self.write(module, generate(self.job / 'base-output'))
        base = self.commit('maps Empty to a different domain type')
        self.merge_conflict(head, base)
        self.assert_stages({module: {1, 2, 3}})
        self.assertEqual((self.repository / schema).read_text(), changed_schema)
        self.assertEqual((self.repository / maps).read_text(), changed_maps)
        expected = generate(self.job / 'merged-output')
        self.run_merge([module], [])
        self.assertEqual((self.repository / module).read_bytes(), expected)
        self.assertEqual(self.git('show', f':0:{module}').stdout, expected)
        self.assertNotRegex(expected, rb'(?m)^(<<<<<<<|=======|>>>>>>>)')

    def test_conflicted_codec_sources_leave_modules_unbuilt(self):
        for source in [SCHEMAS[0], *CODEC_SOURCES]:
            with self.subTest(source=source):
                self.setUp()
                self.codec_generator()
                other_codec = 'a/src/generated/second.rs'
                modules = [CODEC]
                if source != SCHEMAS[0]:
                    self.write(other_codec, 'common second module\n')
                    self.write(CODEC_LIST, CODEC + ' ' + ' '.join(SCHEMAS) + '\n' +
                               other_codec + ' ' + ' '.join(SCHEMAS) + '\n')
                    modules.append(other_codec)
                self.conflict(baseline=False, other=True, other_path=CODEC,
                              other_paths=[source, *modules[1:]])
                self.run_merge([], sorted([*modules, source]))
                self.assertFalse((self.job / 'codec-call.json').exists(), 'nothing is built')

    def test_failed_codec_generation_preserves_conflicted_bytes_mode_and_index(self):
        for outcome in ('build-fail', 'fail', 'no-output', 'empty', 'markers', 'unavailable'):
            with self.subTest(outcome=outcome):
                self.setUp()
                self.codec_generator(outcome)
                if outcome == 'unavailable':
                    (self.job / 'bin/cargo').unlink()
                self.codec_conflict()
                target = self.repository / CODEC
                target.chmod(0o755)
                mode = target.stat().st_mode
                self.run_merge([], [CODEC])
                self.assertEqual(target.stat().st_mode, mode)
                self.assertEqual(list(target.parent.glob('.merge-codec-*')), [])
                if outcome != 'unavailable':
                    self.assert_codec_called()

    def test_only_listed_codecs_run_and_conflicted_contents_supply_no_arguments(self):
        self.codec_generator()
        unknown = 'a/src/generated/unlisted.rs'
        self.write(unknown, '// Generated by skein-codegen from unlisted version 1.\n')
        self.conflict(baseline=False, other=True, other_path=CODEC, other_paths=[unknown],
                      head_files=[(CODEC, '// Generated by skein-codegen from evil/schema-v1.schema\n')],
                      base_files=[(CODEC, '// Generated by skein-codegen from other/schema-v2.schema\n')])
        self.run_merge([CODEC], [unknown])
        self.assert_codec_called()

    def test_conflicted_codec_list_is_not_used(self):
        self.codec_generator()
        row = CODEC + ' ' + ' '.join(SCHEMAS) + '\n'
        self.conflict(baseline=False, other=True, other_path=CODEC,
                      head_files=[(CODEC_LIST, '# Head list\n' + row)],
                      base_files=[(CODEC_LIST, '# Incoming list\n' + row)])
        self.run_merge([], [CODEC, CODEC_LIST])
        self.assertFalse((self.job / 'codec-call.json').exists(), 'a conflicted list supplies no command')

    def test_baseline_alone_is_recounted_and_staged(self):
        self.assertTrue(os.access(ROOT / '.temper/hooks/merge', os.X_OK))
        self.conflict()
        self.run_merge([BASELINE], [])
        self.assert_recounted()

    def test_baseline_beside_other_conflict(self):
        for path in ('temper/x.rs', '.temper/known-reds.md'):
            with self.subTest(path=path):
                self.setUp()
                self.conflict(other=True, other_path=path,
                              head_files=((path, '- test p head\n'),),
                              base_files=((path, '- test p incoming\n'),))
                conflict = (self.repository / path).read_bytes()
                stages = self.git('ls-files', '--stage', '--', path).stdout
                execution = self.run_merge([BASELINE], [{'path': path, 'kind':
                                                       'added' if path == '.temper/known-reds.md'
                                                       else 'modified'}])
                self.assert_recounted()
                self.assertEqual((self.repository / path).read_bytes(), conflict)
                self.assertEqual(self.git('ls-files', '--stage', '--', path).stdout, stages)
                self.assertNotIn(f'{path}: left:', execution.stderr.decode())

    def test_other_conflict_leaves_work_tree_and_index_unchanged(self):
        for path in ('temper/x.rs', '.temper/known-reds.md'):
            with self.subTest(path=path):
                self.setUp()
                self.conflict(baseline=False, other=True, other_path=path,
                              head_files=((path, '- test p head\n'),),
                              base_files=((path, '- test p incoming\n'),))
                previous = self.snapshot()
                execution = self.run_merge([], [{'path': path, 'kind':
                                                 'added' if path == '.temper/known-reds.md'
                                                 else 'modified'}])
                self.assertEqual(self.snapshot(), previous)
                self.assertNotIn(f'{path}: left:', execution.stderr.decode())

    def test_incoming_raise_is_left_unchanged(self):
        self.conflict(base_comment='# Incoming baseline\n# Raised: approved increase\n')
        previous = self.snapshot()
        self.run_merge([], [BASELINE])
        self.assertEqual(self.snapshot(), previous)

    def test_shared_raise_keeps_head_comments(self):
        head_comment = '# 2026\n# Head baseline\n# Raised: approved increase\n'
        self.conflict(head_comment=head_comment,
                      base_comment='# Incoming baseline\n# Raised: approved increase\n')
        self.run_merge([BASELINE], [])
        self.assert_recounted(comment=head_comment)

    def test_failed_recount_restores_conflict_and_leaves_index(self):
        self.write('temper/scripts/old_forms.py',
                   "from pathlib import Path\nimport sys\n"
                   "Path('scripts/old-forms.txt').write_text('partial recount')\n"
                   "sys.exit(1)\n")
        self.conflict()
        previous = self.snapshot()
        self.run_merge([], [BASELINE])
        self.assertEqual(self.snapshot(), previous)

    def test_recount_refuses_counts_above_both_sides(self):
        self.write('temper/uses.rs', 'const WORDS: &str = "' + 'max_out ' * 9 + '";\n')
        self.conflict()
        previous = self.snapshot()
        self.run_merge([], [BASELINE])
        self.assertEqual(self.snapshot(), previous)

    def test_all_four_tree_baselines_are_recounted(self):
        trees = ('skein', 'smith', 'jig', 'temper')
        for tree in trees[:-1]:
            # The same real counter and forms exercise each allowed path.
            self.write(f'{tree}/scripts/old-forms.txt', counts(12, 12))
            shutil.copy2(self.repository / 'temper/scripts/old_forms.py',
                         self.repository / tree / 'scripts/old_forms.py')
            shutil.copy2(self.repository / 'temper/uses.rs', self.repository / tree / 'uses.rs')
        self.conflict(trees=trees)
        paths = sorted(f'{tree}/scripts/old-forms.txt' for tree in trees)
        self.run_merge(paths, [])
        for path in paths:
            self.assert_recounted(path)

    def test_modify_delete_conflicts_are_left(self):
        self.conflict(delete='head')
        previous = self.snapshot()
        self.assert_stages({BASELINE: {1, 3}})
        commit = self.git('rev-parse', 'HEAD').stdout.decode().strip()
        self.run_merge([], [{'path': BASELINE, 'kind': 'deleted', 'by': 'head',
                             'commit': commit[:12]}])
        self.assertEqual(self.snapshot(), previous)

    def test_delete_modify_conflicts_are_left(self):
        self.conflict(delete='base')
        previous = self.snapshot()
        self.assert_stages({BASELINE: {1, 2}})
        commit = self.git('rev-parse', 'MERGE_HEAD').stdout.decode().strip()
        self.run_merge([], [{'path': BASELINE, 'kind': 'deleted', 'by': 'base',
                             'commit': commit[:12]}])
        self.assertEqual(self.snapshot(), previous)

    def test_added_on_both_sides_is_named(self):
        path = 'added.txt'
        self.conflict(baseline=False, head_files=[(path, 'head\n')],
                      base_files=[(path, 'base\n')])
        self.assert_stages({path: {2, 3}})
        self.run_merge([], [{'path': path, 'kind': 'added'}])

    def test_deleting_commit_precedes_the_base_tip(self):
        path = '.temper/known-reds.md'
        self.write(path, '- shared red\n')
        self.commit('common')
        self.git('branch', 'base')
        self.write(path, '- shared red\n- head red\n')
        head = self.commit('append red')
        self.git('checkout', '-q', 'base')
        self.git('rm', path)
        deletion = self.commit('delete reds')
        self.write('unrelated', 'later\n')
        base = self.commit('later base tip')
        self.merge_conflict(head, base)
        self.assert_stages({path: {1, 2}})
        self.run_merge([], [{'path': path, 'kind': 'deleted', 'by': 'base',
                             'commit': deletion[:12]}])

    def test_rename_before_rewrite_is_not_reported_as_deletion(self):
        for by in ('base', 'head'):
            with self.subTest(by=by):
                self.setUp()
                source = 'old\n"\\é[*].txt'
                target = 'new\n"\\é[*].txt'
                # A later deletion that a nonliteral pathspec could also match.
                decoy = 'old\n"é*.txt'
                self.write(source, 'common file\n' * 10)
                self.write(decoy, 'decoy\n')
                self.commit('common')
                self.git('branch', 'base')
                if by == 'base':
                    self.write(source, 'common file\n' * 10 + 'head addition\n')
                    head = self.commit('head modifies source')
                    self.git('checkout', '-q', 'base')
                self.git('mv', '--', source, target)
                rename = self.commit('pure rename')
                self.write(target, 'rewritten destination\n' * 10)
                self.git('rm', '--', decoy)
                renamed_tip = self.commit('rewrite destination and remove decoy')
                if by == 'base':
                    base = renamed_tip
                else:
                    head = renamed_tip
                    self.git('checkout', '-q', 'base')
                    self.write(source, 'common file\n' * 10 + 'base addition\n')
                    base = self.commit('base modifies source')
                self.merge_conflict(head, base)
                self.assert_stages({source: {1, 2} if by == 'base' else {1, 3}})
                self.run_merge([], [{'path': source, 'kind': 'renamed', 'by': by,
                                     'to': target, 'commit': rename[:12]}])

    def test_history_diff_failure_names_commit_and_missing_blob(self):
        old, new = 'old.md', 'new.md'
        self.write(old, 'common file\n' * 10)
        self.commit('common')
        self.git('branch', 'base')
        self.write(old, 'head version\n' * 10)
        head = self.commit('head modifies old file')
        self.git('checkout', '-q', 'base')
        self.write(old, 'base version\n' * 10)
        parent = self.commit('base modifies old file')
        self.git('rm', old)
        self.write(new, 'unrelated txt\n' * 10)
        base = self.commit('base deletes old file and adds unrelated one')
        self.merge_conflict(head, base)
        self.assert_stages({old: {1, 2}})
        blob = self.git('rev-parse', f'{parent}:{old}').stdout.decode().strip()
        (self.repository / '.git/objects' / blob[:2] / blob[2:]).unlink()

        execution = self.execute_merge()
        self.assertEqual(execution.returncode, 1, execution.stderr)
        self.assertFalse((self.job / 'result.json').exists())
        last = execution.stderr.splitlines()[-1]
        self.assertEqual(last, (f'merge: git diff-tree {base[:12]}^1 {base[:12]}: '
                                f'fatal: unable to read {blob}').encode())
        self.assertLessEqual(len(last), 128)

    def test_rename_into_an_added_path_names_its_source(self):
        source = 'old\n"\\é[*].txt'
        target = 'new\n"\\é[*].txt'
        self.write(source, 'common file\n')
        self.commit('common')
        self.git('branch', 'base')
        self.git('mv', '--', source, target)
        head = self.commit('rename on head')
        self.git('checkout', '-q', 'base')
        self.write(target, 'added on base\n')
        base = self.commit('base adds destination')
        self.merge_conflict(head, base)
        self.assert_stages({target: {2, 3}})
        self.run_merge([], [{'path': target, 'kind': 'renamed', 'by': 'head',
                             'from': source, 'commit': head[:12]}])

    def test_both_sides_rename_into_one_path(self):
        target = 'destination'
        self.write('first', 'first file\n')
        self.write('second', 'second file\n')
        self.commit('common')
        self.git('branch', 'base')
        self.git('mv', 'first', target)
        head = self.commit('head rename')
        self.git('checkout', '-q', 'base')
        self.git('mv', 'second', target)
        base = self.commit('base rename')
        self.merge_conflict(head, base)
        self.assert_stages({target: {2, 3}})
        self.run_merge([], [{'path': target, 'kind': 'renamed', 'by': 'both'}])

    def test_both_sides_rename_away_from_one_path(self):
        self.write('source', 'common file\n')
        self.commit('common')
        self.git('branch', 'base')
        self.git('mv', 'source', 'head-name')
        head = self.commit('head rename')
        self.git('checkout', '-q', 'base')
        self.git('mv', 'source', 'base-name')
        base = self.commit('base rename')
        self.merge_conflict(head, base)
        self.assert_stages({'source': {1}, 'head-name': {2}, 'base-name': {3}})
        self.run_merge([], [{'path': 'base-name', 'kind': 'unknown'},
                            {'path': 'head-name', 'kind': 'unknown'},
                            {'path': 'source', 'kind': 'renamed', 'by': 'both'}])

    def test_rename_delete_with_no_removal_of_index_path_is_unknown(self):
        self.write('source', 'common file\n')
        self.commit('common')
        self.git('branch', 'base')
        self.git('mv', 'source', 'destination')
        head = self.commit('head rename')
        self.git('checkout', '-q', 'base')
        self.git('rm', 'source')
        base = self.commit('base deletes source')
        self.merge_conflict(head, base)
        self.assert_stages({'destination': {1, 2}})
        self.run_merge([], [{'path': 'destination', 'kind': 'unknown'}])

    def test_path_with_newline_is_left(self):
        path = 'temper/other\n"\\é[*].rs'
        self.write(path, 'const X: u8 = 0;\n')
        self.conflict(baseline=False, other=True, other_path=path)
        previous = self.snapshot()
        self.run_merge([], [path])
        self.assertEqual(self.snapshot(), previous)

    def test_many_conflicts_list_the_paths_that_fit_and_count_the_rest(self):
        paths = [f'temper/z{number:02d}-' + 'x' * 43 + '.rs' for number in range(20)]
        for path in paths:
            self.write(path, 'const X: u8 = 0;\n')
        self.conflict(other=True, other_path=paths[0], other_paths=paths[1:])
        self.assert_stages({path: {1, 2, 3} for path in [BASELINE, *paths]})
        self.run_merge([BASELINE], paths, truncated=True)
        result = json.loads((self.job / 'result.json').read_bytes())
        self.assertTrue(result['left'])
        self.assertEqual(result['settled'], [])
        self.assertEqual(result['more']['settled'], 1)
        self.assert_recounted()

    def test_oversized_left_omits_later_records_but_not_settled(self):
        path = 'a/' + ('x' * 200 + '/') * 3 + 'file'
        self.write(path, 'common\n')
        self.write('z', 'common\n')
        self.conflict(other=True, other_path=path, other_paths=['z'])
        self.assert_stages({BASELINE: {1, 2, 3}, path: {1, 2, 3}, 'z': {1, 2, 3}})
        self.run_merge([BASELINE], [path, 'z'], truncated=True)
        result = json.loads((self.job / 'result.json').read_bytes())
        self.assertNotIn('left', result)
        self.assertEqual(result['settled'], [BASELINE])
        self.assertEqual(result['more']['left'], 2)
        self.assert_recounted()

    def test_one_path_larger_than_the_result_is_counted(self):
        path = 'temper/' + ('x' * 200 + '/') * 3 + 'file.rs'
        self.write(path, 'const X: u8 = 0;\n')
        self.conflict(baseline=False, other=True, other_path=path)
        previous = self.snapshot()
        self.run_merge([], [path], truncated=True)
        result = json.loads((self.job / 'result.json').read_bytes())
        self.assertNotIn('left', result)
        self.assertEqual(result['more']['left'], 1)
        self.assertEqual(self.snapshot(), previous)


if __name__ == '__main__':
    unittest.main()
