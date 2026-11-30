"""Exercise the pre-merge hook in the worker's job directory."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
HOOK = 'tools/citations/pre-merge'  # .temper/hooks/pre-merge while it is on
MOVER = 'tools/citations/move.py'
MAPS = 'tools/citations/maps'
DOC = 'temper/docs/design/x.md'
TWO = 'temper/docs/design/x-two.md'
STATUS = 'temper/docs/design/x-two.status.md'
TEXT = '# X\n\n## 1. One\n\nKeep.\n\n## 2. Two\n\nOriginal text.\n'
SPLIT = f'{DOC} 2 -> {TWO}\ntitle {TWO}: Two\n'
ADD_DATE = '2026-01-02T23:30:00-05:00'
UTC_DATE = '2026-01-03'


class Replay(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='citations-replay-test-')
        self.addCleanup(temporary.cleanup)
        self.job = Path(temporary.name)
        self.repository = self.job / 'fabrig'
        self.env = {'PATH': os.defpath, 'HOME': str(self.job), 'TEMPER_JOB': str(self.job), 'LANG': 'C.UTF-8'}
        for name in (HOOK, MOVER, 'tools/citations/replay.py', 'tools/citations/citations.py'):
            path = self.repository / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, path)
        self.write(DOC, TEXT)

    def git(self, *args, check=True, input=None, date=ADD_DATE):
        env = dict(self.env, GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
        result = subprocess.run(('git', *args), cwd=self.repository, env=env,
                                capture_output=True, input=input)
        if check:
            self.assertEqual(result.returncode, 0, result.stderr)
        return result

    def write(self, path, text):
        path = self.repository / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')

    def read(self, path):
        return (self.repository / path).read_text(encoding='utf-8')

    def object_id(self, name):
        return self.git('rev-parse', name).stdout.decode('ascii').strip()

    def commit(self, message, date=ADD_DATE):
        self.git('add', '-A')
        self.git('commit', '--quiet', '--allow-empty', '-m', message, date=date)
        return self.object_id('HEAD')

    def start(self, object_format='sha1'):
        self.git('init', '--quiet', '-b', 'main', f'--object-format={object_format}')
        self.git('config', 'user.name', 'Replay test')
        self.git('config', 'user.email', 'replay-test@example.invalid')
        self.git('config', 'commit.gpgsign', 'false')
        ancestor = self.commit('Common')
        self.git('branch', 'branch')
        return ancestor

    def add_map(self, name='split-x.map', mapping=SPLIT, utc_date=UTC_DATE, date=ADD_DATE):
        path = f'{MAPS}/{name}'
        self.write(path, mapping)
        result = subprocess.run(('python3', '-I', '-B', MOVER, '--date', utc_date, path),
                                cwd=self.repository, env=self.env, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return self.commit('Move sections', date=date)

    def checkout_state(self):
        commits = self.git('for-each-ref', '--format=%(refname) %(objectname)').stdout
        attached = self.git('symbolic-ref', '-q', 'HEAD', check=False).stdout
        index = (self.repository / '.git/index').read_bytes()
        status = self.git('--no-optional-locks', 'status', '--porcelain=v1', '--untracked-files=all').stdout
        worktrees = self.git('worktree', 'list', '--porcelain').stdout
        self.assertEqual(status, b'')
        self.assertEqual(worktrees.count(b'worktree '), 1, worktrees)
        return self.object_id('HEAD'), commits, attached, index, worktrees

    def invoke(self, head, base, exit_code=0):
        self.assertEqual(self.object_id('HEAD'), head)
        before = self.checkout_state()
        (self.job / 'request.json').write_text(json.dumps({'version': 1, 'head': head, 'base': base}),
                                               encoding='utf-8')
        result = subprocess.run((f'fabrig/{HOOK}', 'pre-merge', 'request.json'),
                                cwd=self.job, env=self.env, capture_output=True)
        output = self.job / 'result.json'
        raw = output.read_bytes() if output.exists() else b''
        self.assertEqual(result.returncode, exit_code, result.stdout + result.stderr + raw)
        self.assertEqual(self.checkout_state(), before)
        self.assertEqual({p.name for p in self.job.iterdir()}, {'fabrig', 'request.json', 'result.json'})
        result = json.loads(raw)
        if exit_code == 0:
            self.assertEqual(list(result), ['head', 'base', 'merge_base', 'said'])
            for member in ('head', 'base', 'merge_base'):
                self.assertRegex(result[member], rf'^[0-9a-f]{{{len(head)}}}$')
                self.assertEqual(self.git('cat-file', '-t', result[member]).stdout, b'tree\n')
        else:
            self.assertEqual(list(result), ['said'])
        return result, raw

    def merge_trees(self, trees, head, base):
        """Make the three commits, merge them, then restore the real parents."""
        def commit_tree(tree, *parent):
            return self.git('commit-tree', tree, *parent, input=b'Given tree\n').stdout.decode('ascii').strip()

        ancestor = commit_tree(trees['merge_base'])
        ours = commit_tree(trees['head'], '-p', ancestor)
        theirs = commit_tree(trees['base'], '-p', ancestor)
        self.git('checkout', '--quiet', '--detach', ours)
        self.git('merge', '--no-commit', '--no-ff', '--', theirs)
        self.git('update-ref', '--no-deref', 'HEAD', head)
        (self.repository / '.git/MERGE_HEAD').write_text(base + '\n', encoding='ascii')
        self.assertEqual(self.git('ls-files', '-u').stdout, b'')

    def test_branch_edit_follows_main_split(self):
        self.start()
        base = self.add_map()
        retained = self.read(DOC)
        self.git('checkout', '--quiet', 'branch')
        self.write(DOC, TEXT.replace('Original text.', 'Branch edit.'))
        head = self.commit('Edit section two')
        trees, _ = self.invoke(head, base)
        self.assertEqual(trees['base'], self.object_id(f'{base}^{{tree}}'))
        self.merge_trees(trees, head, base)
        self.assertEqual(self.read(TWO), '# Two\n\nBranch edit.\n')
        self.assertEqual(self.read(DOC), retained)

    def test_branch_edit_follows_help_directory_into_temper_docs(self):
        old, new = 'temper/docs/help', 'temper/crates/temper-docs/help'
        original = '# Help\n\nOriginal text.\n'
        edited = '# Help\n\nBranch edit.\n'
        self.write(f'{old}/a.md', original)
        self.start()
        self.git('rm', f'{old}/a.md')
        self.write(f'{new}/a.md', original)
        self.write(f'{MAPS}/move-help.map', f'{old}/ -> {new}/\n')
        base = self.commit('Move help pages')
        self.git('checkout', '--quiet', 'branch')
        self.write(f'{old}/a.md', edited)
        head = self.commit('Edit help page')

        trees, _ = self.invoke(head, base)
        self.merge_trees(trees, head, base)
        self.assertFalse((self.repository / old).exists())
        self.assertEqual(self.read(f'{new}/a.md'), edited)

    def test_main_edit_follows_branch_split(self):
        self.start()
        self.write(DOC, TEXT.replace('Original text.', 'Main edit.'))
        base = self.commit('Edit section two')
        self.git('checkout', '--quiet', 'branch')
        head = self.add_map()
        trees, _ = self.invoke(head, base)
        self.assertEqual(trees['head'], self.object_id(f'{head}^{{tree}}'))
        self.merge_trees(trees, head, base)
        self.assertEqual(self.read(TWO), '# Two\n\nMain edit.\n')

    def test_map_that_cannot_apply_leaves_the_original_conflict(self):
        self.start()
        base = self.add_map()
        self.git('checkout', '--quiet', 'branch')
        self.write(DOC, TEXT.replace('## 2.', '## 3.'))
        head = self.commit('Renumber section two')
        result, _ = self.invoke(head, base, exit_code=3)
        self.assertIn(f"{MAPS}/split-x.map doesn't apply to the head: move:", result['said'])
        self.assertIn(f'source section does not exist uniquely: {DOC} 2', result['said'])
        ordinary = self.git('merge', '--no-commit', '--no-ff', base, check=False)
        self.assertEqual(ordinary.returncode, 1, ordinary.stdout + ordinary.stderr)
        self.assertEqual(self.git('diff', '--name-only', '--diff-filter=U').stdout.decode(), DOC + '\n')

    def test_wrong_citation_stops_replay(self):
        self.start()
        base = self.add_map(mapping=f'{DOC} 2 -> {DOC} 9\n')
        self.git('checkout', '--quiet', 'branch')
        self.write('temper/docs/design/ref.md', '# Reference\n\nSee `x.md`, 9.\n')
        head = self.commit('Cite a missing heading')
        result, _ = self.invoke(head, base, exit_code=3)
        self.assertIn(f"{MAPS}/split-x.map doesn't apply to the head: Wrong:", result['said'])
        self.assertIn('ref.md:', result['said'])

    def test_no_new_maps(self):
        self.write(f'{MAPS}/old.map', 'A map at the common commit is never reapplied.\n')
        self.start()
        self.write(f'{MAPS}/old.map', 'Its tip can even modify the map.\n')
        self.write(f'{MAPS}/notes.txt', 'Not a map.\n')
        self.write(f'{MAPS}/nested/ignored.map', 'Not a direct child.\n')
        base = self.commit('No direct map additions')
        self.git('checkout', '--quiet', 'branch')
        self.git('rm', '--quiet', f'{MAPS}/old.map')
        head = self.commit('Retire the old map')
        result, _ = self.invoke(head, base, exit_code=3)
        self.assertEqual(result['said'], 'no new maps')

    def test_comment_only_map_is_skipped(self):
        self.start()
        self.write(f'{MAPS}/notes.map', '\n  # Comment only\n\t\n')
        base = self.commit('Notes, not a move')
        self.git('checkout', '--quiet', 'branch')
        head = self.commit('No maps')
        result, _ = self.invoke(head, base, exit_code=3)
        self.assertEqual(result['said'], 'no new maps')

    def test_same_map_added_on_both_sides_is_not_reapplied(self):
        self.start()
        base = self.add_map()
        self.git('checkout', '--quiet', 'branch')
        head = self.add_map(date='2026-01-03T06:00:00Z')
        self.assertNotEqual(head, base)
        result, _ = self.invoke(head, base, exit_code=3)
        self.assertEqual(result['said'], 'no new maps')

    def test_maps_follow_addition_order_then_base_before_head_on_ancestor(self):
        self.start()
        final = 'temper/docs/design/x-final.md'
        one = 'temper/docs/design/x-one.md'
        self.add_map('z-first.map')
        base = self.add_map('a-second.map', f'{TWO} -> {final}\n', '2026-01-01', '2026-01-01T00:00:00Z')
        self.git('checkout', '--quiet', 'branch')
        head = self.add_map('head.map', f'{DOC} 1 -> {one}\ntitle {one}: One\n')
        trees, _ = self.invoke(head, base)
        replayed = [(name, tree) for tree, names in [('head', ('z-first', 'a-second')),
                                                     ('base', ('head',)),
                                                     ('merge base', ('z-first', 'a-second', 'head'))]
                    for name in names]
        self.assertEqual(trees['said'], '; '.join(f'replayed {MAPS}/{name}.map on the {tree}'
                                                 for name, tree in replayed))
        self.merge_trees(trees, head, base)
        self.assertEqual(self.read(final), '# Two\n\nOriginal text.\n')
        self.assertEqual(self.read(one), '# One\n\nKeep.\n')
        self.assertFalse((self.repository / TWO).exists())

    def test_replay_is_deterministic_and_uses_addition_date_and_tip_text(self):
        self.start()
        self.add_map()
        self.write(f'{MAPS}/split-x.map', SPLIT.replace('title ' + TWO + ': Two', 'title ' + TWO + ': Revised'))
        self.write(TWO, self.read(TWO).replace('# Two', '# Revised'))
        base = self.commit('Change the title after adding the map', date='2026-02-06T00:00:00Z')
        self.git('checkout', '--quiet', 'branch')
        head = self.commit('No moves')
        trees, raw = self.invoke(head, base)
        _, again = self.invoke(head, base)
        self.assertEqual(raw, again)
        for side in ('head', 'merge_base'):
            status = self.git('show', f'{trees[side]}:{STATUS}').stdout
            self.assertIn(f'\n{UTC_DATE}. Where the tree'.encode('ascii'), status)
            self.assertEqual(self.git('show', f'{trees[side]}:{TWO}').stdout, b'# Revised\n\nOriginal text.\n')

    def test_result_fits_the_bound_with_ascii_escapes_and_counts_omissions(self):
        self.start(object_format='sha256')
        base = self.add_map('é.map')
        source = TWO
        for i in range(3):
            destination = f'temper/docs/design/x-{i}.md'
            name = f'long-{i}-' + 'é' * 50 + '.map'
            base = self.add_map(name, f'{source} -> {destination}\n')
            source = destination
        self.git('checkout', '--quiet', 'branch')
        head = self.commit('No maps')
        result, raw = self.invoke(head, base)
        self.assertLessEqual(len(raw), 512)
        self.assertIn(br'\u00e9.map', raw)
        self.assertEqual(raw, (json.dumps(result, ensure_ascii=True, separators=(',', ':')) + '\n').encode('ascii'))
        self.assertEqual(result['said'], f'replayed {MAPS}/é.map on the head; 7 more map applications')
        self.assertEqual(self.git('show', f'{result["head"]}:{source}').stdout, b'# Two\n\nOriginal text.\n')


if __name__ == '__main__':
    unittest.main()
