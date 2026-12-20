"""Delivery policy checks with recording fakes and a scratch counts repository."""
import contextlib
from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock


def module(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    loaded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(loaded)
    return loaded


HERE = Path(__file__).resolve().parent
PRE = module(HERE / 'pre_pr.py')
PLAN = module(HERE / 'workspace.py')
GATE = module(HERE.parents[1] / '.forgejo/scripts/gate_scope.py')
POPEN = subprocess.Popen


def setUpModule():
    # Close tests opt in with their own settings and result files, not the caller's.
    close_variables = ('TEMPER_JOB', 'TEMPER_CLOSE_REFUSAL', 'TEMPER_CLOSE_OUTDATED')
    env = {key: value for key, value in os.environ.items() if key not in close_variables}
    unittest.enterModuleContext(mock.patch.dict(os.environ, env, clear=True))
    guard = mock.patch.object(subprocess, 'Popen', side_effect=AssertionError('unexpected real subprocess'))
    guard.start()
    unittest.addModuleCleanup(guard.stop)


def deny_result_replace(result):
    replace = os.replace

    def denied(source, path):
        if path == result:
            raise PermissionError('result directory is not writable')
        replace(source, path)

    return mock.patch.object(os, 'replace', side_effect=denied)


def stream_build(text, output):
    log = PRE.Tail()
    with redirect_stdout(io.TextIOWrapper(io.BytesIO())):
        for line in text.encode().splitlines(keepends=True):
            output(line, log)
    return log.text()


def fixture_package(root, name, directory, deps=(), tests=('suite', 'live')):
    directory = root / directory
    sources = [(name, 'lib', 'src/lib.rs'), *((test, 'test', f'tests/{test}.rs') for test in tests)]
    return dict(name=name, id=name, manifest_path=str(directory / 'Cargo.toml'),
                dependencies=[{'path': str(path)} for path in deps],
                targets=[dict(name=target, kind=[kind], test=True, src_path=str(directory / path))
                         for target, kind, path in sources])


def close_plan(root, paths, packages, env, base=None):
    tiers = root / 'tools/tiers'
    tiers.mkdir(parents=True, exist_ok=True)
    (tiers / 'layers.toml').touch()
    (tiers / 'packages.toml').touch()
    data = dict(packages=list(packages.values()), workspace_members=list(packages),
                target_directory=str(root / 'target'))
    with mock.patch.multiple(PRE, metadata=mock.Mock(return_value=data),
                             format_changes=mock.Mock(return_value=[]),
                             citations=mock.Mock(return_value=(0, [])),
                             outward=mock.Mock(return_value=(0, [])),
                             harness=mock.Mock(return_value=(0, [])),
                             close_test_profile=mock.Mock(return_value=([], set())),
                             close_budgets=mock.Mock(return_value=[])), redirect_stdout(io.StringIO()) as log:
        errors = []
        suites = PRE.workspace_checks(root, paths, 'tree', env, errors, {}, completed_goal=True,
                                      counts_source=(root, env), base_id=base)
        if errors:
            raise AssertionError(errors)
        if not suites:
            PRE.close_test_profile.assert_not_called()
            return {}, log.getvalue()
        return dict(PRE.close_test_profile.call_args.args[4]), log.getvalue()


class Packages(unittest.TestCase):
    maxDiff = None

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.packages = {}
        self.add_package('leaf', 'skein/leaf')
        self.add_package('middle', 'skein/middle', ('leaf',))
        self.add_package('top', 'skein/top', ('middle',))
        self.layers = {'skein': {name + '::live': 'end-to-end' for name in self.packages}}

    def add_package(self, name, directory, deps=(), *, tests=('suite', 'live')):
        dep_paths = [Path(self.packages[dep]['manifest_path']).parent for dep in deps]
        self.packages[name] = fixture_package(self.root, name, directory, dep_paths, tests)

    def add_repository_step(self):
        self.add_package('fabrig-boundary', 'tests/boundary', tests=('outward', 'repository'))

    def plan(self, *paths):
        return dict(PLAN.package_plan(self.root, paths, self.packages, self.layers))

    def test_only_changed_crate_and_direct_consumers(self):
        self.assertEqual(self.plan('skein/leaf/src/item.rs'), {(('--lib',), ('--test', 'suite')): ['leaf', 'middle']})

    def test_one_integration_test_uses_one_binary(self):
        groups = self.plan('skein/leaf/tests/suite.rs')
        directory = self.root / 'target/close'
        self.assertEqual(list(PLAN.rust_commands(groups, {}, directory)),
                         [['tools/tiers/one-process', '--out', str(directory / str(step)), profile,
                           '--offline', '--locked', '--no-tests=warn', '-p', 'leaf',
                           '-E', 'default() & (((package(=leaf)) & ((kind(test) & binary(=suite)))))']
                          for step, profile in enumerate(('default', 'fuzzy'))])

    def test_every_group_runs_in_one_run_with_its_own_targets(self):
        groups = {(('--lib',), ('--test', 'suite')): ['leaf', 'middle'], (('--bin', 'serve'),): ['top'],
                  (): ['quiet'], (('--lib',),): ['fabrig-boundary']}
        commands = list(PLAN.rust_commands(groups, {}, self.root / 'target/close'))
        self.assertEqual(commands[0], ['cargo', 'check', '--offline', '--locked', '-p', 'quiet'])
        run, fuzzy = commands[1:]
        self.assertEqual(fuzzy[4:], run[4:])
        self.assertEqual((run[3], fuzzy[3], fuzzy[2]), ('default', 'fuzzy', str(self.root / 'target/close/1')))
        self.assertEqual(run[run.index('--no-tests=warn') + 1:run.index('-E')],
                         ['-p', 'fabrig-boundary', '-p', 'leaf', '-p', 'middle', '-p', 'top'])
        expression = run[-1]
        self.assertTrue(expression.startswith('default() & ('))
        self.assertIn('((package(=leaf) | package(=middle)) & ((kind(lib) | kind(proc-macro)) | '
                      '(kind(test) & binary(=suite))))', expression)
        self.assertIn('((package(=top)) & ((kind(bin) & binary(=serve))))', expression)
        self.assertIn('& not (package(=fabrig-boundary) & (', expression)
        self.assertNotIn('quiet', expression)

    def test_boundary_filter_keeps_candidate_checks_and_the_profile(self):
        self.add_repository_step()
        groups = self.plan('skein/leaf/src/lib.rs')
        flag, expression = PLAN.workspace_filter(['fabrig-boundary', 'leaf'])
        self.assertEqual(flag, '-E')
        self.assertEqual(expression, 'default() & not (package(=fabrig-boundary) & '
                         '((binary(=repository) & (test(=client_layouts::client_versions_are_frozen) | '
                         'test(=formats::released_format_fixtures_are_frozen) | '
                         'test(=host_tools::host_tool_contract_history_is_kept)))))')
        self.assertEqual(PLAN.workspace_filter(['leaf']), [])
        command = PLAN.rust_test_command(groups, self.root / 'target/close', 'default', 'one-process')
        self.assertTrue(command[-1].startswith('default() & '))
        self.assertIn('((package(=fabrig-boundary)) & ((kind(test) & binary(=repository))))', command[-1])
        self.assertIn(expression.removeprefix('default() & '), command[-1])

    def test_nested_test_helper_stays_with_its_owner(self):
        self.assertEqual(list(self.plan('skein/leaf/tests/shared/input.rs').values()), [['leaf']])

    def test_unknown_root_file_and_later_tier_do_not_build(self):
        self.assertEqual(self.plan('tools/pre-pr/pre_pr.py', 'skein/top/tests/live.rs'), {})

    def test_changed_dependency_also_widens_a_changed_test_owner(self):
        self.assertEqual(self.plan('skein/leaf/src/lib.rs', 'skein/middle/tests/suite.rs'),
                         {(('--lib',), ('--test', 'suite')): ['leaf', 'middle']})

    def test_changed_product_crate_without_test_targets_still_compiles(self):
        self.packages['top']['targets'] = []
        self.assertEqual(list(PLAN.rust_commands(self.plan('skein/top/src/lib.rs'), {}, None)),
                         [['cargo', 'check', '--offline', '--locked', '-p', 'top']])

    def close_plan(self, *paths):
        groups, _ = close_plan(self.root, paths, self.packages, {})
        return groups

    def test_owned_change_adds_the_step_without_its_dependents(self):
        self.add_repository_step()
        self.add_package('consumer', 'skein/consumer', ('fabrig-boundary',))
        self.assertEqual(self.plan('skein/leaf/src/lib.rs'), {
            (('--lib',), ('--test', 'suite')): ['leaf', 'middle'],
            (('--test', 'repository'),): ['fabrig-boundary'],
        })

    def declare_readers(self, text):
        path = self.root / '.config/gate/read-by-tests.txt'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def test_unowned_code_adds_no_step_or_package(self):
        self.add_repository_step()
        self.assertEqual(self.close_plan('tools/x.py', '.config/x.toml'), {})
        self.declare_readers('docs/readerless.md\n')
        self.assertEqual(self.close_plan('docs/readerless.md'), {})

    def test_unowned_path_selects_only_its_declared_target_and_the_step(self):
        self.add_repository_step()
        self.add_package('pkg', 'skein/pkg', tests=('pins', 'other'))
        self.add_package('consumer', 'skein/consumer', ('pkg',))
        for reader, flags in [('pkg::pins', ('--test', 'pins')), ('pkg', ('--lib',))]:
            with self.subTest(reader=reader):
                self.declare_readers(f'  owned.md\t{reader}  # a reader outside its package\n')
                self.assertEqual(self.close_plan('owned.md'), {
                    (flags,): ['pkg'],
                    (('--test', 'repository'),): ['fabrig-boundary'],
                })

    def test_owned_path_combines_owners_dependents_and_all_matching_readers(self):
        self.add_repository_step()
        self.add_package('other', 'skein/other')
        path = 'skein/leaf/docs/input.md'
        self.declare_readers(f'{path} top::suite middle::suite\nskein/leaf/docs/* other top::suite\n')
        self.assertEqual(self.close_plan(path), {
            (('--lib',), ('--test', 'live'), ('--test', 'suite')): ['leaf', 'middle'],
            (('--test', 'suite'),): ['top'],
            (('--lib',),): ['other'],
            (('--test', 'repository'),): ['fabrig-boundary'],
        })

    def test_path_readers_skip_later_tier_targets(self):
        self.add_repository_step()
        tiers = self.root / 'tools/tiers'
        tiers.mkdir(parents=True)
        (tiers / 'layers.toml').write_text('[skein]\n"leaf::live" = "real-loop"\n"top::live" = "end-to-end"\n')
        self.declare_readers('owned.md leaf::live top::live\n')
        self.assertEqual(self.close_plan('owned.md'), {(('--test', 'repository'),): ['fabrig-boundary']})

    def test_matching_unknown_path_readers_are_refused_with_their_line(self):
        self.packages['top']['targets'][0]['test'] = False
        self.packages['top']['targets'][1]['test'] = False
        for reader in ('missing', 'leaf::missing', 'top', 'top::suite'):
            with self.subTest(reader=reader):
                self.declare_readers(f'# declarations\n\nother.md leaf::suite\n  owned.md leaf {reader} # stale\n')
                self.assertEqual(self.close_plan('other.md'), {(('--test', 'suite'),): ['leaf']})
                for paths in [('owned.md',), ('owned.md', '.cargo/config.toml')]:
                    with self.assertRaises(PRE.CheckFindings) as caught:
                        self.close_plan(*paths)
                    errors = caught.exception.errors
                    self.assertEqual(PRE.outcome(PRE.failure_groups(errors)), 'refused')
                    self.assertEqual(errors[0]['log'],
                                     f'pre-pr: .config/gate/read-by-tests.txt:4: {reader} names no test binary\n')

    def test_workspace_wide_input_selects_every_package(self):
        self.add_repository_step()
        self.assertEqual(self.close_plan('.cargo/config.toml'), {
            (('--lib',), ('--test', 'live'), ('--test', 'suite')): ['leaf', 'middle', 'top'],
            (('--lib',), ('--test', 'outward'), ('--test', 'repository')): ['fabrig-boundary'],
        })

    def test_workspace_wide_paths(self):
        for path in ('Cargo.lock', 'Cargo.toml', 'rust-toolchain.toml', '.cargo/config.toml', '.config/nextest.toml'):
            self.assertTrue(PRE.workspace_wide(path), path)
        self.assertFalse(PRE.workspace_wide('skein/mid/Cargo.toml'))

    def test_boundary_test_change_adds_the_step_to_the_changed_target(self):
        self.add_repository_step()
        self.assertEqual(self.plan('tests/boundary/tests/outward.rs'), {
            (('--test', 'outward'), ('--test', 'repository')): ['fabrig-boundary'],
        })

    def test_boundary_library_change_keeps_the_whole_package(self):
        self.add_repository_step()
        self.assertEqual(self.plan('tests/boundary/src/lib.rs'), {
            (('--lib',), ('--test', 'outward'), ('--test', 'repository')): ['fabrig-boundary'],
        })

    def test_declared_reference_selects_its_owner_and_direct_dependents(self):
        self.add_repository_step()
        self.add_package('a', 't/crates/a', tests=('suite',))
        self.add_package('dependent', 't/crates/dependent', ('a',), tests=('suite',))
        path = 't/crates/a/reference/a-args.md'
        declarations = self.root / '.config/gate/read-by-tests.txt'
        declarations.parent.mkdir(parents=True)
        declarations.touch()
        self.assertEqual(self.close_plan(path), {})
        declarations.write_text('*/crates/*/reference/*-args.md\n*/crates/*/reference/*-env.md\n'
                                '*/testing/*/reference/*-env.md\n')
        self.assertEqual(self.close_plan(path), {
            (('--lib',), ('--test', 'suite')): ['a', 'dependent'],
            (('--test', 'repository'),): ['fabrig-boundary'],
        })

    def test_helper_builds_once_before_suites(self):
        groups = self.plan('skein/leaf/src/lib.rs')
        helper = [{'package': 'fixture', 'bin': 'serve'}]
        commands = list(PLAN.rust_commands(groups, {'leaf': helper, 'middle': helper}, self.root / 'target/close'))
        self.assertEqual(commands[0], ['cargo', 'build', '--offline', '--locked', '-p', 'fixture', '--bin', 'serve'])
        self.assertEqual(len(commands), 3)


class Harness(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {**os.environ, 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull}
        self.packages = {}
        self.enterContext(mock.patch.object(subprocess, 'Popen', side_effect=self.git_only))
        self.log = self.enterContext(redirect_stdout(io.StringIO()))
        self.git('init', '-q')

    def git_only(self, args, **kwargs):
        self.assertEqual(args[0], 'git')
        return POPEN(args, **kwargs)

    def git(self, *args):
        subprocess.run(['git', *args], cwd=self.root, env=self.env, check=True, capture_output=True)

    def source(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        return str(file)

    def package(self, name, directory, source, *, enabled=True, kind='lib'):
        manifest = self.source(f'{directory}/Cargo.toml', f'[package]\nname = "{name}"\n')
        entry = 'src/main.rs' if kind == 'bin' else 'src/lib.rs'
        file = self.source(f'{directory}/{entry}', source)
        targets = [dict(kind=[kind], test=enabled, src_path=file)]
        self.packages[name] = dict(id=name, name=name, manifest_path=manifest, targets=targets)
        return targets

    def test_scoped_manifest_and_source_changes_judge_both_harness_settings(self):
        self.package('empty', 'apps/empty', '/// The `#[test]` attribute.\n')
        self.package('hidden', 'apps/[hidden]', '#[test]\nfn hidden() {}\n', enabled=False)
        self.package('unrelated', 'apps/unrelated', '')
        self.git('add', '.')
        paths = ['apps/empty/Cargo.toml', 'apps/[hidden]/src/deleted.rs', 'apps/unrelated/tests/suite.rs']
        code, errors = PRE.timed('harness', lambda: PRE.harness(self.root, self.env, self.packages, paths))
        self.assertEqual(code, 1)
        self.assertEqual([error['name'] for error in errors], [
            'empty builds a unit-test program with no tests: add test = false to its [lib]',
            "hidden's unit tests never run: its [lib] says test = false",
        ])
        self.assertRegex(self.log.getvalue(), r'pre-pr: harness: failed, \d+\.\d{3} s\n$')

    def test_a_library_kept_off_by_name_passes_with_its_tests(self):
        self.package('skein-playground-world', 'skein/tests/playground', '#[cfg(test)]\nmod tests {}\n', enabled=False)
        self.git('add', '.')
        self.assertEqual(PRE.harness(self.root, self.env, self.packages, None), (0, []))

    def test_full_scan_accepts_markers_and_excludes_separate_targets(self):
        self.package('plain', 'plain', '#[test]\nfn case() {}\n')
        self.package('tokio', 'tokio', '    #[tokio::test(flavor = "current_thread")]\n', kind='rlib')
        self.package('conditional', 'conditional', '#! [cfg ( test )]\n')
        targets = self.package('off', 'off', '', enabled=False)
        suite = self.source('off/src/suite.rs', '#[test]\n')
        targets.append(dict(kind=['test'], test=True, src_path=suite))
        self.source('off/src/bin/tool/helpers.rs', '#[test]\n')
        self.source('off/tests/standalone.rs', '#[test]\n')
        self.package('binary', 'binary', '', kind='bin')
        self.git('add', '.')
        self.assertEqual(PRE.harness(self.root, self.env, self.packages), (0, []))

    def test_a_change_scans_the_rest_of_its_library(self):
        self.package('leaf', 'leaf', '', enabled=False)
        self.source('leaf/src/nested/cases.rs', '#[cfg(test)]\n')
        self.git('add', '.')
        code, errors = PRE.harness(self.root, self.env, self.packages, ['leaf/src/lib.rs'])
        self.assertEqual(code, 1)
        self.assertIn("leaf's unit tests never run", errors[0]['name'])

    def test_git_failure_breaks_the_check(self):
        self.package('leaf', 'leaf', '')
        response = subprocess.CompletedProcess([], 128, b'', b'fatal: cannot read index\n')
        with mock.patch.object(PRE, 'git', return_value=response):
            code, errors = PRE.harness(self.root, self.env, self.packages)
        self.assertEqual(code, 2)
        self.assertEqual(errors[0]['broke'], 'fatal: cannot read index')

    def test_delivery_shares_package_metadata_with_formatting(self):
        self.package('leaf', 'leaf', '', enabled=False)
        self.git('add', '.')
        data = dict(packages=list(self.packages.values()), workspace_members=list(self.packages))
        errors = []
        with mock.patch.object(PRE, 'metadata', return_value=data) as metadata, \
             mock.patch.object(PRE, 'run', return_value=(0, '')), \
             mock.patch.object(PRE, 'citations', return_value=(0, [])), \
             mock.patch.object(PRE, 'outward', return_value=(0, [])):
            PRE.workspace_checks(self.root, ['leaf/Cargo.toml'], 'tree', self.env, errors, {})
        metadata.assert_called_once_with(self.root, self.env)
        self.assertEqual(errors, [])
        self.assertRegex(self.log.getvalue(), r'pre-pr: harness: passed, \d+\.\d{3} s\n$')


class Delivery(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = {}
        self.errors = []
        self.outcomes = {}
        self.log = io.StringIO()
        self.enterContext(redirect_stdout(self.log))

    def receipt(self, name='goal-close-pre-pr.json'):
        return json.loads((self.root / 'target/temper' / name).read_text())

    def test_modes_share_the_tree_only_checker(self):
        with mock.patch.object(PRE, 'check', return_value=0) as check:
            for args, mode, commits in [([], 'delivery', ()), (['--close'], 'close', []),
                                        (['--close', 'a' * 40], 'close', ['a' * 40])]:
                with self.subTest(args=args):
                    self.assertEqual(PRE.main(args), 0)
                    self.assertEqual(check.call_args.args, (mode, commits))

    def test_removed_modes_are_rejected_before_checking(self):
        with mock.patch.object(PRE, 'check') as check:
            for args in (['--goal'], ['--goal', 'head', 'dest'], ['--child'], ['--child', 'dest']):
                with self.subTest(args=args):
                    with self.assertRaisesRegex(ValueError, r'^expected no arguments or --close \[DESTINATION\]$'):
                        PRE.main(args)
                    check.assert_not_called()

    def test_checker_changes_run_only_python_and_write_local_receipt(self):
        with mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
             mock.patch.object(PRE, 'outward', return_value=(0, [])) as outward:
            selected = PRE.workspace_checks(self.root, ['tools/pre-pr/pre_pr.py'], 'tree',
                                            self.env, self.errors, self.outcomes)
        self.assertEqual([call.args[0][3] for call in run.call_args_list],
                         ['tools/pre-pr/test_pre_pr.py', 'tools/citations/citations.py'])
        outward.assert_called_once_with(self.root, self.env, ['tools/pre-pr/pre_pr.py'])
        self.assertTrue(all(call.args[1] == self.root for call in run.call_args_list))
        self.assertEqual(selected, [])
        self.assertEqual(self.errors, [])
        self.assertEqual(PRE.finish('tree', 'base', [], self.root, {}, 'delivery', (), None), 0)
        receipt = json.loads((self.root / 'target/temper/pre-pr-light-failures.json').read_text())
        self.assertEqual((receipt['scope'], receipt['tree'], receipt['verdict']), ('light', 'tree', 'passed'))

    def test_a_helper_that_cannot_start_or_is_killed_breaks(self):
        process = mock.MagicMock(stdout=io.BytesIO(b''))
        process.wait.return_value = -9
        for unable, detail in [(True, 'python3 is missing'), (False, 'Python tests: killed by signal 9')]:
            options = {'side_effect': FileNotFoundError(detail)} if unable else {'return_value': process}
            with self.subTest(unable=unable), mock.patch.object(subprocess, 'Popen', **options), \
                 mock.patch.object(PRE, 'citations', return_value=(0, [])), \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])), redirect_stderr(io.StringIO()) as err:
                errors = []
                PRE.workspace_checks(self.root, ['.temper/hooks/deliver'], 'tree', {}, errors, {})
                self.assertEqual(PRE.finish('tree', 'base', errors, self.root, {}, 'delivery', (), None), 1)
            receipt = self.receipt('pre-pr-light-failures.json')
            self.assertEqual(receipt['verdict'], 'broke')
            self.assertEqual(receipt['failures'], [{'class': 'broke', 'name': 'check Python tests', 'key': None,
                                                   'detail': detail}])
            self.assertTrue(err.getvalue().endswith(f'smith-check: not judged\npre-pr: broke: {detail}\n'))

    def test_candidate_tool_diagnostics_refuse(self):
        steps = iter([(b'flavor: count 9, baseline 8\n', 1), (b'broken citation\n', 1), (b'outward path\n', 1)])

        def tool(args, root, env, output=None, stdout=False):
            raw, status = next(steps)
            if output:
                log = PRE.Tail()
                output(raw, log)
            return status, raw.decode()

        with mock.patch.object(PRE, 'run', side_effect=tool), \
             redirect_stderr(io.TextIOWrapper(io.BytesIO())), redirect_stdout(io.TextIOWrapper(io.BytesIO())):
            for run, expected in [
                (lambda: PRE.baselines('skein', self.root, {}), 'old-forms skein flavor'),
                (lambda: PRE.citations('tree', self.root, {}), 'citations'),
                (lambda: PRE.outward(self.root, {}), 'test fabrig-boundary::repository outward::no_file_names_the_lab'),
            ]:
                with self.subTest(expected=expected):
                    _, errors = run()
                    self.assertEqual([error['name'] for error in errors], [expected])
                    self.assertEqual(PRE.outcome(PRE.failure_groups(errors)), 'refused')

    def test_citations_checks_the_tree_without_a_base(self):
        for completed_goal, base_id in ((False, 'base'), (True, 'base'), (False, None)):
            with self.subTest(completed_goal=completed_goal, base_id=base_id), \
                 mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])):
                PRE.workspace_checks(self.root, ['skein/docs/design/c.md'], 'tree', self.env, [], {},
                                     completed_goal=completed_goal, base_id=base_id)
                run.assert_called_once_with(['python3', '-I', '-B', 'tools/citations/citations.py',
                                             '--all', '--head', 'tree'], self.root,
                                            dict(self.env, GIT_ALLOW_PROTOCOL=''), stdout=True)

    def test_rustfmt_reports_a_relative_location_and_a_repair(self):
        def run(args, root, env, output):
            self.assertEqual(args, ['cargo', 'fmt', '--all', '--', '--check'])
            with redirect_stdout(io.TextIOWrapper(io.BytesIO())):
                log = PRE.Tail()
                output(f'Diff in {root}/src/lib.rs:17:\n'.encode(), log)
                output(b'+ ' + b'x' * 4096 + b'\n', log)
            return 1, log.text()
        with mock.patch.object(PRE, 'run', side_effect=run):
            errors = PRE.format_workspace(self.root, {})
        self.assertEqual(errors[0]['log'], 'src/lib.rs:17: run cargo fmt --all\n')
        self.assertEqual(PRE.outcome(PRE.failure_groups(errors)), 'refused')

    def test_failed_checker_refuses_and_publishes_reason(self):
        with mock.patch.object(PRE, 'run', side_effect=[(1, 'fixture failed'), (0, '')]), \
             mock.patch.object(PRE, 'outward', return_value=(0, [])) as outward:
            PRE.workspace_checks(self.root, ['.temper/hooks/deliver'], 'tree', {}, self.errors, {})
        self.assertEqual(PRE.finish('tree', None, self.errors, self.root, {}, 'delivery', (), None), 1)
        self.assertIn('fixture failed', self.log.getvalue())

    def test_current_budget_tables_and_empty_overlay_are_checked(self):
        from shutil import copyfile
        tiers = self.root / 'tools/tiers'
        tiers.mkdir(parents=True)
        for name in ('cpu.py', 'layers.toml', 'budgets.toml'):
            copyfile(HERE.parent / 'tiers' / name, tiers / name)
        self.assertEqual(PRE.budget_table(self.root), [])
        (tiers / 'budgets.toml').write_text('[gate.unknown]\n')
        error, = PRE.budget_table(self.root)
        self.assertEqual(error['name'], 'budgets')
        self.assertIn('tools/tiers/budgets.toml', error['log'])
        self.assertEqual(error['log'].splitlines()[-1], module(tiers / 'cpu.py').REPAIR_LINE)
        overlay = self.root / PRE.JOURNEY_ROOTS[0] / 'overlay.css'
        overlay.parent.mkdir(parents=True)
        overlay.touch()
        self.assertEqual(PRE.journeys(self.root, [], 'HEAD'), [])
        overlay.write_text('nonempty')
        self.assertIn('overlay.css must be empty', PRE.journeys(self.root, [], 'HEAD')[0]['log'])

    def test_written_journey_paths(self):
        web, tui = PRE.JOURNEY_ROOTS
        cases = [
            (f'{web}/chat-draft/03.html', True),
            (f'{tui}/design-session/12.txt', True),
            (f'{web}/a/100.html', True),
            (f'{web}/project-landing/recording', True),
            (f'{web}/skein-ui.css', True),
            (f'{web}/journey.js', True),
            (f'{web}/theme.css', True),
            (f'{web}/tui-journey.js', True),
            (f'{tui}/skein-ui.css', True),
            (f'{tui}/journey.js', True),
            (f'{tui}/theme.css', True),
            (f'{tui}/tui-journey.js', True),
            (f'{web}/looks.html', True),
            (f'{tui}/looks.html', True),
            (f'{web}/chat-draft/looks.html', False),
            ('temper/docs/design/client/web/looks.html', False),
            (f'{web}/chat-draft/3.html', False),
            (f'{web}/chat-draft/walk', False),
            (f'{web}/chat-draft/README.md', False),
            (f'{web}/chat-draft/scripts.json', False),
            (f'{web}/overlay.css', False),
            (f'{web}/README.md', False),
            (f'{web}/03.html', False),
            (f'{web}/a/b/03.html', False),
            ('temper/docs/design/client/web/03.html', False),
            ('skein/journeys/a/03.html', False),
        ]
        for path, written in cases:
            with self.subTest(path=path):
                self.assertEqual(PRE.written_journey_file(path), written)

    def journey_failure(self, paths, base='HEAD'):
        errors = PRE.journeys(self.root, paths, base)
        self.assertEqual(len(errors), 1)
        self.assertEqual(errors[0]['name'], 'journeys')
        return errors[0]

    def test_mixed_paths_name_both_kinds_and_base_repair(self):
        web, tui = PRE.JOURNEY_ROOTS
        paths = [f'{web}/chat-draft/03.html', f'{tui}/theme.css', 'skein/a.rs']
        base = 'b' * 40
        error = self.journey_failure(paths, base)
        self.assertFalse(PRE.settled(error))
        for path in paths:
            self.assertIn(path, error['log'])
        self.assertEqual(error['log'].splitlines()[-1],
                         "a journey's recording, pages and the files beside them are written on main by "
                         f"the journeys' writer alone (AGENTS.md, 3): restore them with git checkout {base} -- PATH..., "
                         'and compare pages by cargo run -p temper-client-walk -- print --out DIR in your own tree')

    def test_deleted_recording_counts_as_written(self):
        recording = f'{PRE.JOURNEY_ROOTS[0]}/x/recording'
        error = self.journey_failure([recording, 'skein/a.rs'])
        self.assertIn(recording, error['log'])

    def test_mixture_names_only_first_twenty_written_paths(self):
        paths = [f'{PRE.JOURNEY_ROOTS[0]}/x/{number:02}.html' for number in range(25)]
        error = self.journey_failure(['skein/a.rs', *reversed(paths)])
        lines = error['log'].splitlines()
        self.assertEqual(lines[1:22], [*paths[:20], '… and 5 more written files'])
        for path in paths[20:]:
            self.assertNotIn(path, error['log'])

    def test_written_paths_alone_pass(self):
        web, tui = PRE.JOURNEY_ROOTS
        paths = [f'{web}/chat-draft/03.html', f'{web}/x/recording', f'{tui}/theme.css']
        self.assertEqual(PRE.journeys(self.root, paths, 'HEAD'), [])

    def test_looks_html_passes_alone_or_with_pages(self):
        for prefix in PRE.JOURNEY_ROOTS:
            looks = f'{prefix}/looks.html'
            for paths in ([looks], [looks, f'{prefix}/chat-draft/03.html']):
                with self.subTest(paths=paths):
                    self.assertEqual(PRE.journeys(self.root, paths, 'HEAD'), [])

    def test_looks_html_with_a_source_is_refused(self):
        for prefix in PRE.JOURNEY_ROOTS:
            looks = f'{prefix}/looks.html'
            for source in (f'{prefix}/chat-draft/README.md', 'tools/x.py'):
                with self.subTest(looks=looks, source=source):
                    error = self.journey_failure([looks, source])
                    self.assertEqual(error['log'].splitlines()[:3],
                                     ['written files:', looks, f'other path: {source}'])

    def retired_paths(self, prefix):
        return [f'{prefix}/old/{name}' for name in ('01.html', 'README.md', 'scripts.json', 'walk')]

    def test_whole_journey_deletion_passes_with_only_written_paths(self):
        for prefix in PRE.JOURNEY_ROOTS:
            for extra in ([], [f'{prefix}/new/01.html'], [f'{prefix}/looks.html']):
                with self.subTest(prefix=prefix, extra=extra):
                    paths = self.retired_paths(prefix) + extra
                    self.assertEqual(PRE.journeys(self.root, paths, 'HEAD'), [])

    def test_whole_journey_deletion_with_a_source_is_a_mixture(self):
        for prefix in PRE.JOURNEY_ROOTS:
            with self.subTest(prefix=prefix):
                paths = self.retired_paths(prefix)
                error = self.journey_failure([*paths, 'skein/a.rs'])
                self.assertEqual(error['log'].splitlines()[:-1],
                                 ['written files:', *paths, 'other path: skein/a.rs'])

    def close_journeys(self, paths):
        (self.root / '.git').mkdir(exist_ok=True)
        with mock.patch.object(Path, 'cwd', return_value=self.root), \
             mock.patch.multiple(PRE, git=mock.Mock(return_value=subprocess.CompletedProcess([], 1)),
                                 checked_git=mock.Mock(return_value=b'tree'),
                                 snapshot=mock.Mock(return_value='tree'),
                                 close_counts=mock.Mock(return_value=(None, None)),
                                 scope_base=mock.Mock(return_value=('b' * 40, 'base', None)),
                                 changed_paths=mock.Mock(return_value=paths),
                                 workspace_checks=mock.Mock(return_value=[])), \
             redirect_stdout(io.StringIO()) as output, redirect_stderr(io.StringIO()):
            status = PRE.main(['--close'])
        return status, output.getvalue()

    def test_close_ignores_delivery_path_rules(self):
        web, tui = PRE.JOURNEY_ROOTS
        for prefix in (web, tui):
            overlay = self.root / prefix / 'overlay.css'
            overlay.parent.mkdir(parents=True)
            overlay.touch()
        page = f'{web}/j/01.html'
        (self.root / page).parent.mkdir()
        (self.root / page).touch()
        for paths in (self.retired_paths(web), [page], [f'{web}/j/walk']):
            with self.subTest(paths=paths):
                status, output = self.close_journeys([*paths, 'temper/crates/x/src/lib.rs'])
                self.assertEqual(status, 0, output)
                self.assertIn('pre-pr: journeys: passed,', output)
                self.assertEqual(self.receipt()['failures'], [])

    def test_deleted_walk_with_written_files_still_present_is_refused(self):
        for prefix in PRE.JOURNEY_ROOTS:
            walk = f'{prefix}/old/walk'
            for name in ('01.html', 'recording'):
                written = self.root / prefix / 'old' / name
                written.parent.mkdir(parents=True, exist_ok=True)
                written.touch()
                for extra in ([], ['skein/a.rs']):
                    with self.subTest(prefix=prefix, name=name, extra=extra):
                        error = self.journey_failure([walk, *extra])
                        lines = error['log'].splitlines()
                        self.assertEqual(lines[:-1], [f"{walk} deleted while its pages stay: "
                                                      "delete the journey's directory whole, or keep its walk"])
                        self.assertIn('git checkout HEAD -- PATH...', lines[-1])
                        self.assertTrue(lines[-1].endswith('cargo run -p temper-client-walk -- print --out DIR '
                                                           'in your own tree'))
                written.unlink()

    def test_journey_deletion_that_leaves_a_source_is_not_whole(self):
        for prefix in PRE.JOURNEY_ROOTS:
            with self.subTest(prefix=prefix):
                directory = f'{prefix}/old'
                (self.root / directory).mkdir(parents=True)
                (self.root / directory / 'README.md').touch()
                walk, page = f'{directory}/walk', f'{directory}/01.html'
                error = self.journey_failure([walk, page])
                self.assertEqual(error['log'].splitlines()[:-1], ['written files:', page, f'other path: {walk}'])

    def test_no_written_paths_pass(self):
        for prefix in PRE.JOURNEY_ROOTS:
            with self.subTest(prefix=prefix):
                walk = f'{prefix}/chat-draft/walk'
                (self.root / walk).parent.mkdir(parents=True)
                (self.root / walk).write_text('walk 2\n')
                paths = ['skein/a.rs', walk, f'{prefix}/README.md']
                self.assertEqual(PRE.journeys(self.root, paths, 'HEAD'), [])

    def test_nonempty_overlay_refuses_even_without_changed_paths(self):
        for prefix in PRE.JOURNEY_ROOTS:
            with self.subTest(prefix=prefix):
                overlay = self.root / prefix / 'overlay.css'
                overlay.parent.mkdir(parents=True)
                overlay.write_text(' ')
                error = self.journey_failure([])
                self.assertIn(f'{prefix}/overlay.css must be empty', error['log'])
                overlay.unlink()

    def test_close_reports_only_the_nonempty_overlay(self):
        for prefix in PRE.JOURNEY_ROOTS:
            with self.subTest(prefix=prefix):
                journey = f'{prefix}/j'
                page = self.root / journey / '01.html'
                page.parent.mkdir(parents=True)
                page.touch()
                overlay = page.parent.parent / 'overlay.css'
                overlay.write_text(' ')
                status, output = self.close_journeys([f'{journey}/01.html', f'{journey}/walk', 'skein/a.rs'])
                overlay.unlink()
                self.assertEqual(status, 1, output)
                self.assertIn('pre-pr: journeys: failed,', output)
                failure, = self.receipt()['failures']
                self.assertEqual(failure['name'], 'journeys')
                lines = output.split('\njourneys\n', 1)[1].splitlines()
                self.assertEqual(lines[:-1], [f'{prefix}/overlay.css must be empty'])
                self.assertTrue(lines[-1].startswith("a journey's recording, pages and the files beside them"))

    def test_mixture_and_overlays_give_one_failure(self):
        overlays = [self.root / prefix / 'overlay.css' for prefix in PRE.JOURNEY_ROOTS]
        for overlay in overlays:
            overlay.parent.mkdir(parents=True)
            overlay.write_text(' ')
        paths = [f'{PRE.JOURNEY_ROOTS[0]}/chat-draft/03.html', 'skein/a.rs']
        error = self.journey_failure(paths)
        for path in paths + [str(overlay.relative_to(self.root)) for overlay in overlays]:
            self.assertIn(path, error['log'])

    def test_journeys_run_last_even_after_an_earlier_failure(self):
        def workspace(root, paths, tree, env, errors, outcomes, **options):
            print('workspace checks finished')
            if failed:
                errors.append(PRE.failure('format', 'an earlier failure'))
            return []

        for args in ([], ['--close']):
            for failed in (False, True):
                with self.subTest(args=args, failed=failed), contextlib.ExitStack() as stack:
                    out = stack.enter_context(redirect_stdout(io.StringIO()))
                    stack.enter_context(redirect_stderr(io.StringIO()))
                    # This fixture has no goal head and checks the standalone exit status.
                    stack.enter_context(mock.patch.dict(os.environ, self.env, clear=True))
                    stack.enter_context(mock.patch.object(Path, 'cwd', return_value=self.root))
                    stack.enter_context(mock.patch.object(PRE, 'checked_git', return_value=b''))
                    stack.enter_context(mock.patch.object(PRE, 'snapshot', side_effect=['first', 'first']))
                    stack.enter_context(mock.patch.object(PRE, 'scope_base', return_value=('b' * 40, 'base', None)))
                    stack.enter_context(mock.patch.object(PRE, 'changed_paths', return_value=[]))
                    stack.enter_context(mock.patch.object(PRE, 'workspace_checks', side_effect=workspace))
                    errors = [PRE.failure('journeys', 'mixture')] if failed else []
                    stack.enter_context(mock.patch.object(PRE, 'journeys', return_value=errors))
                    self.assertEqual(PRE.main(args), int(failed))
                    log = out.getvalue()
                    result = 'failed' if failed else 'passed'
                    self.assertRegex(log, rf'workspace checks finished\npre-pr: journeys …\n'
                                          rf'pre-pr: journeys: {result}, \d+\.\d{{3}} s\n')

    def test_a_checker_exception_breaks_with_a_bounded_stderr_reason(self):
        first_line = 'Cannot check: ' + 'é' * 350
        for exception in (ValueError, OSError):
            with self.subTest(exception=exception), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.object(PRE, 'checked_git', return_value=b''), \
                 mock.patch.object(PRE, 'snapshot', return_value='tree'), \
                 mock.patch.object(PRE, 'scope_base', return_value=('base', 'pin', None)), \
                 mock.patch.object(PRE, 'changed_paths', return_value=[]), \
                 mock.patch.object(PRE, 'workspace_checks', side_effect=exception(first_line + '\nsecond line')), \
                 redirect_stderr(io.StringIO()) as err:
                self.log.truncate(0)
                self.log.seek(0)
                self.assertEqual(PRE.main([]), 1)
            receipt = self.receipt('pre-pr-light-failures.json')
            self.assertEqual(receipt['verdict'], 'broke')
            self.assertEqual(receipt['counts'], {'new': 0, 'flake': 0, 'inherited': 0, 'broke': 1})
            self.assertEqual(receipt['failures'], [{'class': 'broke', 'name': 'check workspace checks', 'key': None,
                                                   'detail': first_line}])
            summary = self.log.getvalue().split('pre-pr: broke', 1)[1].splitlines()
            self.assertTrue(summary[0].startswith(' (delivery, base base, pin)'))
            self.assertEqual(summary[1], 'failures: 0 new, 0 flakes, 0 inherited, 1 broke; '
                             'every key in target/temper/pre-pr-light-failures.json')
            marker, reason = err.getvalue().splitlines(keepends=True)[-2:]
            self.assertEqual(marker, 'smith-check: not judged\n')
            last = reason.encode()
            self.assertEqual(last, ('pre-pr: broke: ' + first_line).encode()[:127].decode(errors='ignore').encode() + b'\n')
            self.assertLessEqual(len(last), 128)

    def test_snapshot_changed_during_checks_breaks(self):
        for final, expected, verdict in [('first', 0, 'passed'), ('other', 1, 'broke')]:
            with self.subTest(final=final), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.object(PRE, 'checked_git', return_value=b''), \
                 mock.patch.object(PRE, 'snapshot', side_effect=['first', final]), \
                 mock.patch.object(PRE, 'scope_base', return_value=('b' * 40, 'refs/temper/landing', None)), \
                 mock.patch.object(PRE, 'changed_paths', return_value=[]), \
                 mock.patch.object(PRE, 'workspace_checks', return_value=[]), redirect_stderr(io.StringIO()):
                self.assertEqual(PRE.main([]), expected)
            self.assertEqual(self.receipt('pre-pr-light-failures.json')['verdict'], verdict)

    def test_no_tree_leaves_the_previous_receipt_and_reports_not_judged(self):
        receipt = self.root / 'target/temper/pre-pr-light-failures.json'
        receipt.parent.mkdir(parents=True)
        receipt.write_bytes(b'previous receipt')
        with mock.patch.object(Path, 'cwd', return_value=self.root), \
             mock.patch.object(PRE, 'checked_git', return_value=b''), \
             mock.patch.object(PRE, 'snapshot', side_effect=OSError('snapshot unavailable')), \
             redirect_stderr(io.StringIO()) as err:
            self.assertEqual(PRE.main([]), 1)
        self.assertEqual(err.getvalue(), 'smith-check: not judged\npre-pr: broke: snapshot unavailable\n')
        self.assertEqual(receipt.read_bytes(), b'previous receipt')

    def test_top_level_exception_reports_not_judged(self):
        script = str(HERE / 'pre_pr.py')
        with mock.patch.object(sys, 'argv', [script]), \
             mock.patch.object(Path, 'cwd', side_effect=OSError('no current directory')), \
             redirect_stderr(io.StringIO()) as err, self.assertRaises(SystemExit) as ended:
            runpy.run_path(script, run_name='__main__')
        self.assertEqual(ended.exception.code, 1)
        self.assertEqual(err.getvalue(), 'smith-check: not judged\npre-pr: broke: no current directory\n')

    def test_no_checkout_breaks_and_checks_nothing(self):
        with mock.patch.object(Path, 'cwd', return_value=self.root), \
             mock.patch.object(PRE, 'checked_git', return_value=b''), \
             mock.patch.object(PRE, 'snapshot', return_value='tree'), \
             mock.patch.object(PRE, 'workspace_checks') as checks, \
             mock.patch.object(PRE, 'journeys') as journeys, redirect_stderr(io.StringIO()) as err:
            self.assertEqual(PRE.main([]), 1)
        checks.assert_not_called()
        journeys.assert_not_called()
        self.assertEqual(self.receipt('pre-pr-light-failures.json')['verdict'], 'broke')
        self.assertIn('pre-pr: broke: no base: this is no git checkout', err.getvalue())

    def test_shell_entry_points_forward_to_the_expected_mode(self):
        temper = HERE.parents[1] / '.temper'
        self.assertEqual(os.readlink(temper / 'hooks/finish'), 'deliver')
        for entry, command in [
            ('hooks/deliver', 'tools/pre-pr/pre_pr.py'),
            ('hooks/merge', '"$(dirname "$0")/../../tools/merge/merge.py" "$@"'),
        ]:
            with self.subTest(entry=entry):
                script = temper / entry
                self.assertFalse(script.is_symlink())
                self.assertTrue(script.stat().st_mode & 0o111)
                commands = [line for line in script.read_text().splitlines() if line.startswith('exec ')]
                self.assertEqual(commands, ['exec python3 -I -B ' + command])

    def warm_hook(self, fail_step=0, built_hours_ago=None):
        checkout = self.root / 'base tree'
        script = checkout / '.temper/hooks/warm'
        script.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(HERE.parents[1] / '.temper/hooks/warm', script)
        (checkout / 'tools/tests').mkdir(parents=True, exist_ok=True)
        shutil.copy2(HERE.parents[1] / 'tools/tests/clippy', checkout / 'tools/tests/clippy')
        if built_hours_ago is not None:
            (checkout / 'target').mkdir(exist_ok=True)
            (checkout / 'target/unit').write_text('built\n')
            fresh = checkout / 'target/.warm-fresh'
            fresh.unlink(missing_ok=True)
            if built_hours_ago >= 0:
                fresh.write_text('')
                when = time.time() - built_hours_ago * 3600
                os.utime(fresh, (when, when))
        # The workspace's packages as Cargo describes them: the hook lints those building a cdylib.
        metadata = self.root / 'metadata.json'
        metadata.write_text(json.dumps({'packages': [
            {'name': 'second', 'targets': [{'crate_types': ['cdylib', 'rlib']}]},
            {'name': 'plain', 'targets': [{'crate_types': ['lib']}]},
            {'name': 'first', 'targets': [{'crate_types': ['cdylib']}]},
        ]}))
        bin_dir = self.root / 'bin'
        bin_dir.mkdir(exist_ok=True)
        cargo = bin_dir / 'cargo'
        cargo.write_text('''#!/bin/sh
set -eu
if [ "$1" = metadata ]; then
    exec cat "$METADATA"
fi
printf '%s\\t' "$PWD" "$@" >> "$TRACE"
printf '\\n' >> "$TRACE"
if [ "$(wc -l < "$TRACE")" -eq "$FAIL_STEP" ]; then
    exit 23
fi
''')
        cargo.chmod(0o755)
        trace = self.root / f'cargo-{fail_step}.log'
        trace.unlink(missing_ok=True)
        env = {'PATH': str(bin_dir) + os.pathsep + os.defpath, 'TRACE': str(trace), 'FAIL_STEP': str(fail_step),
               'METADATA': str(metadata)}
        with mock.patch.object(subprocess, 'Popen', POPEN):
            result = subprocess.run([script, 'warm'], cwd=self.root, env=env, capture_output=True, timeout=10)
        calls = [row.removesuffix('\t').split('\t') for row in trace.read_text().splitlines()]
        expected = [[str(checkout.resolve()), *args] for args in [
            ['fetch', '--locked'],
            ['test', '--locked', '--workspace', '--no-run'],
            ['clippy', '--locked', '--keep-going', '--workspace', '--all-targets'],
            ['clippy', '--locked', '--keep-going', '--target', 'wasm32-unknown-unknown', '-p', 'first', '-p', 'second'],
        ]]
        return result, calls, expected

    def test_warm_hook_is_an_executable_regular_file(self):
        script = HERE.parents[1] / '.temper/hooks/warm'
        self.assertTrue(script.is_file() and not script.is_symlink() and script.stat().st_mode & 0o111)

    def test_warm_hook_builds_from_its_own_checkout_in_order(self):
        result, calls, expected = self.warm_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls, expected)

    def test_warm_hook_stops_at_each_failing_cargo_step(self):
        for step in (1, 2):
            with self.subTest(step=step):
                result, calls, expected = self.warm_hook(step)
                self.assertEqual(result.returncode, 23, result.stderr)
                self.assertEqual(calls, expected[:step])
        # tools/tests/clippy runs both its passes, then fails.
        for step in (3, 4):
            with self.subTest(step=step):
                result, calls, expected = self.warm_hook(step)
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertEqual(calls, expected)

    def test_warm_hook_keeps_a_target_built_from_empty_within_20_hours(self):
        result, calls, expected = self.warm_hook(built_hours_ago=19)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls, expected)
        self.assertTrue((self.root / 'base tree/target/unit').is_file())
        # The marker keeps dating the last build from empty, so the next day's landing rebuilds.
        fresh = self.root / 'base tree/target/.warm-fresh'
        self.assertGreater(time.time() - fresh.stat().st_mtime, 18 * 3600)

    def test_warm_hook_builds_target_from_empty_past_20_hours_or_without_its_marker(self):
        for hours in (21, -1):
            with self.subTest(built_hours_ago=hours):
                result, calls, expected = self.warm_hook(built_hours_ago=hours)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(calls, expected)
                self.assertFalse((self.root / 'base tree/target/unit').exists())
                fresh = self.root / 'base tree/target/.warm-fresh'
                self.assertLess(time.time() - fresh.stat().st_mtime, 600)

    def test_warm_hook_marks_target_only_once_every_step_passes(self):
        for step in (1, 2, 3, 4):
            with self.subTest(step=step):
                result, _, _ = self.warm_hook(step, built_hours_ago=-1)
                self.assertNotEqual(result.returncode, 0, result.stderr)
                self.assertFalse((self.root / 'base tree/target/.warm-fresh').exists())
        result, _, _ = self.warm_hook()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.root / 'base tree/target/.warm-fresh').is_file())

    def close_hook(self, failing=(), *, refusal=False, job_exists=True):
        checkout = self.root / 'goal tree'
        if not checkout.exists():
            script = checkout / '.temper/hooks/close'
            script.parent.mkdir(parents=True)
            shutil.copy2(HERE.parents[1] / '.temper/hooks/close', script)
            packages = checkout / '.config/gate/wasm32.txt'
            packages.parent.mkdir(parents=True)
            packages.write_text('# wasm packages\n\n  first # inline comment\n\tsecond extra words\n')
            with mock.patch.object(subprocess, 'Popen', POPEN):
                for args in (['init', '-q'], ['add', '-A'], ['-c', 'user.name=t', '-c', 'user.email=t@t',
                                                             'commit', '-qm', 'goal']):
                    subprocess.run(['git', *args], cwd=checkout, check=True, capture_output=True)
        bin_dir = self.root / 'bin'
        bin_dir.mkdir(exist_ok=True)
        cargo = bin_dir / 'cargo'
        cargo.write_text("""#!/bin/sh
set -eu
printf '%s\\t' "$PWD" "$CARGO_BUILD_WARNINGS" "$CARGO_INCREMENTAL" "$@" >> "$TRACE"
printf '\\n' >> "$TRACE"
case " $FAILING " in *" $(wc -l < "$TRACE" | tr -d ' ') "*) exit 23 ;; esac
""")
        cargo.chmod(0o755)
        label = f"{'-'.join(map(str, failing)) or 'none'}-{refusal}-{job_exists}"
        job = self.root / f'job-{label}'
        if job_exists:
            job.mkdir()
            (job / 'request.json').write_text('{"version":1,"goal":7,"changes":[{"task":9,"landed":true}]}')
        trace = self.root / f'trace-{label}'
        env = {'PATH': str(bin_dir) + os.pathsep + os.environ.get('PATH', os.defpath), 'TEMPER_JOB': str(job),
               'TRACE': str(trace), 'FAILING': ' '.join(map(str, failing)),
               **({'TEMPER_CLOSE_REFUSAL': '3'} if refusal else {})}
        with mock.patch.object(subprocess, 'Popen', POPEN):
            result = subprocess.run([checkout / '.temper/hooks/close', 'close', job / 'request.json'],
                                    cwd=job if job_exists else self.root, env=env, capture_output=True, timeout=10)
            git = [subprocess.run(['git', *args], cwd=checkout, check=True, capture_output=True).stdout
                   for args in (['status', '--porcelain'], ['rev-parse', 'HEAD', 'HEAD^{tree}'])]
        self.assertEqual(git[0], b'')
        calls = [row.removesuffix('\t').split('\t') for row in trace.read_text().splitlines()] if trace.exists() else []
        written = (job / 'result.json').read_bytes() if (job / 'result.json').exists() else None
        head, tree = git[1].decode().split()
        directory = str(checkout.resolve())
        expected = [[directory, 'deny', '0', *args] for args in [
            ['clippy', '--workspace', '--all-targets'],
            ['clippy', '--target', 'wasm32-unknown-unknown', '-p', 'first', '-p', 'second'],
        ]]
        return result, calls, expected, written, (head, tree)

    def test_close_hook_runs_the_gates_two_clippy_passes_and_settles_nothing(self):
        for refusal in (False, True):
            with self.subTest(refusal=refusal):
                result, calls, expected, written, _ = self.close_hook(refusal=refusal)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(calls, expected)
                self.assertEqual(written, b'{"settled":[]}\n')

    def test_close_hook_refuses_each_failed_pass_by_the_gates_name(self):
        for failing, names in [((1,), '"gate.clippy"'), ((2,), '"gate.clippy-wasm32"'),
                               ((1, 2), '"gate.clippy","gate.clippy-wasm32"')]:
            with self.subTest(failing=failing):
                result, calls, expected, written, (head, tree) = self.close_hook(failing, refusal=True)
                self.assertEqual(result.returncode, 3, result.stderr)
                self.assertEqual(calls, expected)
                self.assertEqual(json.loads(written), json.loads(
                    f'{{"refused":{{"head":"{head}","tree":"{tree}","base":null,"counts":null,"failures":[{names}]}}}}'))

    def test_close_hook_fails_a_lint_where_no_refusal_is_asked(self):
        result, calls, expected, written, _ = self.close_hook((1,))
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(calls, expected)
        self.assertEqual(written, b'{"settled":[]}\n')

    def test_close_hook_that_cannot_write_its_result_fails_without_checking(self):
        result, calls, _, _, _ = self.close_hook(job_exists=False)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(calls, [])

    def test_changed_python_module_runs_its_sibling_suite_once(self):
        directory = self.root / 'tools/example'
        directory.mkdir(parents=True)
        (directory / 'test_rules.py').touch()
        with mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
             mock.patch.object(PRE, 'metadata', return_value={'packages': [], 'workspace_members': []}), \
             mock.patch.object(PRE, 'citations', return_value=(0, [])), \
             mock.patch.object(PRE, 'outward', return_value=(0, [])):
            args = (self.root, ['tools/example/rules.py', 'tools/example/test_rules.py'],
                    'tree', {}, self.errors, {})
            PRE.workspace_checks(*args)
            run.assert_not_called()
            PRE.workspace_checks(*args, completed_goal=True)
        self.assertEqual([call.args[0] for call in run.call_args_list],
                         [['python3', '-I', '-B', 'tools/example/test_rules.py']])

    def test_scoped_outward_scan_sends_existing_names_literally(self):
        path = 'new file with a newline\n.py'
        (self.root / path).touch()
        answer = subprocess.CompletedProcess([], 0, b'')
        with mock.patch.object(subprocess, 'run', return_value=answer) as run:
            self.assertEqual(PRE.outward(self.root, {}, [path, 'deleted']), (0, []))
        self.assertEqual(run.call_args.args[0][-1], '--paths0')
        self.assertEqual(run.call_args.kwargs['input'], path.encode())

    def test_changed_rust_files_format_their_packages_and_wide_inputs_the_workspace(self):
        data = {'packages': [{'id': 'leaf', 'name': 'leaf', 'edition': '2021',
                              'manifest_path': str(self.root / 'leaf/Cargo.toml'), 'targets': []},
                             {'id': 'twig', 'name': 'twig', 'edition': '2024',
                              'manifest_path': str(self.root / 'twig/Cargo.toml'), 'targets': []}],
                'workspace_members': ['leaf', 'twig']}
        cases = [(['leaf/src/lib.rs', 'twig/Cargo.toml', 'fixtures/orphan.rs', 'docs/a.md'],
                  [['cargo', 'fmt', '-p', 'leaf', '-p', 'twig', '--', '--check']]),
                 (['fixtures/orphan.rs'], []),
                 (['docs/a.md'], []),
                 (['leaf/rustfmt.toml'], [['cargo', 'fmt', '--all', '--', '--check']]),
                 (['Cargo.toml'], [['cargo', 'fmt', '--all', '--', '--check']])]
        for paths, expected in cases:
            with self.subTest(paths=paths), mock.patch.object(PRE, 'metadata', return_value=data), \
                 mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
                 mock.patch.object(PRE, 'citations', return_value=(0, [])), \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])), \
                 mock.patch.object(PRE, 'baselines', return_value=(0, [])):
                PRE.workspace_checks(self.root, paths, 'tree', {}, self.errors, {})
                self.assertEqual([call.args[0] for call in run.call_args_list if call.args[0][0] == 'cargo'], expected)
        self.assertEqual(self.errors, [])

    def test_a_goal_changing_no_tooling_runs_no_python_suite(self):
        (self.root / 'tools/example').mkdir(parents=True)
        (self.root / 'tools/example/test_rules.py').touch()
        with mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
             mock.patch.object(PRE, 'citations', return_value=(0, [])), \
             mock.patch.object(PRE, 'outward', return_value=(0, [])):
            self.assertEqual(PRE.workspace_checks(self.root, ['docs/guide.md', 'temper/docs/design/a.md'], 'tree',
                                                  {}, self.errors, {}, completed_goal=True), [])
        run.assert_not_called()

    def test_a_path_without_cargo_gains_the_users_cargo_tools(self):
        home = self.root / 'home'
        (home / '.cargo/bin').mkdir(parents=True)
        (home / '.cargo/bin/cargo').touch()
        user = mock.Mock(pw_dir=str(home))
        with mock.patch.object(PRE.pwd, 'getpwuid', return_value=user), \
             mock.patch.object(PRE.shutil, 'which', return_value=None):
            env = {'PATH': '/usr/bin:/bin', 'HOME': '/nonexistent'}
            PRE.with_rust_tools(env)
        self.assertEqual(env, {'PATH': f'{home}/.cargo/bin:/usr/bin:/bin', 'HOME': '/nonexistent',
                               'CARGO_HOME': f'{home}/.cargo', 'RUSTUP_HOME': f'{home}/.rustup'})
        with mock.patch.object(PRE.shutil, 'which', return_value='/usr/bin/cargo'):
            env = {'PATH': '/usr/bin'}
            PRE.with_rust_tools(env)
        self.assertEqual(env, {'PATH': '/usr/bin'})

    def test_a_red_stands_beside_a_broken_check(self):
        errors = [PRE.broken('helper', 'not executable'),
                  PRE.failure('test api::suite inherited', 'known', ('api::suite', 'inherited')),
                  PRE.failure('test api::suite new', 'assertion failed', ('api::suite', 'new'))]
        errors[1]['inherited'] = True
        self.assertEqual(PRE.finish('tree', 'base', errors, self.root, {}, 'delivery', (), None), 1)
        self.assertIn('pre-pr: refused', self.log.getvalue())
        receipt = self.receipt('pre-pr-light-failures.json')
        self.assertEqual(receipt['verdict'], 'refused')
        self.assertEqual(receipt['counts'], {'new': 1, 'flake': 0, 'inherited': 1, 'broke': 1})
        self.assertEqual([entry['class'] for entry in receipt['failures']], ['new', 'inherited', 'broke'])
        self.assertLess(self.log.getvalue().index('inherited: test'), self.log.getvalue().index('broke: check helper'))

    def test_typed_close_needs_the_exact_opt_in_and_only_applies_to_close(self):
        result = self.root / 'result.json'
        settlement = b'{"settled":[]}\n'
        red = PRE.failure('format', 'diff')
        broke = PRE.broken('format', 'missing')
        cases = [('close', None, [red], 1), ('close', '', [red], 1), ('close', '1', [red], 1),
                 ('close', None, [broke], 1), ('close', '', [broke], 1), ('close', '1', [broke], 1),
                 ('close', '3', [broke], 2), ('close', '3', [], 0)]
        cases += [('delivery', '3', errors, 1) for errors in ([red], [broke])]
        for scope, value, errors, status in cases:
            with self.subTest(scope=scope, value=value, errors=errors), redirect_stderr(io.StringIO()) as err:
                result.write_bytes(settlement)
                env = {'TEMPER_JOB': str(self.root)}
                if value is not None:
                    env['TEMPER_CLOSE_REFUSAL'] = value
                self.assertEqual(PRE.finish('tree', 'base', errors, self.root, env, scope, (), ['head']), status)
                if errors == [broke]:
                    self.assertTrue(err.getvalue().endswith('smith-check: not judged\npre-pr: broke: missing\n'))
                else:
                    self.assertNotIn('smith-check: not judged', err.getvalue())
                self.assertEqual(result.read_bytes(), settlement)

    def test_outdated_opt_in_does_not_enable_typed_refusal(self):
        result = self.root / 'result.json'
        settlement = b'{"settled":[]}\n'
        env = {'TEMPER_JOB': str(self.root), 'TEMPER_CLOSE_OUTDATED': '3'}
        red = PRE.failure('format', 'diff')
        for scope in ('delivery', 'close'):
            with self.subTest(scope=scope), redirect_stderr(io.StringIO()):
                result.write_bytes(settlement)
                self.assertEqual(PRE.finish('tree', 'base', [red], self.root, env, scope, (), ['head']), 1)
                self.assertEqual(result.read_bytes(), settlement)

    def test_a_refusal_the_checker_cannot_write_exits_two(self):
        result = self.root / 'result.json'
        settlement = b'{"settled":[]}\n'
        result.write_bytes(settlement)
        for job_set in (False, True):
            with self.subTest(job_set=job_set), deny_result_replace(result), \
                 redirect_stderr(io.StringIO()) as err:
                env = {'TEMPER_CLOSE_REFUSAL': '3'}
                if job_set:
                    env['TEMPER_JOB'] = str(self.root)
                self.assertEqual(PRE.finish('tree', 'base', [PRE.failure('format', 'diff')], self.root,
                                            env, 'close', (), ['head']), 2)
            detail = 'result directory is not writable' if job_set else 'TEMPER_JOB is missing'
            self.assertTrue(err.getvalue().endswith(
                f'smith-check: not judged\npre-pr: broke: cannot write close refusal: {detail}\n'))
            self.assertEqual(result.read_bytes(), settlement)
            self.assertEqual(sorted(path.name for path in self.root.iterdir()), ['result.json', 'target'])

    def test_close_refusal_fits_whole_ascii_escaped_names_with_its_newline(self):
        head, tree, base, counts = ('a' * 64, 'b' * 64, 'c' * 64, 'd' * 64)
        stem = (f'{{"refused":{{"head":"{head}","tree":"{tree}","base":"{base}","counts":"{counts}",'
                '"failures":[').encode('ascii')
        first = 'test A::rules rule_é'
        encoded = b'"test A::rules rule_\\u00e9"'
        suffix = b']}}\n'
        for bound in (512, 8192):
            with self.subTest(bound=bound):
                size = bound - len(stem + encoded + b',""' + suffix)
                names = [first, 'x' * size]
                exact = stem + encoded + b',"' + b'x' * size + b'"' + suffix
                self.assertEqual(len(exact), bound)
                self.assertEqual(PRE.refusal_bytes(head, tree, base, counts, names, bound), exact)
        errors = [PRE.failure(first, 'test failed'), PRE.failure('format', 'diff'),
                  PRE.failure('inherited failures are omitted', 'known'), PRE.broken('helper', 'also broke')]
        errors[2]['inherited'] = True
        errors += [PRE.failure('ñ' * 100, 'too many bytes')] + [PRE.failure(f'test later {i}', 'failed') for i in range(6)]
        env = {'TEMPER_CLOSE_REFUSAL': '3', 'TEMPER_JOB': str(self.root)}
        with redirect_stderr(io.StringIO()) as err:
            self.assertEqual(PRE.finish(tree, base, errors, self.root, env, 'close', (), [head], counts_ref=counts), 3)
        self.assertNotIn('smith-check: not judged', err.getvalue())
        result = (self.root / 'result.json').read_bytes()
        self.assertEqual(result, stem + encoded + b',"format"],"more":7}}\n')
        self.assertLessEqual(len(result), 512)

    def test_a_refused_close_names_its_first_failure_on_stderr(self):
        errors = [PRE.failure('budgets', 'temper default simulated: instruction growth over allowance, ' + 'x' * 200)]
        with redirect_stderr(io.StringIO()) as err:
            self.assertEqual(PRE.finish('tree', 'b' * 40, errors, self.root, {}, 'close', [], ['head']), 1)
        self.assertEqual(err.getvalue(),
                         ('budgets: temper default simulated: instruction growth over allowance, ' + 'x' * 200)[:127] + '\n')
        with redirect_stderr(io.StringIO()) as err:
            PRE.finish('tree', 'b' * 40, errors, self.root, {}, 'delivery', [], ['head'])
        self.assertEqual(err.getvalue(), '')

    def test_a_refused_close_names_the_last_lines_of_a_cut_log(self):
        errors = [PRE.failure('focused tests', 'x' * 3000 + '\nFAIL 0.1s leaf::suite a_case\n'
                              'warning: default leaf::suite b_case: unobserved, the run stopped after a failure\n')]
        with redirect_stderr(io.StringIO()) as err:
            PRE.finish('tree', 'b' * 40, errors, self.root, {}, 'close', [], ['head'])
        self.assertEqual(err.getvalue(), 'focused tests: FAIL 0.1s leaf::suite a_case\n')

    def test_a_failed_python_suite_is_named_by_its_suite_and_first_failed_case(self):
        suite = 'tools/pre-pr/test_pre_pr.py'
        failed = (b'..F\n' + b'=' * 70 + b'\nFAIL: test_b (__main__.Case.test_b)\n' + b'-' * 70 +
                  b'\nTraceback (most recent call last):\nAssertionError: 1 != 2\n\n' + b'=' * 70 +
                  b'\nERROR: test_c (__main__.Case.test_c)\n\nRan 3 tests in 0.1s\n\nFAILED (failures=1, errors=1)\n')
        cases = [(failed, f'Python tests {suite}: FAIL: test_b (__main__.Case.test_b)'),
                 (b'Traceback (most recent call last):\nModuleNotFoundError: No module named x\n',
                  f'Python tests {suite}: ModuleNotFoundError: No module named x'),
                 (b'', f'Python tests {suite}')]
        for raw, name in cases:
            def tool(args, root, env, output=None, stdout=False, raw=raw):
                if args[3] != suite:
                    return 0, ''
                log = PRE.Tail()
                for line in raw.splitlines(keepends=True):
                    output(line, log)
                return 1, log.text()
            with self.subTest(name=name), mock.patch.object(PRE, 'run', side_effect=tool), \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])), \
                 mock.patch.object(PRE.sys, 'stdout', io.TextIOWrapper(io.BytesIO())):
                errors = []
                PRE.workspace_checks(self.root, ['tools/pre-pr/pre_pr.py'], 'tree', self.env, errors, {})
                self.assertEqual([error['name'] for error in errors], [name])
                env = {'TEMPER_CLOSE_REFUSAL': '3', 'TEMPER_JOB': str(self.root)}
                with redirect_stderr(io.StringIO()) as err:
                    self.assertEqual(PRE.finish('tree', 'b' * 40, errors, self.root, env, 'close', (), ['a' * 40]), 3)
                self.assertEqual(err.getvalue(), PRE.stderr_line(name))
                result = json.loads((self.root / 'result.json').read_text())
                self.assertEqual(result['refused']['failures'], [name])

    def test_a_commands_failure_name_keeps_200_bytes_at_a_characters_end(self):
        self.assertEqual(PRE.named('build check', ''), 'build check')
        name = PRE.named('Python tests t.py', 'FAIL: ' + 'é' * 200)
        self.assertLessEqual(len(name.encode()), 200)
        self.assertTrue(name.startswith('Python tests t.py: FAIL: éé'))
        self.assertEqual(name, name.encode().decode())

    def test_close_receipt_records_only_the_checked_tree(self):
        self.assertEqual(PRE.finish('staged', None, [], self.root, {}, 'close', ['dest'], ['head']), 0)
        receipt = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_text())
        self.assertEqual((receipt['goal_head'], receipt['requested_destination'], receipt['tree']),
                         ('head', 'dest', 'staged'))
        self.assertEqual((receipt['comparison'], receipt['base'], receipt['destination']), ('tree-only', None, None))

    def test_known_outward_failure_requires_a_complete_scan(self):
        key = ('test', 'fabrig-boundary::repository', 'outward::no_file_names_the_lab')
        with mock.patch.object(PRE, 'outward', return_value=(0, [])) as outward, \
             mock.patch.object(PRE, 'citations', return_value=(0, [])), \
             mock.patch.object(PRE, 'metadata', return_value={'packages': [], 'workspace_members': []}), \
             mock.patch.object(PRE, 'harness', return_value=(0, [])) as harness:
            PRE.workspace_checks(self.root, ['other'], 'tree', {}, self.errors, self.outcomes, [key])
        outward.assert_called_once_with(self.root, {}, None)
        harness.assert_called_once_with(self.root, {}, {}, None)
        self.assertEqual(self.outcomes[key[1:]], {'outcome': 'passed'})

    def test_close_compiler_error_survives_a_long_log_and_hold_truncation(self):
        location = 'smith/tests/local/src/world.rs:1423:15'
        message = 'non-exhaustive patterns: `smith_domain::Lower::Classify { .. }` not covered'
        raw = (f'error[E0004]: {message}\n    --> {location}\n'
               'error[E0308]: mismatched types\n    --> other.rs:8:2\n' + 'cargo argument ' * 1200 + '\n').encode()
        diagnostic = PRE.RustcDiagnostic()
        process = mock.MagicMock(stdout=io.BytesIO(raw))
        process.wait.return_value = 101
        stream = io.BytesIO()
        with mock.patch.object(subprocess, 'Popen', return_value=process), redirect_stdout(io.TextIOWrapper(stream)) as out:
            status, log = PRE.run(['cargo', 'nextest', 'run'], self.root, {}, output=diagnostic.consume)
            self.assertEqual(out.buffer.getvalue(), raw)
        self.assertEqual(status, 101)
        self.assertNotIn('E0004', log)
        errors = PRE.compiler_failures('build', diagnostic.errors, log)
        with redirect_stderr(io.StringIO()):
            self.assertEqual(PRE.finish('tree', 'base', errors, self.root, {}, 'close', ['dest'], ['head'],
                                        tests=['package'] * 2000), 1)
        self.assertEqual(self.log.getvalue().encode()[-128:], f'rustc E0004 {location}: {message}\n'.encode())
        receipt = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_text())
        self.assertEqual(receipt['verdict'], 'refused')
        self.assertEqual(receipt['counts'], {'new': 2, 'flake': 0, 'inherited': 0, 'broke': 0})

    def test_close_one_process_assertion_survives_the_generic_summary(self):
        case = 'registered_value_type_numbers_are_pinned'
        site = 'jig/crates/jig-protocol-accounts/src/tests/value_types.rs:98:9'
        output = (f"thread 'tests::value_types::{case}' (16248) panicked at {site}:\n"
                  "assertion `left == right` failed: jig-store-core\n  left: 9\n right: 8\n")
        for outcome in ('failed', 'crashed'):
            with self.subTest(outcome=outcome):
                (self.root / 'results.json').write_text(json.dumps({'tests': [
                    dict(binary_id='api::suite', test_name='tests::earlier', outcome='passed', output=None),
                    dict(binary_id='api::suite', test_name=f'tests::value_types::{case}', outcome=outcome, output=output),
                    dict(binary_id='api::suite', test_name='tests::later', outcome='failed', output=None),
                ]}))
                log = PRE.tail('other output\n' * 500 + 'error: test run failed\n')
                self.assertNotIn(case, log)
                errors = PRE.close_test_errors(self.root, 'focused tests', 100, log)
                with redirect_stderr(io.StringIO()):
                    self.assertEqual(PRE.finish('tree', 'base', errors, self.root, {}, 'close', ['main'], ['head']), 1)
                expected = f'{case} {site}: jig-store-core: 9 != 8\n'.encode()
                self.assertEqual(self.log.getvalue().encode()[-128:], expected)

    def test_failed_case_without_a_panic_keeps_its_name(self):
        (self.root / 'results.json').write_text(json.dumps({'tests': [
            dict(binary_id='api::suite', test_name='tests::first', outcome='crashed', output='aborted'),
            dict(binary_id='api::suite', test_name='tests::second', outcome='failed',
                 output="thread 'tests::second' panicked at second.rs:8:1:\nother panic"),
        ]}))
        first, _ = PRE.close_test_errors(self.root, 'focused tests', 100, '')
        self.assertEqual(first['diagnostic'], 'failed test tests::first\n')

    def test_large_receipt_preserves_every_key_and_bounds_summary(self):
        errors = [PRE.failure(f'test api::suite case_{i}', 'x' * 9000, ('api::suite', f'case_{i}'))
                  for i in range(450)]
        errors[0]['inherited'] = True
        with redirect_stderr(io.StringIO()):
            self.assertEqual(PRE.finish('tree', 'base', errors, self.root, {}, 'close', ['dest'], ['head']), 1)
        receipt = self.receipt()
        self.assertEqual(receipt['counts'], {'new': 449, 'flake': 0, 'inherited': 1, 'broke': 0})
        self.assertEqual({entry['key']['test'] for entry in receipt['failures']}, {f'case_{i}' for i in range(450)})
        self.assertLessEqual(len(self.log.getvalue().encode()), 8192)


class Changes(unittest.TestCase):
    """The checks' base and paths come from the checkout's own refs, and its snapshot from its own index."""

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory())) / 'checkout'
        self.root.mkdir()
        self.env = {**os.environ, 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull,
                    'GIT_AUTHOR_NAME': 'Fixture', 'GIT_AUTHOR_EMAIL': 'fixture@example.test',
                    'GIT_COMMITTER_NAME': 'Fixture', 'GIT_COMMITTER_EMAIL': 'fixture@example.test'}
        self.enterContext(mock.patch.object(subprocess, 'Popen', side_effect=self.git_only))
        self.git('init', '-q')
        for name in ('kept.rs', 'edited.rs', 'unstaged.md', 'gone.md'):
            (self.root / name).write_text(name + '\n')
        (self.root / '.gitignore').write_text('/target/\n')
        self.git('add', '-A')
        self.git('commit', '-qm', 'main')
        self.main = self.git('rev-parse', 'HEAD')

    def git_only(self, args, **kwargs):
        self.assertEqual(args[0], 'git')
        return POPEN(args, **kwargs)

    def git(self, *args):
        return subprocess.run(('git', *args), cwd=self.root, env=self.env, capture_output=True, text=True,
                              check=True).stdout.strip()

    def change(self):
        (self.root / 'edited.rs').write_text('edited\n')
        self.git('commit', '-qam', 'committed')
        (self.root / 'staged.rs').write_text('staged\n')
        self.git('add', 'staged.rs')
        (self.root / 'unstaged.md').write_text('unstaged\n')
        (self.root / 'gone.md').unlink()
        (self.root / 'new.md').write_text('new\n')
        (self.root / 'ignored.log').write_text('ignored\n')
        (self.root / '.git/info/exclude').write_text('*.log\n')

    def test_delivery_checks_only_what_changed_since_the_pin(self):
        self.git('update-ref', 'refs/temper/landing', self.main)
        self.change()
        self.assertEqual(PRE.change_base(self.root, self.env),
                         (self.main, 'merge base of refs/temper/landing and HEAD'))
        self.assertEqual(PRE.changed_paths(self.root, self.env, self.main),
                         ['edited.rs', 'gone.md', 'new.md', 'staged.rs', 'unstaged.md'])

    def test_a_file_whose_stat_alone_moved_is_no_change(self):
        self.git('update-ref', 'refs/temper/landing', self.main)
        self.change()
        touched = self.root / 'edited.rs'
        stat = touched.stat()
        os.utime(touched, ns=(stat.st_atime_ns, stat.st_mtime_ns + 5_000_000_000))
        index = (self.root / '.git/index').read_bytes()
        self.assertIn(' M edited.rs', subprocess.run(('git', 'diff-index', 'HEAD'), cwd=self.root, env=self.env,
                                                     capture_output=True, text=True, check=True).stdout.replace('\t', ' '))
        self.assertEqual(PRE.changed_paths(self.root, self.env, 'HEAD'), ['gone.md', 'new.md', 'staged.rs', 'unstaged.md'])
        self.assertEqual((self.root / '.git/index').read_bytes(), index)

    def test_delivery_checks_the_map_budget_in_seeded_and_fresh_snapshots(self):
        script = 'tools/citations/citations.py'
        (self.root / script).parent.mkdir(parents=True)
        (self.root / script).write_bytes((HERE.parents[1] / script).read_bytes())
        (self.root / script).with_name('converted.txt').write_text('skein\n')
        name = 'skein/docs/design/c/README.md'
        document = self.root / name
        document.parent.mkdir(parents=True)
        document.write_text('x' * 8_000)
        self.git('add', '-A')
        self.git('commit', '-qm', 'design base')
        base = self.git('rev-parse', 'HEAD')
        self.git('update-ref', 'refs/temper/landing', base)
        document.write_text('x' * 8_193)

        def local_process(args, **options):
            if args[0] == 'git':
                self.assert_local_command(args)
            else:
                self.assertEqual(args[:4], ['python3', '-I', '-B', script])
                self.assertNotEqual(options['cwd'], self.root)
            return POPEN(args, **options)

        for seeded in (True, False):
            if not seeded:
                self.git('update-index', '--assume-unchanged', 'kept.rs')
            with self.subTest(seeded=seeded), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.dict(os.environ, self.env, clear=True), \
                 mock.patch.object(subprocess, 'Popen', side_effect=local_process), \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])), \
                 redirect_stdout(io.TextIOWrapper(io.BytesIO())) as out, redirect_stderr(io.StringIO()):
                self.assertEqual(PRE.main([]), 1)
                out.seek(0)
                log = out.read()
                self.assertIn('pre-pr: citations: failed,', log)
                self.assertIn(f'{name}: size 8,193 bytes, over its 8,192-byte map budget:', log)
            receipt = json.loads((self.root / 'target/temper/pre-pr-light-failures.json').read_bytes())
            self.assertEqual((receipt['base'], receipt['verdict']), (base, 'refused'))
            finding, = receipt['failures']
            self.assertEqual((finding['name'], finding['class']), ('citations', 'new'))

    def commit_journeys(self, *, recording=False):
        page = self.root / PRE.JOURNEY_ROOTS[0] / 'x' / '01.html'
        page.parent.mkdir(parents=True)
        page.write_text('page\n')
        page.with_name('walk').write_text('walk\n')
        if recording:
            page.with_name('recording').write_text('old recording\n')
        (self.root / '.gitignore').write_text('/target/\n')
        self.git('add', '-A')
        self.git('commit', '-q', '--amend', '--no-edit')
        return page

    def check_journeys(self, args):
        with mock.patch.object(Path, 'cwd', return_value=self.root), mock.patch.dict(os.environ, self.env), \
             mock.patch.object(PRE, 'workspace_checks', return_value=[]) as checks, \
             redirect_stdout(io.StringIO()) as output:
            status = PRE.main(args)
        return status, output.getvalue(), checks.call_args.args[1]

    def merge_journey_edit(self, *, pending):
        page = self.commit_journeys(recording=True)
        recording = page.with_name('recording')
        base = self.git('rev-parse', 'HEAD')
        self.git('update-ref', 'refs/temper/landing', base)
        self.git('checkout', '-qb', 'writer')
        page.write_text('printed by writer\n')
        recording.unlink()
        self.git('commit', '-qam', 'printed page')
        self.git('checkout', '-qb', 'delivery', base)
        source = self.root / 'skein/a.rs'
        source.parent.mkdir()
        source.write_text('source\n')
        self.git('add', 'skein/a.rs')
        self.git('commit', '-qm', 'delivery edit')
        self.git('merge', '-q', '--no-edit', '--no-commit' if pending else '--commit', 'writer')
        return page, base

    def test_page_from_merge_tip_passes_alongside_source_edit(self):
        page, _ = self.merge_journey_edit(pending=True)
        for pending in (True, False):
            with self.subTest(pending=pending):
                if not pending:
                    self.git('commit', '-qm', 'merged writer')
                status, output, selected = self.check_journeys([])
                self.assertEqual(status, 0)
                self.assertIn('pre-pr: journeys: passed,', output)
                self.assertEqual(selected, ['skein/a.rs', str(page.relative_to(self.root)),
                                            str(page.with_name('recording').relative_to(self.root))])

    def test_page_edited_after_merge_is_refused_alongside_source(self):
        page, base = self.merge_journey_edit(pending=False)
        page.write_text('changed after merge\n')
        status, output, _ = self.check_journeys([])
        self.assertEqual(status, 1)
        self.assertIn(f'written files:\n{page.relative_to(self.root)}\nother path: skein/a.rs', output)
        self.assertIn(f'git checkout {base} -- PATH...', output)

    def test_page_mode_change_after_merge_counts_as_an_edit(self):
        page, _ = self.merge_journey_edit(pending=False)
        page.chmod(page.stat().st_mode | 0o111)
        name = str(page.relative_to(self.root))
        self.git('update-index', '--chmod=+x', name)
        status, output, _ = self.check_journeys([])
        self.assertEqual(status, 1)
        self.assertIn(f'written files:\n{name}\nother path: skein/a.rs', output)

    def publish(self, commits, *, version=1, **extra):
        data = json.dumps(dict(version=version, commits=commits, profiles={}, **extra))
        blob = subprocess.run(['git', 'hash-object', '-w', '--stdin'], cwd=self.root, env=self.env, input=data,
                              capture_output=True, text=True, check=True).stdout.strip()
        tree = subprocess.run(['git', 'mktree'], cwd=self.root, env=self.env, input=f'100644 blob {blob}\tcounts.json\n',
                              capture_output=True, text=True, check=True).stdout.strip()
        self.git('update-ref', 'refs/temper/counts', self.git('commit-tree', tree, '-m', 'counts'))

    def test_close_starts_from_mains_newest_published_commit_in_the_goal(self):
        later = self.git('commit-tree', 'HEAD^{tree}', '-p', self.main, '-m', 'main moved on')
        self.change()
        self.git('update-ref', 'refs/remotes/origin/main', later)
        self.git('update-ref', 'refs/temper/landing', 'HEAD')
        self.publish(['0' * 40, self.main, later])
        published, _ = PRE.close_counts(self.root, self.env)
        self.assertEqual(PRE.scope_base(self.root, self.env, 'close', True, published),
                         (self.main, "main's newest published commit in HEAD", None))

    def merge_goal(self, goal):
        side = self.git('commit-tree', 'HEAD^{tree}', '-p', 'HEAD', '-m', 'goal change')
        self.git('merge', '-q', '--no-ff', '-m', 'Land goal', '-m', f'Goal: {goal}', side)
        return self.git('rev-parse', 'HEAD')

    def test_only_a_version_1_close_request_names_the_goal(self):
        self.assertEqual(PRE.close_request_goal(b'{"version":1,"goal":9,"changes":[{"task":4,"landed":false}]}'), 9)
        for request in (b'not json', b'\xff', b'[]', b'{"version":2,"goal":9,"changes":[]}',
                        b'{"version":1,"goal":0,"changes":[]}', b'{"version":1,"goal":true,"changes":[]}',
                        b'{"version":1,"goal":9,"changes":{}}', b'{"version":1,"goal":9,"changes":[],"more":1}',
                        b'{"version":1,"goal":9,"changes":[{"task":4,"landed":1}]}',
                        b'{"version":1,"goal":9,"changes":[{"task":4,"landed":true},{"task":4,"landed":false}]}'):
            with self.subTest(request=request):
                self.assertIsNone(PRE.close_request_goal(request))

    def close_job(self):
        job = self.root.parent / 'job'
        job.mkdir()
        (job / 'request.json').write_text('{"version":1,"goal":9,"changes":[]}')
        return job

    def close_checkout(self, *, origin_main=True):
        if origin_main:
            self.git('update-ref', 'refs/remotes/origin/main', self.main)
        (self.root / 'unstaged.md').write_text('goal edit\n')
        self.git('commit', '-qam', 'goal edit')
        (self.root / 'unstaged.md').write_text('settlement edit\n')
        self.git('add', 'unstaged.md')
        return self.git('rev-parse', 'HEAD'), self.git('write-tree')

    SETTLEMENT = b'{"settled":["unstaged.md"]}\n'

    def close_without_checks(self, **variables):
        with mock.patch.object(Path, 'cwd', return_value=self.root), \
             mock.patch.dict(os.environ, {**self.env, **variables}, clear=True), \
             mock.patch.object(PRE, 'workspace_checks') as checks, mock.patch.object(PRE, 'run') as run, \
             redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as err:
            status = PRE.main(['--close'])
            checks.assert_not_called()
            run.assert_not_called()
        receipt = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_bytes())
        return status, err.getvalue(), receipt

    def assert_broken_close_receipt(self, receipt, why):
        self.assertEqual(receipt['form'], 'goal-close-pre-pr 1')
        self.assertEqual(receipt['verdict'], 'broke')
        self.assertEqual(receipt['counts'], {'new': 0, 'flake': 0, 'inherited': 0, 'broke': 1})
        entry, = receipt['failures']
        self.assertEqual(entry['class'], 'broke')
        self.assertIn(why, entry['detail'])

    def assert_close_breaks_before_checks(self, why, *, outdated=(None,)):
        result = self.close_job() / 'result.json'
        result.write_bytes(self.SETTLEMENT)
        for value in outdated:
            for opt_in, status in (({}, 1), ({'TEMPER_CLOSE_REFUSAL': '3'}, 2)):
                with self.subTest(outdated=value, opt_in=opt_in):
                    env = {**opt_in, 'TEMPER_JOB': str(result.parent)}
                    if value is not None:
                        env['TEMPER_CLOSE_OUTDATED'] = value
                    actual, err, receipt = self.close_without_checks(**env)
                    self.assertEqual(actual, status)
                    self.assertTrue(err.startswith('smith-check: not judged\npre-pr: broke: '), err)
                    self.assertIn(why, err)
                    self.assertEqual(result.read_bytes(), self.SETTLEMENT)
                    self.assert_broken_close_receipt(receipt, why)

    def assert_local_command(self, args):
        if args[0] == 'git':
            self.assertNotIn(args[1], ('fetch', 'clone', 'ls-remote'), args)
            self.assertFalse(args[1] == 'init' and '--bare' in args, args)
        self.assertFalse(any('://' in arg for arg in args), args)

    @contextlib.contextmanager
    def record_local_commands(self):
        def local_git(args, **kwargs):
            self.assert_local_command(args)
            return self.git_only(args, **kwargs)

        with mock.patch.object(subprocess, 'run', wraps=subprocess.run) as commands, \
             mock.patch.object(subprocess, 'Popen', side_effect=local_git) as processes:
            yield
        for recorder in (commands, processes):
            self.assertTrue(recorder.call_args_list)
            for call in recorder.call_args_list:
                self.assert_local_command(call.args[0])

    def test_close_without_counts_checks_from_mains_goal_landing_and_fetches_nothing(self):
        self.merge_goal(6)
        landing = self.merge_goal(7)
        self.merge_goal(9)
        head, tree = self.close_checkout(origin_main=False)
        job = self.close_job()
        env = {**self.env, 'TEMPER_JOB': str(job), 'TEMPER_CLOSE_REFUSAL': '3'}
        warning = ("pre-pr: WARNING: budgets not judged at close: main's counts (refs/temper/counts) "
                   'are not in this checkout; the landing gate judges them')

        def refuse(root, paths, tree_id, env, errors, outcomes, **options):
            self.assertEqual((root, paths, tree_id, options['base_id'], options['published']),
                             (self.root, ['unstaged.md'], tree, landing, None))
            self.assertIn(warning, out.getvalue().splitlines())
            errors.append(PRE.failure('test A::rules rule_00', 'failure', ('A::rules', 'rule_00')))
            return ['A']

        for bad_version in (False, True):
            with self.subTest(bad_version=bad_version):
                if bad_version:
                    self.publish([head], version=2)
                with mock.patch.object(Path, 'cwd', return_value=self.root), \
                     mock.patch.dict(os.environ, env, clear=True), \
                     mock.patch.object(PRE, 'workspace_checks', side_effect=refuse) as checks, \
                     self.record_local_commands(), redirect_stdout(io.StringIO()) as out, \
                     redirect_stderr(io.StringIO()) as err:
                    self.assertEqual(PRE.main(['--close']), 3, err.getvalue())
                    checks.assert_called_once()
                lines = out.getvalue().splitlines()
                self.assertIn(f"pre-pr: base {landing}, main's newest goal landing in HEAD: 1 changed paths", lines)
                self.assertEqual(lines.count(warning), 1)
                refusal = json.loads((job / 'result.json').read_bytes())['refused']
                self.assertEqual((refusal['head'], refusal['base'], refusal['counts']), (head, landing, None))

    def test_close_without_counts_breaks_when_head_holds_only_its_own_goal_merge(self):
        self.merge_goal(9)
        self.close_checkout(origin_main=False)
        self.assert_close_breaks_before_checks("no base: main's counts are not in this checkout, "
                                              "and HEAD holds no other goal's landing into main")

    def test_close_breaks_when_published_counts_are_marked_unavailable(self):
        self.close_checkout()
        self.publish([self.main], unavailable='the ledger has not been published yet', outdated='window')
        self.assert_close_breaks_before_checks('the ledger has not been published yet', outdated=(None, '3'))

    def test_invalid_window_does_not_write_an_outdated_finding(self):
        self.close_checkout()
        self.publish(['not a commit'])
        self.assert_close_breaks_before_checks('invalid published commit window', outdated=('3',))

    def test_missing_source_commit_does_not_write_an_outdated_finding(self):
        self.close_checkout()
        self.publish([self.main])
        self.git('symbolic-ref', 'HEAD', 'refs/heads/unborn')
        self.assert_close_breaks_before_checks('source checkout has no commit', outdated=('3',))

    def close_outside_published_window(self):
        head, tree = self.close_checkout()
        later = self.git('commit-tree', 'HEAD^{tree}', '-p', self.main, '-m', 'main moved on')
        self.git('update-ref', 'refs/remotes/origin/main', later)
        self.publish([later])
        return head, tree

    def shallow_close(self):
        head, tree = self.close_checkout()
        (self.root / '.git/shallow').write_text(head + '\n')
        self.publish([self.main])
        return head, tree

    def test_close_breaks_when_head_is_outside_the_published_window(self):
        self.close_outside_published_window()
        self.assert_close_breaks_before_checks('update from main and close again', outdated=(None, '', '1'))

    def test_shallow_close_breaks_without_the_exact_outdated_opt_in(self):
        self.shallow_close()
        self.assert_close_breaks_before_checks('source ancestry is incomplete', outdated=(None, '', '1'))

    def assert_outdated_close(self, head, tree, why, detail):
        result = self.close_job() / 'result.json'
        expected = f'{{"outdated":{{"head":"{head}","why":"{why}"}}}}\n'.encode('ascii')
        for refusal in ({}, {'TEMPER_CLOSE_REFUSAL': '3'}):
            with self.subTest(refusal=refusal):
                result.write_bytes(self.SETTLEMENT)
                status, err, receipt = self.close_without_checks(TEMPER_JOB=str(result.parent),
                                                                 TEMPER_CLOSE_OUTDATED='3', **refusal)
                self.assertEqual(status, 3)
                self.assertEqual(err, f'smith-check: not judged\npre-pr: broke: {detail}\n')
                self.assertEqual(result.read_bytes(), expected)
                self.assert_broken_close_receipt(receipt, detail)
                self.assertEqual((receipt['goal_head'], receipt['tree'], receipt['base']), (head, tree, None))

    def test_outdated_close_names_head_outside_the_published_window(self):
        head, tree = self.close_outside_published_window()
        self.assert_outdated_close(head, tree, 'window', "no base: the goal is older than main's last twenty "
                                   'landings; update from main and close again')

    def test_outdated_close_names_head_with_incomplete_ancestry(self):
        head, tree = self.shallow_close()
        self.assert_outdated_close(head, tree, 'ancestry', "no base: main's published counts unavailable: "
                                   'source ancestry is incomplete; update from main and close again')

    def test_unwritable_outdated_finding_preserves_settlement(self):
        self.close_outside_published_window()
        result = self.close_job() / 'result.json'
        result.write_bytes(self.SETTLEMENT)
        with deny_result_replace(result):
            status, err, _ = self.close_without_checks(TEMPER_JOB=str(result.parent), TEMPER_CLOSE_OUTDATED='3')
        self.assertEqual(status, 2)
        self.assertTrue(err.endswith(
            'pre-pr: broke: cannot write close outdated finding: result directory is not writable\n'), err)
        self.assertEqual(result.read_bytes(), self.SETTLEMENT)
        self.assertEqual(set(result.parent.iterdir()), {result, result.parent / 'request.json'})

    def test_outdated_finding_without_job_exits_two(self):
        self.close_outside_published_window()
        status, err, _ = self.close_without_checks(TEMPER_CLOSE_OUTDATED='3')
        self.assertEqual(status, 2)
        self.assertTrue(err.endswith('pre-pr: broke: cannot write close outdated finding: TEMPER_JOB is missing\n'), err)

    def test_typed_close_binds_the_refusal_to_the_checked_tree_and_local_counts(self):
        self.main = self.merge_goal(7)
        head, tree = self.close_checkout()
        self.assertNotEqual(tree, self.git('rev-parse', 'HEAD^{tree}'))
        job = self.close_job()
        result = job / 'result.json'
        check_file = self.root / 'target/temper/goal-close-pre-pr.json'
        replace = PRE.replace_file
        output = io.StringIO()

        def refuse(root, paths, tree_id, env, errors, outcomes, **options):
            self.assertEqual((root, paths, tree_id, options['base_id']),
                             (self.root, ['unstaged.md'], tree, self.main))
            if publish:
                self.assertEqual(options['published']['base'], self.main)
                # The refusal names the counts read, not the ref's tip after the check.
                self.git('update-ref', 'refs/temper/counts', head)
            else:
                self.assertIsNone(options['published'])
            errors.append(PRE.failure('test A::rules rule_00', 'failure', ('A::rules', 'rule_00')))
            return ['A']

        def after_report(path, data):
            if path == result:
                self.assertEqual(json.loads(check_file.read_bytes())['verdict'], 'refused')
                self.assertIn('pre-pr: refused (close,', output.getvalue())
            replace(path, data)

        for publish in (False, True):
            with self.subTest(publish=publish):
                if publish:
                    self.publish([self.main])
                counts = self.git('rev-parse', 'refs/temper/counts') if publish else None
                result.write_text('{"settled":["unstaged.md"]}\n')
                check_file.unlink(missing_ok=True)
                output.seek(0)
                output.truncate()
                with mock.patch.object(Path, 'cwd', return_value=self.root), \
                     mock.patch.dict(os.environ, {**self.env, 'TEMPER_CLOSE_REFUSAL': '3', 'TEMPER_JOB': str(job)}), \
                     self.record_local_commands(), mock.patch.object(PRE, 'workspace_checks', side_effect=refuse), \
                     mock.patch.object(PRE, 'replace_file', side_effect=after_report), \
                     redirect_stdout(output), redirect_stderr(io.StringIO()):
                    self.assertEqual(PRE.main(['--close']), 3)
                receipt = json.loads(check_file.read_bytes())
                self.assertEqual((receipt['goal_head'], receipt['tree'], receipt['base']), (head, tree, self.main))
                expected = (f'{{"refused":{{"head":"{head}","tree":"{tree}","base":"{self.main}",'
                            f'"counts":{json.dumps(counts)},"failures":["test A::rules rule_00"]}}}}\n')
                self.assertEqual(result.read_bytes(), expected.encode('ascii'))

    def test_two_identical_close_refusals_both_run_without_touching_the_old_cache(self):
        self.close_checkout()
        self.publish([self.main])
        home = self.root.parent / 'home'
        store = home / '.cache/fabrig-pre-pr/close'
        store.mkdir(parents=True)
        old = store / 'old.json'
        old.write_text('old cache\n')
        os.utime(old, (0, 0))

        def refuse(root, paths, tree_id, env, errors, outcomes, **options):
            errors.append(PRE.failure('budgets', 'too much growth'))
            return []

        with mock.patch.object(Path, 'cwd', return_value=self.root), \
             mock.patch.dict(os.environ, {**self.env, 'TEMPER_CLOSE_REFUSAL': ''}), \
             mock.patch.object(PRE.pwd, 'getpwuid', return_value=mock.Mock(pw_dir=str(home))), \
             mock.patch.object(PRE, 'workspace_checks', side_effect=refuse) as checks, \
             redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.assertEqual(PRE.main(['--close']), 1)
            self.assertEqual(PRE.main(['--close']), 1)
        self.assertEqual(checks.call_count, 2)
        for index in (1, 2):  # Selected paths and tree.
            self.assertEqual(checks.call_args_list[0].args[index], checks.call_args_list[1].args[index])
        for key in ('base_id', 'published'):
            self.assertEqual(checks.call_args_list[0].kwargs[key], checks.call_args_list[1].kwargs[key])
        self.assertEqual(list(store.iterdir()), [old])
        self.assertEqual(old.read_text(), 'old cache\n')

    def test_delivery_reports_selected_watched_tests_without_inheriting_their_failures(self):
        self.git('update-ref', 'refs/temper/landing', self.main)
        directory = self.root / '.git/temper'
        directory.mkdir()
        (directory / 'reds-wait').write_text('temper-reds-wait 1 6000\n')
        key = ('example::cases', 'intermittent')
        results = directory / 'check-results'
        tree = self.git('write-tree')
        golden = (HERE.parents[1] / 'temper/crates/temper-worker-domain/src/tests/reds/watched-check-results.txt').read_bytes()

        for watched, test_outcome in [(True, 'passed'), (True, 'failed'), (False, 'passed')]:
            watch = directory / 'watch'
            if watched:
                watch.write_text('temper-watch 1\n- test example::cases intermittent\n- test example::cases unselected\n')
            else:
                watch.unlink()
            reds = 'temper-reds 1\n'
            if test_outcome == 'failed':
                reds += '- test example::cases intermittent\n'
            (directory / 'reds').write_text(reds)

            def check(root, paths, tree_id, env, errors, outcomes, **options):
                outcomes[key] = {'outcome': test_outcome}
                if test_outcome == 'failed':
                    errors.append(PRE.failure('test ' + ' '.join(key), 'failed under load', key))
                return ['example']

            with self.subTest(watched=watched, outcome=test_outcome), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.dict(os.environ, self.env), mock.patch.object(PRE, 'workspace_checks', side_effect=check), \
                 redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                self.assertEqual(PRE.main([]), int(test_outcome == 'failed'))
                header = f'temper-check 1\ncheck {tree} {self.main} '
                if watched and test_outcome == 'passed':
                    normalized = results.read_bytes().replace(header.encode(),
                                                              f'temper-check 1\ncheck {"0" * 40} {"1" * 40} '.encode(), 1)
                    self.assertEqual(normalized, golden)
                else:
                    suffix = 'refused\nfailed test example::cases intermittent\n' if watched else 'passed\n'
                    self.assertEqual(results.read_text(), header + suffix)

    def test_a_broken_delivery_discards_stale_temper_results(self):
        self.git('update-ref', 'refs/temper/landing', self.main)
        directory = self.root / '.git/temper'
        directory.mkdir()
        (directory / 'reds-wait').touch()
        result = directory / 'check-results'
        tree = self.git('write-tree')

        for verdict, finding in [('passed', None), ('refused', PRE.failure('format', 'diff')),
                                 ('broke', PRE.broken('helper', 'not executable'))]:
            def check(root, paths, tree_id, env, errors, outcomes, **options):
                if finding is not None:
                    errors.append(finding)
                return []

            with self.subTest(verdict=verdict), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.dict(os.environ, self.env), mock.patch.object(PRE, 'workspace_checks', side_effect=check), \
                 redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                result.write_text('stale\n')
                self.assertEqual(PRE.main([]), int(finding is not None))
                if verdict == 'broke':
                    self.assertFalse(result.exists())
                else:
                    self.assertEqual(result.read_text(), f'temper-check 1\ncheck {tree} {self.main} {verdict}\n')

    def test_unchecked_saves_and_a_pending_merge_stay_checked(self):
        (self.root / 'edited.rs').write_text('saved\n')
        self.git('commit', '-qam', PRE.UNCHECKED_SAVE)
        self.git('update-ref', 'refs/temper/landing', 'HEAD')
        self.assertEqual(PRE.change_base(self.root, self.env)[0], self.main)
        self.git('checkout', '-q', '-b', 'side', self.main)
        (self.root / 'side.rs').write_text('side\n')
        self.git('add', 'side.rs')
        self.git('commit', '-qm', 'side')
        side = self.git('rev-parse', 'HEAD')
        self.git('checkout', '-q', '-')
        self.git('update-ref', 'refs/temper/landing', side)
        self.assertEqual(PRE.change_base(self.root, self.env)[0], self.main)
        # Merging the moved landing branch in: its own changes aren't the delivery's.
        (self.root / '.git/MERGE_HEAD').write_text(side + '\n')
        self.assertEqual(PRE.change_base(self.root, self.env)[0], side)

    def test_without_a_usable_base_the_check_breaks_loudly(self):
        base, name, why = PRE.scope_base(self.root, self.env, 'delivery', True)
        self.assertEqual((base, name), (None, None))
        self.assertIn('sharing history with HEAD', why)
        self.assertIn('no base', PRE.scope_base(self.root, self.env, 'delivery', False)[2])
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        self.assertEqual(PRE.scope_base(self.root, self.env, 'delivery', True)[:2],
                         (self.main, 'merge base of refs/remotes/origin/main and HEAD'))
        self.publish([self.main])
        for args, name, why in [([], 'pre-pr-light-failures.json', 'sharing history with HEAD'),
                                (['--close'], 'goal-close-pre-pr.json', 'is HEAD itself')]:
            if not args:
                self.git('update-ref', '-d', 'refs/remotes/origin/main')
            else:
                self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
            with self.subTest(args=args), mock.patch.object(Path, 'cwd', return_value=self.root), \
                 mock.patch.dict(os.environ, {**self.env, 'TEMPER_CLOSE_REFUSAL': ''}), \
                 mock.patch.object(PRE, 'workspace_checks') as checks, redirect_stdout(io.StringIO()), \
                 redirect_stderr(io.StringIO()) as err:
                self.assertEqual(PRE.main(args), 1)
            self.assertIn(why, err.getvalue())
            checks.assert_not_called()
            receipt = json.loads((self.root / 'target/temper' / name).read_text())
            self.assertEqual(receipt['verdict'], 'broke')
            self.assertEqual(receipt['counts']['broke'], 1)

    def shared_plan(self, path, before, after, *, missing_blob=False, extra_targets=()):
        """Compare a local base blob with a head file through the close planner."""
        leaf = self.root / 'skein/leaf'
        packages = {
            'leaf': fixture_package(self.root, 'leaf', 'skein/leaf'),
            'middle': fixture_package(self.root, 'middle', 'skein/middle', (leaf,)),
            'top': fixture_package(self.root, 'top', 'skein/top'),
        }
        for kind, name in extra_targets:
            packages['leaf']['targets'].append(dict(name=name, kind=[kind], test=True,
                                                    src_path=str(leaf / f'{kind}s/{name}.rs')))
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(before)
        self.git('add', path)
        self.git('commit', '--allow-empty', '-qm', 'shared input')
        base = self.git('rev-parse', 'HEAD')
        if missing_blob:
            oid = self.git('rev-parse', f'{base}:{path}')
            (self.root / '.git/objects' / oid[:2] / oid[2:]).unlink()
        file.write_text(after)
        return close_plan(self.root, (path,), packages, self.env, base)

    def assert_shared(self, path, before, after, groups, notice, **fixture):
        selected, output = self.shared_plan(path, before, after, **fixture)
        lines = [line for line in output.splitlines() if path in line]
        self.assertEqual(selected, groups)
        self.assertEqual(lines, ['pre-pr: ' + notice])

    all_targets = (('--lib',), ('--test', 'live'), ('--test', 'suite'))
    all_packages = {all_targets: ['leaf', 'middle', 'top']}
    leaf_and_consumer = {all_targets: ['leaf', 'middle']}
    leaf_suite = {(('--test', 'suite'),): ['leaf']}

    def test_external_lock_bump_selects_users_through_an_external_dependency(self):
        lock = (
            'version = 4\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\ndependencies = ["bridge"]\n'
            '[[package]]\nname = "top"\nversion = "0.1.0"\ndependencies = ["serde 2.0.0"]\n'
            '[[package]]\nname = "bridge"\nversion = "0.1.0"\nsource = "registry+index"\n'
            'dependencies = ["serde 1.0.0 (registry+index)"]\n'
            '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+index"\n'
            '[[package]]\nname = "serde"\nversion = "2.0.0"\nsource = "registry+index"\n'
        )
        self.assert_shared('Cargo.lock', lock, lock.replace('1.0.0', '1.0.1'), self.leaf_and_consumer,
                           'Cargo.lock: serde 1.0.0 to 1.0.1 selects 1 package')

    def test_external_lock_entry_with_changed_dependencies_selects_its_users(self):
        lock = (
            'version = 4\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\ndependencies = ["bridge"]\n'
            '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+index"\n'
            '[[package]]\nname = "bridge"\nversion = "0.1.0"\nsource = "registry+index"\n'
        )
        self.assert_shared('Cargo.lock', lock, lock + 'dependencies = ["serde"]\n', self.leaf_and_consumer,
                           'Cargo.lock: bridge 0.1.0 lock entry changed selects 1 package')

    def test_removed_external_lock_entry_uses_the_base_graph(self):
        lock = (
            'version = 4\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\ndependencies = ["bridge"]\n'
            '[[package]]\nname = "bridge"\nversion = "0.1.0"\nsource = "registry+index"\n'
        )
        self.assert_shared('Cargo.lock', lock, 'version = 4\n', self.leaf_and_consumer,
                           'Cargo.lock: bridge 0.1.0 lock entry removed selects 1 package')

    def test_workspace_lock_entry_selects_its_member(self):
        lock = (
            'version = 4\n'
            '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+index"\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\n'
        )
        self.assert_shared('Cargo.lock', lock, lock + 'dependencies = ["serde"]\n', self.leaf_and_consumer,
                           'Cargo.lock: leaf 0.1.0 lock entry changed selects 1 package')

    def test_unresolved_lock_dependency_stays_wide(self):
        lock = 'version = 4\n[[package]]\nname = "leaf"\nversion = "0.1.0"\n'
        self.assert_shared('Cargo.lock', lock, lock + 'dependencies = ["missing"]\n', self.all_packages,
                           "every package: Cargo.lock (lock dependency 'missing' has no unique entry)")

    def write_member_manifests(self, **manifests):
        for name, manifest in manifests.items():
            path = self.root / 'skein' / name / 'Cargo.toml'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(manifest)

    def test_workspace_rust_lints_select_inheriting_members_and_their_dependents(self):
        self.write_member_manifests(leaf='[lints]\nworkspace = true\n', middle='',
                                    top='[lints.rust]\nunsafe_code = "warn"\n')
        manifest = '[workspace.lints.rust]\nunsafe_code = "warn"\n'
        self.assert_shared('Cargo.toml', manifest, manifest.replace('warn', 'deny'), self.leaf_and_consumer,
                           'Cargo.toml: change to workspace lints selects 1 package')

    def test_workspace_rust_lints_stay_wide_if_a_member_manifest_cannot_be_read(self):
        manifest = '[workspace.lints.rust]\nunsafe_code = "warn"\n'
        groups, output = self.shared_plan('Cargo.toml', manifest, manifest.replace('warn', 'deny'))
        self.assertEqual(groups, self.all_packages)
        self.assertIn('every package: Cargo.toml (', output)

    def test_workspace_members_and_non_rust_lints_do_not_select_tests(self):
        manifest = ('[workspace]\nmembers = ["skein/leaf"]\n[workspace.lints.clippy]\nall = "warn"\n'
                    '[workspace.lints.rustdoc]\nbroken_intra_doc_links = "warn"\n')
        head = manifest.replace('"skein/leaf"', '"skein/leaf", "skein/top"').replace('warn', 'deny')
        self.assert_shared('Cargo.toml', manifest, head, {},
                           'Cargo.toml: change to workspace lints and members selects 0 packages')

    def test_workspace_dependency_selects_only_inheriting_members_and_their_dependents(self):
        self.write_member_manifests(
            leaf='[target."cfg(unix)".build-dependencies]\nborrowed.workspace = true\n',
            middle='[dependencies]\nleaf = { path = "../leaf" }\n',
            top='[dependencies]\nborrowed = { package = "serde", version = "1" }\n',
        )
        root = '[workspace.dependencies]\nborrowed = { package = "serde", version = "1" }\n'
        self.assert_shared('Cargo.toml', root, root.replace('"1"', '"2"'), self.leaf_and_consumer,
                           'Cargo.toml: workspace dependencies borrowed selects 1 package')

    def test_workspace_dependency_feature_edits_select_transitive_users_in_both_lock_graphs(self):
        self.write_member_manifests(leaf='[dependencies]\nborrowed.workspace = true\n', middle='',
                                    top='[dependencies]\nbridge = "1"\n')
        lock = (
            'version = 4\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\ndependencies = ["serde"]\n'
            '[[package]]\nname = "bridge"\nversion = "1.0.0"\nsource = "registry+index"\n'
            'dependencies = ["serde"]\n'
            '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+index"\n'
        )
        with_user = lock + '[[package]]\nname = "top"\nversion = "0.1.0"\ndependencies = ["bridge"]\n'
        path = self.root / 'Cargo.lock'
        root = ('[workspace.dependencies]\n'
                'borrowed = { package = "serde", version = "1", features = ["derive"], default-features = false }\n')
        for old_lock, new_lock in ((lock, with_user), (with_user, lock)):
            path.write_text(old_lock)
            self.git('add', 'Cargo.lock')
            self.git('commit', '--allow-empty', '-qm', 'lock graph')
            path.write_text(new_lock)
            for old, new in (('"derive"', '"alloc"'), ('= false', '= true')):
                with self.subTest(user_at_base=old_lock == with_user, option=old):
                    self.assert_shared('Cargo.toml', root, root.replace(old, new), self.all_packages,
                                       'Cargo.toml: workspace dependencies borrowed selects 2 packages')

    def test_workspace_path_dependency_edit_selects_the_member_it_names(self):
        self.write_member_manifests(leaf='', middle='', top='[dependencies]\nborrowed.workspace = true\n')
        root = '[workspace.dependencies]\nborrowed = { package = "leaf", path = "skein/leaf", version = "1" }\n'
        self.assert_shared('Cargo.toml', root, root.replace('"1"', '"2"'), self.all_packages,
                           'Cargo.toml: workspace dependencies borrowed selects 2 packages')

    def test_package_profile_selects_the_member_and_its_direct_dependents(self):
        profile = '[profile.dev.package.leaf]\nopt-level = 1\n'
        for path in ('Cargo.toml', '.cargo/config.toml', '.cargo/config'):
            with self.subTest(path=path):
                self.assert_shared(path, profile, profile.replace('1', '2'), self.leaf_and_consumer,
                                   f'{path}: package profile overrides for leaf selects 1 package')

    def test_package_profile_can_name_an_external_lock_entry(self):
        (self.root / 'Cargo.lock').write_text(
            'version = 4\n'
            '[[package]]\nname = "leaf"\nversion = "0.1.0"\ndependencies = ["serde"]\n'
            '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+index"\n'
        )
        self.assert_shared('Cargo.toml', '[workspace]\n', '[workspace]\n[profile.dev.package.serde]\nopt-level = 2\n',
                           self.leaf_and_consumer, 'Cargo.toml: package profile overrides for serde selects 1 package')

    def test_cargo_aliases_do_not_select_tests(self):
        alias = '[alias]\nexample = "check"\n'
        self.assert_shared('.cargo/config.toml', alias, alias.replace('check', 'build'), {},
                           '.cargo/config.toml: alias table selects 0 packages')

    def test_cargo_shared_settings_stay_wide(self):
        for path, head, reason in (
            ('Cargo.toml', '[workspace]\nresolver = "3"\n', 'workspace settings changed'),
            ('Cargo.toml', '[workspace.package]\nedition = "2024"\n', 'workspace settings changed'),
            ('Cargo.toml', '[profile.dev]\ndebug = false\n', 'profile.dev settings outside package overrides changed'),
            ('Cargo.toml', '[profile.dev.package."*"]\nopt-level = 2\n',
             'package profile override uses a selector other than a name'),
            ('Cargo.toml', '[patch.crates-io]\nserde = { path = "serde" }\n', 'patch settings changed'),
            ('.cargo/config.toml', '[env]\nEXAMPLE = "value"\n', 'env settings changed'),
            ('.cargo/config.toml', '[build]\nrustflags = ["-g"]\n', 'build settings changed'),
            ('.cargo/config.toml', '[target.x86_64-unknown-linux-gnu]\nlinker = "cc"\n', 'target settings changed'),
        ):
            with self.subTest(path=path, head=head):
                self.assert_shared(path, '# base\n', head, self.all_packages, f'every package: {path} ({reason})')

    def test_other_cargo_files_and_both_toolchain_paths_stay_wide(self):
        for path in ('.cargo/other.toml', 'rust-toolchain', 'rust-toolchain.toml'):
            with self.subTest(path=path):
                self.assert_shared(path, 'before\n', 'after\n', self.all_packages,
                                   f'every package: {path} (shared build input changed)')

    def test_undeclared_cargo_markdown_does_not_select_close_tests(self):
        groups, output = self.shared_plan('.cargo/notes.md', 'before\n', 'after\n')
        self.assertEqual(groups, {})
        self.assertNotIn('.cargo/notes.md', output)

    def test_missing_base_blob_stays_wide(self):
        alias = '[alias]\nexample = "check"\n'
        self.assert_shared('.cargo/config.toml', alias, alias.replace('check', 'build'), self.all_packages,
                           'every package: .cargo/config.toml (base blob unavailable)', missing_blob=True)

    def test_base_blobs_are_read_with_network_fetches_disabled(self):
        path = 'Cargo.toml'
        (self.root / path).write_text('[workspace]\n')
        env = dict(self.env, GIT_ALLOW_PROTOCOL='https', GIT_NO_LAZY_FETCH='0')
        base_blob = subprocess.CompletedProcess([], 0, stdout=b'[workspace]\n')
        with mock.patch.object(subprocess, 'run', return_value=base_blob) as run, redirect_stdout(io.StringIO()):
            effects = PRE.workspace_effects(self.root, (path,), {}, self.root, env, self.main)
        self.assertFalse(effects['wide'])
        run.assert_called_once()
        self.assertEqual(run.call_args.args[0], ['git', 'show', f'{self.main}:{path}'])
        self.assertEqual(run.call_args.kwargs['env'], dict(env, GIT_ALLOW_PROTOCOL='', GIT_NO_LAZY_FETCH='1'))

    def test_campaign_nextest_profile_does_not_select_tests(self):
        config = '[profile.default]\ndefault-filter = "all()"\n[profile.campaign-jig]\nretries = 1\n'
        self.assert_shared('.config/nextest.toml', config, config.replace('1', '2'), {},
                           ".config/nextest.toml: close settings unchanged selects 0 test programs' packages")

    def test_default_filter_excluding_a_binary_leaves_other_test_predicates_alone(self):
        config = '[profile.default]\ndefault-filter = "kind(test) & not test(/^fuzzy::/)"\n'
        head = config.replace('test(/^fuzzy::/)', 'test(/^fuzzy::/) & not binary_id(=leaf::suite)')
        self.assert_shared('.config/nextest.toml', config, head, self.leaf_suite,
                           ".config/nextest.toml: default filter selects 1 test program's package")

    def test_nextest_filters_use_the_kind_and_id_of_test_enabled_examples_and_benches(self):
        config = '[profile.default]\ndefault-filter = "all()"\n'
        head = config.replace('all()', 'not (kind(example) | binary_id(=leaf::bench/timing))')
        self.assert_shared('.config/nextest.toml', config, head,
                           {(('--bench', 'timing'), ('--example', 'demo')): ['leaf']},
                           ".config/nextest.toml: default filter selects 2 test programs' packages",
                           extra_targets=(('example', 'demo'), ('bench', 'timing')))

    def test_fuzzy_filter_with_a_changed_unknown_test_name_selects_its_binary(self):
        config = '[profile.fuzzy]\ndefault-filter = "package(=leaf) & binary(=suite) & test(=old)"\n'
        self.assert_shared('.config/nextest.toml', config, config.replace('=old', '=new'), self.leaf_suite,
                           ".config/nextest.toml: fuzzy filter selects 1 test program's package")

    def test_explicit_fuzzy_filter_can_change_what_it_inherited_from_default(self):
        config = ('[profile.default]\ndefault-filter = "not binary_id(=leaf::suite)"\n'
                  '[profile.fuzzy]\n')
        self.assert_shared('.config/nextest.toml', config, config + 'default-filter = "all()"\n', self.leaf_suite,
                           ".config/nextest.toml: fuzzy filter selects 1 test program's package")

    def test_nextest_override_timeout_selects_matching_binary(self):
        config = ('[[profile.default.overrides]]\nfilter = "binary_id(=leaf::suite) & test(=case)"\n'
                  'slow-timeout = { period = "2s" }\n')
        self.assert_shared('.config/nextest.toml', config, config.replace('2s', '3s'), self.leaf_suite,
                           ".config/nextest.toml: default overrides selects 1 test program's package")

    def test_nextest_override_filter_selects_old_and_new_binaries(self):
        config = '[[profile.default.overrides]]\nfilter = "binary_id(=leaf::suite)"\n'
        self.assert_shared('.config/nextest.toml', config, config.replace('leaf', 'top'),
                           {(('--test', 'suite'),): ['leaf', 'top']},
                           ".config/nextest.toml: default overrides selects 2 test programs' packages")

    def test_inserted_or_removed_nextest_override_selects_only_its_matches(self):
        other = ('[[profile.default.overrides]]\nfilter = "binary_id(=top::suite)"\n'
                 '[[profile.default.overrides]]\nfilter = "binary_id(=middle::suite)"\n')
        leaf = '[[profile.default.overrides]]\nfilter = "binary_id(=leaf::suite)"\n'
        for before, after in ((other, leaf + other), (leaf + other, other), (leaf + other, other + leaf)):
            with self.subTest(before=before, after=after):
                self.assert_shared('.config/nextest.toml', before, after, self.leaf_suite,
                                   ".config/nextest.toml: default overrides selects 1 test program's package")

    def test_macos_only_override_edit_does_not_select_tests(self):
        config = ('[[profile.default.overrides]]\nplatform = \'cfg(target_os = "macos")\'\n'
                  'slow-timeout = { period = "2s" }\n'
                  '[[profile.default.overrides]]\nfilter = "binary_id(=leaf::suite)"\n')
        self.assert_shared('.config/nextest.toml', config, config.replace('2s', '3s'), {},
                           ".config/nextest.toml: close settings unchanged selects 0 test programs' packages")

    def test_nextest_override_order_changes_the_matching_binaries(self):
        leaf = '[[profile.default.overrides]]\nfilter = "binary_id(=leaf::suite)"\npriority = 1\n'
        both = '[[profile.default.overrides]]\nfilter = "binary(=suite) & not package(=top)"\npriority = 2\n'
        self.assert_shared('.config/nextest.toml', leaf + both, both + leaf,
                           {(('--test', 'suite'),): ['leaf', 'middle']},
                           ".config/nextest.toml: default overrides selects 2 test programs' packages")

    def test_nextest_group_selects_binaries_of_overrides_that_use_it(self):
        config = ('[test-groups.serial]\nmax-threads = 2\n'
                  '[[profile.fuzzy.overrides]]\nfilter = "binary_id(=leaf::suite)"\ntest-group = "serial"\n'
                  '[[profile.fuzzy.overrides]]\nfilter = "binary_id(=top::suite)"\n')
        self.assert_shared('.config/nextest.toml', config, config.replace(' = 2', ' = 1'), self.leaf_suite,
                           ".config/nextest.toml: test groups serial selects 1 test program's package")

    def test_narrow_nextest_selection_does_not_narrow_another_wide_input(self):
        config = '[profile.default]\ndefault-filter = "all()"\n'
        path = self.root / '.config/nextest.toml'
        path.parent.mkdir()
        path.write_text(config)
        self.git('add', '.config/nextest.toml')
        self.git('commit', '-qm', 'nextest config')
        base = self.git('rev-parse', 'HEAD')
        path.write_text(config.replace('all()', 'not binary_id(=leaf::suite)'))
        packages = {name: fixture_package(self.root, name, f'skein/{name}') for name in ('leaf', 'middle', 'top')}
        groups, output = close_plan(self.root, ('.config/nextest.toml', 'rust-toolchain'), packages, self.env, base)
        self.assertEqual(groups, self.all_packages)
        self.assertIn(".config/nextest.toml: default filter selects 1 test program's package", output)
        self.assertIn('every package: rust-toolchain (shared build input changed)', output)

    def test_nextest_changes_that_cannot_be_scoped_stay_wide(self):
        config = 'nextest-version = "0.9.100"\n[profile.default]\ndefault-filter = "all()"\n'
        for head, reason in (
            (config.replace('100', '101'), 'top-level nextest-version settings changed'),
            ('nextest-version = "0.9.100"\n', 'a close profile was added or removed'),
            (config + '[profile.fuzzy]\n', 'a close profile was added or removed'),
            (config + 'slow-timeout = { period = "5s" }\n', 'default profile settings changed'),
            (config.replace('all()', 'deps(leaf)'), "unsupported filter 'deps(leaf)': unsupported filter predicate"),
            ('not toml [', "unparsable TOML"),
        ):
            with self.subTest(head=head):
                self.assert_shared('.config/nextest.toml', config, head, self.all_packages,
                                   f'every package: .config/nextest.toml ({reason})')

    def test_skipped_entries_are_not_seeded(self):
        work = self.root.parent / 'work'
        subprocess.run(['git', 'init', '-q', str(work)], env=self.env, check=True, capture_output=True)
        self.git('update-index', '--skip-worktree', 'kept.rs')
        self.assertFalse(PRE.seed(self.root, self.env, work / '.git/index'))
        self.git('update-index', '--no-skip-worktree', 'kept.rs')
        self.git('update-index', '--assume-unchanged', 'kept.rs')
        self.assertFalse(PRE.seed(self.root, self.env, work / '.git/index'))
        self.git('update-index', '--no-assume-unchanged', 'kept.rs')
        self.assertTrue(PRE.seed(self.root, self.env, work / '.git/index'))

    def test_without_a_base_reference_there_is_no_base(self):
        self.assertEqual(PRE.change_base(self.root, self.env), (None, None))

    def test_the_seeded_snapshot_is_the_fresh_one(self):
        self.change()
        trees = []
        for seeded in (True, False):
            work = self.root.parent / f'work-{seeded}'
            subprocess.run(['git', 'init', '-q', str(work)], env=self.env, check=True, capture_output=True)
            with mock.patch.object(PRE, 'seed', wraps=PRE.seed) if seeded else \
                    mock.patch.object(PRE, 'seed', return_value=False) as seed:
                trees.append(PRE.snapshot(self.root, work, self.env, self.env, work / '.git/index'))
                self.assertEqual(seed.call_count, 1)
        self.assertEqual(trees[0], trees[1])
        for seeded in (True, False):
            self.assertTrue((self.root.parent / f'work-{seeded}/.git/objects/info/alternates').is_file())


class RustcDiagnostics(unittest.TestCase):
    def test_rustc_searches_only_three_lines_before_a_separator(self):
        # The arrow must fall within the three lines allowed.
        cases = [('note\nmore note\n   --> here.rs:1:2\n    --> later.rs:1:1\n', 'here.rs:1:2'),
                 ('note\nmore note\nyet more note\n   --> later.rs:1:1\n', None),
                 (' \n   --> later.rs:1:1\n', None),
                 ('warning[unused]: unused\n   --> later.rs:1:1\n', None),
                 ('error: could not compile `leaf` (lib) due to 1 previous error\n   --> later.rs:1:1\n', None),
                 ('error[invalid]: not a rustc header\n   --> later.rs:1:1\n', None)]
        for lines, place in cases:
            with self.subTest(lines=lines):
                diagnostic = PRE.RustcDiagnostic()
                stream_build('error[E0308]: mismatched types\n' + lines, diagnostic.consume)
                expected = [('E0308', 'mismatched types', place)] if place else []
                self.assertEqual(list(diagnostic.errors), expected)


class CloseBudgets(unittest.TestCase):
    G = 1_000_000_000
    BINARY = 'leaf::suite'

    def setUp(self):
        scratch = self.enterContext(tempfile.TemporaryDirectory())
        self.repository = Path(scratch) / 'source'
        self.repository.mkdir()
        self.root = Path(scratch) / 'snapshot'
        self.tiers = self.root / 'tools/tiers'
        self.tiers.mkdir(parents=True)
        (self.tiers / 'packages.toml').write_text('')
        (self.tiers / 'layers.toml').write_text('[skein]\n"leaf::suite" = "step"\n')
        self.env = {**os.environ, 'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': os.devnull,
                    'GIT_AUTHOR_NAME': 'Fixture', 'GIT_AUTHOR_EMAIL': 'fixture@example.test',
                    'GIT_COMMITTER_NAME': 'Fixture', 'GIT_COMMITTER_EMAIL': 'fixture@example.test'}
        self.enterContext(mock.patch.object(subprocess, 'Popen', side_effect=self.git_only))
        self.log = self.enterContext(redirect_stdout(io.StringIO()))
        self.git('init', '-q')
        self.git('commit', '-qm', 'base', '--allow-empty')
        self.base = self.git('rev-parse', 'HEAD')
        self.main = self.git('commit-tree', 'HEAD^{tree}', '-p', self.base, '-m', 'new main')
        self.git('commit', '-qm', 'goal', '--allow-empty')
        self.profile = {'moves': [], 'binaries': {
            self.BINARY: self.binary(25 * self.G, 8),
            'leaf::other': self.binary(10 * self.G, 2),
            'held::suite': self.binary(65 * self.G, 10),
            'future::suite': self.binary(110 * self.G, 80, commit=self.main),
        }}
        self.profile['binaries'][self.BINARY]['counts'][self.main] = 50 * self.G
        # The allowance's own rules; the close's margin and warning have tests of their own.
        self.enterContext(mock.patch.object(PRE, 'CLOSE_MARGIN', 0))
        self.enterContext(mock.patch.object(PRE, 'CLOSE_BUDGETS_WARN', False))
        self.budget_table()

    def git_only(self, args, **kwargs):
        self.assertEqual(args[0], 'git')
        self.assertEqual(kwargs['cwd'], self.repository)
        return POPEN(args, **kwargs)

    def git(self, *args, content=None):
        return subprocess.run(('git', *args), cwd=self.repository, env=self.env, input=content,
                              capture_output=True, text=True, check=True).stdout.strip()

    def binary(self, instructions, cpu, *, commit=None):
        return dict(tree='skein', layer='step', cpu_s=cpu, counts={commit or self.base: instructions})

    def publish(self, commits=None, profiles=None):
        data = dict(version=1, commits=commits or [self.base, self.main], profiles=profiles or {'default': self.profile})
        blob = self.git('hash-object', '-w', '--stdin', content=json.dumps(data))
        tree = self.git('mktree', content=f'100644 blob {blob}\tcounts.json\n')
        commit = self.git('commit-tree', tree, '-m', 'published counts')
        self.git('update-ref', 'refs/temper/counts', commit)

    def budget_table(self, ceiling=200 * G, moves='', accepted=''):
        (self.tiers / 'budgets.toml').write_text(
            f'[gate.default.skein.step]\ninstructions = {ceiling}\n{accepted}'
            f'[gate.default.skein.simulated]\ninstructions = {100 * self.G}\n' + moves)

    def process(self, instructions, *, binary=BINARY, kind='tests', tree='skein', layer='step'):
        return dict(binary_id=binary, kind=kind, tree=tree, layer=layer, instructions=instructions)

    def result(self, *processes, counting=True, why=None, tests=(), unobserved=(), directory=None):
        directory = directory or Path(self.enterContext(tempfile.TemporaryDirectory(dir=self.root)))
        directory.mkdir(exist_ok=True)
        (directory / 'results.json').write_text(json.dumps(dict(
            selected=len(processes) + len(tests), counting=dict(counted=counting, why=why) if counting is not None else None,
            processes=processes, tests=tests, unobserved=unobserved)))
        return directory

    def verdict(self, *runs):
        return PRE.close_budgets(self.root, self.repository, self.env, runs)

    def test_no_counts_give_no_budget_verdict(self):
        self.assertEqual(self.verdict(self.result(self.process(50 * self.G))), [])
        self.assertEqual(self.log.getvalue(), '')

    def test_a_budget_refusal_names_its_figures_in_the_hold_and_the_receipt(self):
        self.publish()
        error, = self.verdict(self.result(self.process(30 * self.G)))
        self.assertEqual(error['diagnostic'], 'budgets skein default step: +5.00%, allowance 2.00%, 100.0e9 to '
                                              '105.0e9, most leaf::suite\n')
        figure, = error['figures']
        self.assertEqual((figure['tree'], figure['layer'], figure['base'], figure['head'], figure['allowance']),
                         ('skein', 'step', 100 * self.G, 105 * self.G, 2 * self.G))
        self.assertEqual(figure['binaries'], [{'binary': 'leaf::suite', 'growth': 5 * self.G}])
        with redirect_stderr(io.StringIO()) as err:
            PRE.finish('tree', 'b' * 40, [error], self.root, {}, 'close', [], ['head'])
        self.assertEqual(err.getvalue(), error['diagnostic'])
        receipt = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_text())
        self.assertEqual(receipt['verdict'], 'refused')
        entry, = receipt['failures']
        self.assertEqual(entry['figures'], [figure])
        self.assertIn('instruction growth over allowance', entry['detail'])

    def test_while_budgets_warn_a_refusal_is_a_warning(self):
        self.publish()
        with mock.patch.object(PRE, 'CLOSE_BUDGETS_WARN', True):
            self.assertEqual(self.verdict(self.result(self.process(30 * self.G))), [])
        self.assertIn('budgets: past the allowance at close, a warning while budgets warn:\n'
                      'skein default step: instruction growth over allowance', self.log.getvalue())

    def test_repository_step_does_not_affect_close_instruction_judgement(self):
        step, checks = 'fabrig-boundary::repository', 'fabrig-boundary::sizes'
        for binary, count in ((step, 500 * self.G), (checks, 25 * self.G)):
            self.profile['binaries'][binary] = dict(self.binary(count, 10), tree='repository', layer='checks')
        self.publish()  # The old publication included the step in checks.
        check = self.process(30 * self.G, binary=checks, tree='repository', layer='checks')
        for layer in ('repository-step', 'checks'):
            with self.subTest(layer=layer):
                step_process = self.process(None, binary=step, tree='repository', layer=layer)
                measured = self.result(check, step_process)
                uncounted = self.result(step_process, counting=False, why='no counter')
                error, = self.verdict(measured, uncounted)
                figure, = error['figures']
                self.assertEqual((figure['tree'], figure['layer'], figure['base'], figure['head']),
                                 ('repository', 'checks', 25 * self.G, 30 * self.G))
                self.assertEqual(figure['binaries'], [dict(binary=checks, growth=5 * self.G)])

    def test_the_fuzzy_profile_is_judged_by_its_own_counts(self):
        self.publish(profiles={'default': self.profile, 'fuzzy': json.loads(json.dumps(self.profile))})
        focused, fuzzy = self.result(self.process(25 * self.G)), self.result(self.process(30 * self.G))
        error, = PRE.close_budgets(self.root, self.repository, self.env, {'default': [focused], 'fuzzy': [fuzzy]})
        self.assertIn('skein fuzzy step: instruction growth over allowance', error['log'])
        self.assertNotIn('skein default step', error['log'])
        self.assertTrue(error['diagnostic'].startswith('budgets skein fuzzy step: +5.00%'))
        self.assertEqual(error['figures'][0]['profile'], 'fuzzy')

    def test_a_profile_main_never_counted_gives_no_verdict_of_its_own(self):
        self.publish()
        self.assertEqual(PRE.close_budgets(self.root, self.repository, self.env,
                                           {'default': [self.result(self.process(25 * self.G))],
                                            'fuzzy': [self.result(self.process(30 * self.G))]}), [])
        self.assertIn("budgets: no fuzzy counts in main's published counts; no fuzzy verdict at close",
                      self.log.getvalue())

    def test_growth_within_the_margin_warns_and_past_it_refuses(self):
        self.publish()
        self.enterContext(mock.patch.object(PRE, 'CLOSE_MARGIN', 0.03))
        # leaf::suite's base is 25e9 of a 100e9 layer; the allowance is 2e9 and the margin 3e9.
        self.assertEqual(self.verdict(self.result(self.process(29 * self.G))), [])
        self.assertIn('by less than its 3% margin, a warning', self.log.getvalue())
        error, = self.verdict(self.result(self.process(31 * self.G)))
        self.assertIn('instruction growth over allowance', error['log'])

    def test_selected_absence_of_counts_is_not_read_again(self):
        data, _ = PRE.close_counts(self.repository, self.env)
        self.assertIsNone(data)
        self.publish()
        runs = [self.result(self.process(30 * self.G))]
        self.assertEqual(PRE.close_budgets(self.root, self.repository, self.env, runs, published=data), [])
        self.assertEqual(self.log.getvalue(), '')

    def test_tree_without_head_has_no_budget_baseline(self):
        self.publish()
        self.git('symbolic-ref', 'HEAD', 'refs/heads/unborn')
        error, = self.verdict(self.result(self.process(30 * self.G)))
        self.assertIn('source checkout has no commit', error['broke'])

    def test_stale_base_breaks_budget_evaluation(self):
        self.publish([self.main])
        error, = self.verdict(self.result(self.process(25 * self.G)))
        self.assertIn("older than main's last twenty landings; update from main and close again", error['broke'])

    def test_one_uncounted_step_warns_once_and_suppresses_red(self):
        self.publish()
        red = self.result(self.process(30 * self.G))
        off = self.result(self.process(None, binary='leaf::other'), counting=False, why='perf_event_paranoid is 3')
        self.assertEqual(self.verdict(red, off), [])
        self.assertEqual(self.log.getvalue(),
                         'budgets: no verdict at close, instruction counts unavailable: perf_event_paranoid is 3\n')

    def test_one_missing_counter_suppresses_red(self):
        self.publish()
        run = self.result(self.process(30 * self.G), self.process(None, binary='leaf::other'))
        self.assertEqual(self.verdict(run), [])
        self.assertIn('leaf::other has no instruction count', self.log.getvalue())

    def test_at_the_allowance_with_an_incomplete_binary(self):
        self.publish()
        partial = (dict(binary_id='leaf::other', outcome='starved', process=1),)
        run = self.result(self.process(27 * self.G), self.process(50 * self.G, binary='leaf::other'), tests=partial)
        self.assertEqual(self.verdict(run), [])
        self.assertIn(f'within instruction budgets at close (base {self.base[:10]})', self.log.getvalue())

    def test_growth_combines_whole_runs_and_names_each_red_layer(self):
        self.publish()
        first = self.result(self.process(26 * self.G), self.process(2 * self.G, kind='fresh'),
                            self.process(50 * self.G, kind='reference'), self.process(None, kind='empty'))
        second = self.result(self.process(11 * self.G, binary='leaf::other'),
                             self.process(2 * self.G, binary='jig::world', tree='jig', layer='domain'))
        error, = self.verdict(first, second)
        self.assertEqual(error['name'], 'budgets')
        lines = error['log'].splitlines()
        self.assertIn('jig default domain: instruction growth over allowance, 0 at base, 2000000000 at head', lines[0])
        self.assertIn('skein default step: instruction growth over allowance, 100000000000 at base, '
                      '104000000000 at head, growth 4.00%, allowance 2000000000 instructions', lines[2])
        self.assertEqual(lines[3:5], ['  leaf::suite: +3000000000 instructions', '  leaf::other: +1000000000 instructions'])
        self.assertEqual(lines[-1], module(HERE.parent / 'tiers/cpu.py').REPAIR_LINE)

    def test_ceiling_only_refuses_when_base_was_within(self):
        self.publish()
        run = self.result(self.process(26 * self.G))
        self.budget_table(100 * self.G)
        error, = self.verdict(run)
        self.assertIn('over instruction ceiling 100000000000', error['log'])
        self.assertIn('100000000000 at base, 101000000000 at head, growth 1.00%, allowance 2000000000', error['log'])
        self.budget_table(99 * self.G)
        self.assertEqual(self.verdict(run), [])

    def test_accepted_level_passes_growth_up_to_it(self):
        self.publish()
        self.budget_table(accepted=f'accepted_instructions = {105 * self.G}\n')
        self.assertEqual(self.verdict(self.result(self.process(30 * self.G))), [])
        error, = self.verdict(self.result(self.process(31 * self.G)))
        self.assertIn('100000000000 at base, 106000000000 at head, growth 6.00%, allowance 5000000000', error['log'])

    def test_accepted_level_raises_the_close_limit_above_the_ceiling(self):
        self.publish()
        self.budget_table(100 * self.G + 1, accepted=f'accepted_instructions = {101 * self.G}\n')
        self.assertEqual(self.verdict(self.result(self.process(25 * self.G + 2))), [])
        self.assertEqual(self.verdict(self.result(self.process(26 * self.G))), [])
        error, = self.verdict(self.result(self.process(26 * self.G + 1)))
        self.assertIn('over accepted instruction level 101000000000', error['log'])

    def test_credit_counts_only_new_moves_and_uses_the_base_binaries(self):
        run = self.result(self.process(28 * self.G))
        for amount in ('', 'instructions = 1000000000\n'):
            with self.subTest(explicit=bool(amount)):
                self.profile['moves'] = []
                self.publish()
                self.budget_table(moves='[[gate.default.moves]]\nfrom = "skein.simulated"\nto = "skein.step"\n'
                                  'cpu_s = 0.2\nwhy = "lower the fixture"\n' + amount)
                self.assertEqual(self.verdict(run), [])
                move = dict(to='skein.step', cpu_s=0.2, why='lower the fixture', **{'from': 'skein.simulated'})
                if amount:
                    move['instructions'] = self.G
                self.profile['moves'] = [move]
                self.publish()
                error, = self.verdict(run)
                self.assertIn('growth 3.00%, allowance 2000000000 instructions', error['log'])

    @staticmethod
    def selected_packages(command):
        return [command[i + 1] for i, arg in enumerate(command) if arg == '-p']

    def run_close(self, fake_run, *, dependencies=None, selected=('leaf',), quiet=(), formatted=(), completed_goal=True):
        dependencies = {'leaf': ()} if dependencies is None else dependencies
        packages, paths = [], []
        for name, deps in dependencies.items():
            directory = self.root / 'skein' / name
            source = directory / 'tests/suite.rs'
            targets = [] if name in quiet else [dict(name='suite', kind=['test'], test=True, src_path=str(source))]
            packages.append(dict(name=name, id=name, manifest_path=str(directory / 'Cargo.toml'), targets=targets,
                                 dependencies=[{'path': str(directory.parent / dep)} for dep in deps]))
            if name in selected:
                path = directory / 'src/lib.rs' if name in quiet else source
                paths.append(str(path.relative_to(self.root)))
        target = self.repository / 'target'
        metadata = dict(packages=packages, workspace_members=list(dependencies), target_directory=str(target))
        errors = []
        with mock.patch.object(PRE, 'run', side_effect=fake_run) as run, \
             mock.patch.object(PRE, 'format_changes', return_value=list(formatted)), \
             mock.patch.object(PRE, 'baselines', return_value=(0, [])), \
             mock.patch.object(PRE, 'metadata', return_value=metadata), \
             mock.patch.object(PRE, 'citations', return_value=(0, [])), \
             mock.patch.object(PRE, 'outward', return_value=(0, [])):
            PRE.workspace_checks(self.root, paths, 'tree', self.env, errors, {},
                                 completed_goal=completed_goal, counts_source=(self.repository, self.env))
        commands = [call.args[0] for call in run.call_args_list]
        return errors, commands

    def close(self, fake_run, *, completed_goal=True):
        errors, commands = self.run_close(fake_run, completed_goal=completed_goal)
        if completed_goal:
            self.assertEqual(len(commands), 2)
            for command, profile in zip(commands, ('default', 'fuzzy')):
                self.assertEqual(command[:2], [str(PRE.TIERS / 'one-process'), '--out'])
                self.assertEqual(Path(command[2]).parent.parent, self.repository / 'target')
                self.assertFalse(Path(command[2]).parent.exists())
                self.assertEqual(command[3:], [profile, '--offline', '--locked', '--no-tests=warn',
                                               '-p', 'leaf', '-E',
                                               'default() & (((package(=leaf)) & ((kind(test) & binary(=suite)))))'])
        else:
            self.assertEqual(commands, [])
        return errors

    def failed_profiles(self, focused, fuzzy, *, result_bound=None, expected_bound=512):
        def fake(command, *_args, **_kwargs):
            cases = focused if 'default' in command else fuzzy
            tests = [dict(binary_id=binary, test_name=name, outcome='failed') for binary, name in cases]
            self.result(tests=tests, directory=Path(command[2]))
            return 100, 'test failure\n'

        packages = tuple(dict.fromkeys(binary.split('::')[0] for binary, _ in focused + fuzzy))
        with mock.patch.object(PRE, 'close_budgets') as budgets:
            errors, commands = self.run_close(fake, dependencies=dict.fromkeys(packages, ()), selected=packages)
        self.assertEqual([[arg for arg in command if arg in ('default', 'fuzzy')] for command in commands],
                         [['default'], ['fuzzy']])
        for command in commands:
            self.assertNotIn('--fail-fast', command)
            self.assertEqual(self.selected_packages(command), list(packages))
        budgets.assert_not_called()
        wanted = [f'test {binary} {name}' for binary, name in focused + fuzzy]
        self.assertEqual([error['name'] for error in errors], wanted)
        env = {'TEMPER_CLOSE_REFUSAL': '3', 'TEMPER_JOB': str(self.root)}
        if result_bound is not None:
            env['TEMPER_CLOSE_RESULT_BYTES'] = result_bound
        with redirect_stderr(io.StringIO()):
            self.assertEqual(PRE.finish('b' * 40, 'c' * 40, errors, self.root, env, 'close', (), ['a' * 40]), 3)
        record = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_bytes())
        self.assertEqual(record['failures'], [{'name': label, 'class': 'new',
                                              'key': {'kind': 'test', 'binary': binary, 'test': name}}
                                             for label, (binary, name) in zip(wanted, focused + fuzzy)])
        refusal = (self.root / 'result.json').read_bytes()
        self.assertLessEqual(len(refusal), expected_bound)
        if expected_bound > 512:
            self.assertGreater(len(refusal), 512)
        return wanted, json.loads(refusal)['refused']

    def test_close_fits_nine_failing_tests_to_the_negotiated_bound(self):
        packages = ('temper-engine-domain-world', 'temper-worker-domain-world')
        cases = [(f'{packages[i % 2]}::suite', f'forge_routes::goal_closes::rule_{i:02d}') for i in range(9)]
        for limit in ('8192', None, 'abc', '100', '1_000', ' 8192'):
            with self.subTest(limit=limit):
                large = limit == '8192'
                wanted, refusal = self.failed_profiles(cases[:5], cases[5:], result_bound=limit,
                                                       expected_bound=8192 if large else 512)
                if large:
                    self.assertEqual(refusal['failures'], wanted)
                    self.assertNotIn('more', refusal)
                else:
                    self.assertEqual(refusal['failures'], wanted[:4])
                    self.assertEqual(refusal['more'], 5)

    def test_close_refuses_with_both_packages_and_the_fuzzy_failure(self):
        wanted, refusal = self.failed_profiles([('leaf::suite', 'a'), ('other::suite', 'b')], [('leaf::suite', 'fuzzy::c')])
        self.assertEqual(refusal['failures'], wanted)
        self.assertNotIn('more', refusal)

    def test_close_keeps_all_failures_in_the_record_past_the_refusal_bound(self):
        focused = [(f'{package}::suite', f'case_{i:02d}') for i in range(15) for package in ('leaf', 'other')]
        wanted, refusal = self.failed_profiles(focused, [('leaf::suite', 'fuzzy::c')])
        self.assertEqual(refusal['failures'], wanted[:11])
        self.assertEqual(refusal['more'], len(wanted) - 11)

    def test_close_record_keeps_a_broken_focused_run_before_a_fuzzy_failure(self):
        def fake(command, *_args, **_kwargs):
            if 'default' in command:
                return 1, 'unexpected exit\n'
            self.result(tests=[dict(binary_id=self.BINARY, test_name='fuzzy::c', outcome='failed')],
                        directory=Path(command[2]))
            return 100, ''

        errors = self.close(fake)
        with redirect_stderr(io.StringIO()):
            self.assertEqual(PRE.finish('tree', None, errors, self.root, {}, 'close', (), ['head']), 1)
        record = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_bytes())
        self.assertEqual(record['verdict'], 'refused')
        self.assertEqual([(entry['class'], entry['name']) for entry in record['failures']],
                         [('broke', 'check focused tests'), ('new', 'test leaf::suite fuzzy::c')])

    def test_build_check_names_every_located_error_in_order(self):
        tools = 'temper/crates/temper-engine-service-vocabulary/src/tests/tools.rs'
        world = 'jig/tests/one-process/src/world.rs:167:56'
        branch = 'temper/crates/temper-engine-domain-forge/src/domain/copy_branch.rs:972:1'
        moves = 'jig/crates/jig-domain-tasks/src/tests/holder_moves.rs:165:16'
        missing = 'cannot find module or crate `jig_domain_tasks` in this scope'
        field = 'no field `core` on type `jig_test_domain::Limits`'
        items = 'items after a test module'
        initializer = 'missing field `each` in initializer of `jig_domain_contract::ops::Word`'

        def rendered(header, place, indent, source, marker, help_text=''):
            line = place.rsplit(':', 2)[1]
            help_line = f'    = help: {help_text}\n' if help_text else ''
            return f'{header}\n{indent}--> {place}\n    |\n{line} |     {source}\n    |  ^^^^ {marker}\n{help_line}\n'

        def unresolved(site, indent):
            return rendered(f'error[E0433]: {missing}', f'{tools}:{site}', indent,
                            'let x = jig_domain_tasks::open();', 'use of unresolved module',
                            'consider importing this module')

        first = unresolved('313:86', '   ')
        text = (first + unresolved('316:29', '    ') + unresolved('315:33', '   ')
                + rendered('warning: unused import', 'jig/tests/one-process/src/world.rs:21:7', '   ',
                           'use jig_test_domain::Limits;', 'unused import')
                + 'error: could not compile `temper-engine-service-vocabulary` (lib test) due to 3 previous errors\n'
                + first
                + rendered(f'error[E0609]: {field}', world, '   ', 'let core = limits.core;', 'unknown field')
                + 'error: could not compile `jig-one-process` (lib test) due to 1 previous error\n'
                + 'warning: build failed, waiting for other jobs to finish...\n'
                + rendered(f'error: {items}', branch, '    ', 'mod tests {', 'test module starts here')
                + rendered(f'error[E0063]: {initializer}', moves, '   ', 'let word = Word {', 'missing `each`'))

        def fake(_command, *_args, output, **_kwargs):
            return 101, stream_build(text, output)

        errors, commands = self.run_close(fake, quiet=('leaf',))
        self.assertEqual([command[:2] for command in commands], [['cargo', 'check']])
        names = [f'build check: rustc E0433 {tools}:{site}: {missing}' for site in ('313:86', '316:29', '315:33')]
        names += [f'build check: rustc E0609 {world}: {field}', f'build check: rustc {branch}: {items}',
                  f'build check: rustc E0063 {moves}: {initializer}']
        self.assertEqual([(error['name'], PRE.failure_class(error), error['key']) for error in errors],
                         [(name, 'new', None) for name in names])
        hold = f'rustc E0433 {tools}:313:86: cannot find module or crate `jig_domain_t\n'
        self.assertEqual(errors[0]['diagnostic'], hold)
        self.assertTrue(errors[0]['log'].endswith('    |  ^^^^ missing `each`\n'))
        self.assertEqual([(error['log'], error.get('diagnostic')) for error in errors[1:]],
                         [('', None)] * (len(names) - 1))

        head, tree, base, counts = ('a' * 40, 'b' * 40, 'c' * 40, 'd' * 40)
        for bound, kept, omitted in [(512, names[:1], {'more': 5}), (8192, names, {})]:
            env = {'TEMPER_CLOSE_REFUSAL': '3', 'TEMPER_JOB': str(self.root), 'TEMPER_CLOSE_RESULT_BYTES': str(bound)}
            with self.subTest(bound=bound), redirect_stdout(io.StringIO()) as summary, redirect_stderr(io.StringIO()) as err:
                self.assertEqual(PRE.finish(tree, base, errors, self.root, env, 'close', (), [head], counts_ref=counts), 3)
                self.assertEqual(err.getvalue(), hold)
                text = summary.getvalue()
                self.assertLessEqual(len(text.encode()), 8192)  # The summary's cap.
                self.assertTrue(text.endswith(names[0] + '\n' + errors[0]['log'] + '\n'.join(names[1:]) + '\n' + hold))
                self.assertEqual(text.encode()[-128:], hold.encode())
                result = (self.root / 'result.json').read_bytes()
                expected = {'refused': dict(head=head, tree=tree, base=base, counts=counts, failures=kept, **omitted)}
                self.assertEqual(result, (json.dumps(expected, separators=(',', ':')) + '\n').encode('ascii'))
                self.assertLessEqual(len(result), bound)
        record = json.loads((self.root / 'target/temper/goal-close-pre-pr.json').read_bytes())
        self.assertEqual(record['failures'], [{'name': name, 'class': 'new', 'key': None} for name in names])

    def test_build_check_keeps_its_fallback_without_located_errors(self):
        cases = [('error[E0601]: `main` function not found\n\nFor more information, try rustc --explain E0601.\n',
                  'build check: rustc E0601: `main` function not found', 'rustc E0601: `main` function not found\n'),
                 ('error: linking with `cc` failed: exit status: 1\n', 'build check', None)]
        for header, name, hold in cases:
            text = header + 'error: could not compile `leaf` (lib) due to 1 previous error\n'

            def fake(_command, *_args, output, **_kwargs):
                return 101, stream_build(text, output)

            with self.subTest(name=name):
                errors, _ = self.run_close(fake, quiet=('leaf',))
                error, = errors
                self.assertEqual((error['name'], error['log'], error.get('diagnostic')), (name, text, hold))

    def listing_failure(self, packages, output, *, code='E0308', long=False, extra=''):
        text = f'error[{code}]: fixture compiler error\n  --> {packages[0]}.rs:8:2\n' + extra
        text += ''.join(f'error: could not compile `{name}` (lib) due to 1 previous error\n' for name in packages)
        if long:
            text += 'other build output\n' * 100
        text += 'one-process: nextest listing exited with 101\n'
        return 2, stream_build(text, output)

    def test_close_retries_a_build_without_the_failed_package_and_its_consumer(self):
        def fake(command, *_args, output, **_kwargs):
            if 'leaf' in self.selected_packages(command):
                return self.listing_failure(('leaf',), output, extra='error: requires a name\n   --> leaf.rs:9:3\n')
            self.result(directory=Path(command[2]))
            return 0, ''

        errors, commands = self.run_close(fake, dependencies=dict(leaf=(), middle=('leaf',), other=()),
                                         selected=('leaf', 'middle', 'other'))
        self.assertEqual([arg for command in commands for arg in command if arg in ('default', 'fuzzy')],
                         ['default', 'default', 'fuzzy'])
        first, again, fuzzy = commands
        self.assertEqual(len({command[2] for command in commands}), 3)
        self.assertEqual(self.selected_packages(first), ['leaf', 'middle', 'other'])
        for command in (again, fuzzy):
            self.assertEqual(self.selected_packages(command), ['other'])
            self.assertEqual(command[-1], 'default() & (((package(=other)) & ((kind(test) & binary(=suite)))))')
        self.assertEqual([error['name'] for error in errors],
                         ['build: rustc E0308 leaf.rs:8:2: fixture compiler error',
                          'build: rustc leaf.rs:9:3: requires a name'])
        build, additional = errors
        self.assertIn('error: could not compile `leaf` (lib) due to 1 previous error\n', build['log'])
        self.assertTrue(build['log'].endswith('left out, unbuilt: leaf, middle\n'))
        self.assertEqual((additional['log'], additional['key'], additional.get('diagnostic')), ('', None, None))

    def test_close_retries_listings_over_the_remaining_targets(self):
        # Dependency traversal also crosses bridges whose tests were not selected.
        deps = dict(leaf=(), middle=('leaf',), bridge=('middle',), top=('bridge',), spare=(), other=(), late=())
        attempts = iter([('leaf', 'E0004'), ('spare', 'E0308'), None, ('late', 'E0502'), None])

        def fake(command, *_args, output, **_kwargs):
            out = Path(command[2])
            self.assertFalse(out.exists())
            out.mkdir()
            if attempt := next(attempts):
                package, code = attempt
                # The same diagnostic across attempts counts once per profile, not once per close.
                shared = 'error[E0601]: missing main\n  --> shared.rs:2:1\n'
                return self.listing_failure((package,), output, code=code, long=package == 'leaf', extra=shared)
            self.result(directory=out)
            return 0, ''

        with mock.patch.object(PRE, 'close_budgets') as budgets:
            errors, commands = self.run_close(fake, dependencies=deps,
                                             selected=('leaf', 'middle', 'top', 'spare', 'other', 'late'))
        budgets.assert_not_called()
        self.assertEqual([(command[3], self.selected_packages(command)) for command in commands],
                         [('default', ['late', 'leaf', 'middle', 'other', 'spare', 'top']),
                          ('default', ['late', 'other', 'spare']),
                          ('default', ['late', 'other']), ('fuzzy', ['late', 'other']), ('fuzzy', ['other'])])
        self.assertEqual(len({command[2] for command in commands}), 5)
        for command in commands:
            for name in deps:
                self.assertEqual(f'package(={name})' in command[-1], name in self.selected_packages(command))
        self.assertEqual([error['name'] for error in errors],
                         ['build: rustc E0004 leaf.rs:8:2: fixture compiler error',
                          'build: rustc E0601 shared.rs:2:1: missing main',
                          'build: rustc E0308 spare.rs:8:2: fixture compiler error',
                          'build fuzzy: rustc E0502 late.rs:8:2: fixture compiler error',
                          'build fuzzy: rustc E0601 shared.rs:2:1: missing main'])
        self.assertIn('left out, unbuilt: leaf, middle, spare, top', errors[0]['log'])
        self.assertIn('left out, unbuilt: late', errors[3]['log'])
        with redirect_stderr(io.StringIO()) as err:
            self.assertEqual(PRE.finish('tree', None, errors, self.root, {}, 'close', (), ['head']), 1)
        self.assertEqual(err.getvalue(), 'rustc E0004 leaf.rs:8:2: fixture compiler error\n')

    def test_close_listing_stops_without_a_new_workspace_package(self):
        cases = [(('leaf',), []),
                 (('registry-only', 'other'), ['build: rustc E0308 registry-only.rs:8:2: fixture compiler error'])]
        for packages, additional in cases:
            with self.subTest(packages=packages):
                attempts = iter([('leaf',), packages])

                def fake(command, *_args, output, **_kwargs):
                    if 'default' in command:
                        return self.listing_failure(next(attempts), output)
                    self.result(directory=Path(command[2]))
                    return 0, ''

                errors, commands = self.run_close(fake, dependencies=dict(leaf=(), other=()), selected=('leaf', 'other'))
                self.assertEqual([self.selected_packages(command) for command in commands],
                                 [['leaf', 'other'], ['other'], ['other']])
                self.assertEqual([error['name'] for error in errors],
                                 ['build: rustc E0308 leaf.rs:8:2: fixture compiler error'] + additional)
                log = errors[0]['log']
                self.assertEqual(log.count('one-process: nextest listing exited with 101'), 2)
                for name in packages:
                    self.assertIn(f'error: could not compile `{name}`', log)
                self.assertTrue(log.endswith('left out, unbuilt: leaf\n'))
                self.assertIn('fuzzy', commands[-1])

    def test_close_continues_after_format_helper_and_check_failures(self):
        (self.tiers / 'packages.toml').write_text('''[test-binaries]
leaf = [{package = "fixture", bin = "bad"}]
middle = [{package = "fixture", bin = "bad"}]
other = [{package = "fixture", bin = "good"}]
''')

        rendered = 'error[E0308]: mismatched types\n  --> shared.rs:2:1\n'
        helper_log, check_log = rendered + 'bad helper\n', rendered + 'bad check\n'

        def fake(command, *_args, output, **_kwargs):
            if command[:2] == ['cargo', 'build']:
                return (101, stream_build(helper_log, output)) if command[-1] == 'bad' else (0, '')
            if command[:2] == ['cargo', 'check']:
                return 101, stream_build(check_log, output)
            self.result(directory=Path(command[2]))
            return 0, ''

        with mock.patch.object(PRE, 'close_budgets') as budgets:
            errors, commands = self.run_close(fake, dependencies=dict(leaf=(), middle=(), other=(), quiet=()),
                                             selected=('leaf', 'middle', 'other', 'quiet'), quiet=('quiet',),
                                             formatted=[PRE.failure('format', 'diff')])
        budgets.assert_not_called()
        self.assertEqual([command[-1] for command in commands[:3]], ['bad', 'good', 'quiet'])
        self.assertEqual([self.selected_packages(command) for command in commands[3:]], [['other'], ['other']])
        name = 'build check: rustc E0308 shared.rs:2:1: mismatched types'
        self.assertEqual([(error['name'], error['log']) for error in errors],
                         [('format', 'diff\n'), (name, helper_log), (name, check_log)])

    def test_empty_selection_passes_even_without_a_counting_decision(self):
        self.publish()

        def empty(command, *_args, **_kwargs):
            directory = Path(command[2])
            self.assertFalse(directory.exists())
            self.result(counting=None, directory=directory)
            return 0, 'warning: no tests to run\n'

        self.assertEqual(self.close(empty), [])
        self.assertNotIn('instruction counts unavailable', self.log.getvalue())

    def test_close_test_runs_without_a_verdict_break(self):
        cases = [
            (2, 'other listing error', None, 'exit 2'),
            (1, 'unexpected exit', '{"tests":[]}', 'exit 1'),
            (0, '', None, 'results.json:'),
            (100, '', None, 'results.json:'),
            (100, '', '{bad json}', 'results.json:'),
            (100, '', '{"tests":[]}', 'exit 100 without a failed or crashed test'),
        ]
        for code, log, results, detail in cases:
            def fake(command, *_args, **_kwargs):
                directory = Path(command[2])
                if 'fuzzy' in command:
                    self.result(directory=directory)
                    return 0, ''
                if results is not None:
                    directory.mkdir()
                    (directory / 'results.json').write_text(results)
                return code, log

            with self.subTest(code=code, log=log, results=results):
                errors = self.close(fake)
                self.assertEqual(PRE.outcome(PRE.failure_groups(errors)), 'broke')
                error, = errors
                self.assertIn(detail, error['broke'])

    def test_close_listing_keeps_its_fallback_without_located_errors(self):
        ending = 'one-process: nextest listing exited with 101\n'
        cargo = 'error: could not compile `registry-only` (lib) due to 1 previous error\n'
        plain = 'error: linking with `cc` failed: exit status: 1\n'
        cases = [('', ending), (plain + cargo, plain),
                 (plain + 'error[E0601]: `main` function not found\n' + cargo,
                  'rustc E0601: `main` function not found\n')]
        for headers, hold in cases:
            def fake(command, *_args, output, **_kwargs):
                if 'default' in command:
                    return 2, stream_build(headers + ending, output)
                self.result(directory=Path(command[2]))
                return 0, ''

            with self.subTest(headers=headers):
                error, = self.close(fake)
                self.assertEqual((error['name'], error['log'], error['diagnostic']), ('build', headers + ending, hold))

    def test_close_uses_source_ref_and_only_judges_successful_focused_runs(self):
        self.publish()

        def fake(command, *_args, **_kwargs):
            failed = status == 100 and 'default' in command
            tests = [dict(binary_id=self.BINARY, test_name='example', outcome='failed')] if failed else []
            self.result(self.process(30 * self.G), tests=tests, directory=Path(command[2]))
            return 100 if failed else 0, 'fixture\n'

        self.assertEqual(self.close(fake, completed_goal=False), [])
        status = 100
        error, = self.close(fake)
        self.assertEqual(error['name'], 'test leaf::suite example')
        self.assertNotIn('broke', error)
        status = 0
        error, = self.close(fake)
        self.assertEqual(error['name'], 'budgets')


class Gate(unittest.TestCase):
    def test_complete_candidate_decides_scope(self):
        self.assertEqual(GATE.route(set()), 'full')
        self.assertEqual(GATE.route({'.temper/hooks/deliver', 'tools/pre-pr/workspace.py'}), 'checker')
        self.assertEqual(GATE.route({'.temper/hooks/close', 'tools/pre-pr/pre_pr.py'}), 'checker')
        self.assertEqual(GATE.HOOKS, PRE.HOOKS)
        self.assertEqual(GATE.route({'.temper/hooks/deliver', 'src/lib.rs'}), 'mixed')
        self.assertEqual(GATE.route({'docs/guide.md'}), 'classify')
        self.assertEqual(GATE.route({'tools/tiers/cpu.py', 'tools/tiers/one-process', 'tools/tiers/README.md'}), 'tooling')
        for product in ('tools/tiers/budgets.toml', 'tools/tiers/fixtures/one-process/tests.rs'):
            self.assertEqual(GATE.route({'tools/tiers/cpu.py', product}), 'classify', product)

    def test_tooling_runs_the_suites_beside_it_unless_tests_read_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ('tools/example/rules.py', 'tools/example/test_rules.py', 'tools/example/test_more.py',
                         'tools/lonely/tool.py', 'tools/read/x.py', 'tools/read/test_x.py'):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).touch()
            (root / 'tools/pre-pr').mkdir(parents=True)
            (root / 'tools/pre-pr/pre_pr.py').write_bytes((HERE / 'pre_pr.py').read_bytes())
            declarations = root / '.config/gate/read-by-tests.txt'
            declarations.parent.mkdir(parents=True)
            declarations.write_text('tools/read/* pkg::t\n')
            for paths, status, commands in [
                    (b'tools/example/rules.py\0', 0, [['python3', '-I', '-B', 'tools/example/test_more.py'],
                                                     ['python3', '-I', '-B', 'tools/example/test_rules.py']]),
                    (b'tools/lonely/tool.py\0', 1, []),
                    (b'tools/read/x.py\0', 1, [])]:
                with self.subTest(paths=paths):
                    execute = mock.Mock(return_value=subprocess.CompletedProcess([], 0))
                    with mock.patch.object(subprocess, 'check_output', return_value=paths), redirect_stdout(io.StringIO()):
                        self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), status)
                    self.assertEqual([call.args[0] for call in execute.call_args_list], commands)

    def test_declared_docs_classify_with_or_without_readers(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'tools/pre-pr').mkdir(parents=True)
            (root / 'tools/pre-pr/pre_pr.py').write_bytes((HERE / 'pre_pr.py').read_bytes())
            declarations = root / '.config/gate/read-by-tests.txt'
            declarations.parent.mkdir(parents=True)
            data = {'packages': [], 'workspace_members': []}
            paths = ['docs/x.md']
            for entry in ('docs/x.md', 'docs/x.md pkg::t'):
                with self.subTest(entry=entry):
                    declarations.write_text(entry + '\n')
                    self.assertEqual(PRE.code_inputs(paths, data, root), paths)
                    execute = mock.Mock()
                    answer = subprocess.CompletedProcess([], 0, json.dumps(data).encode(), b'')
                    with mock.patch.object(subprocess, 'check_output', return_value=b'docs/x.md\0'), \
                         mock.patch.object(subprocess, 'run', return_value=answer):
                        self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), 1)
                    execute.assert_not_called()

    def test_delivery_hooks_are_code_inputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = ['.temper/hooks/deliver', '.temper/hooks/finish']
            self.assertEqual(PRE.code_inputs(paths, {'packages': [], 'workspace_members': []}, root), paths)

    def test_undeclared_cargo_markdown_is_prose_for_gate_classification(self):
        paths = ['.cargo/notes.md', '.cargo/other.toml']
        data = {'packages': [], 'workspace_members': []}
        self.assertEqual(PRE.code_inputs(paths, data, HERE, globs=[]), ['.cargo/other.toml'])

    def test_finish_hook_selects_checker_tests(self):
        self.assertEqual(GATE.route({'.temper/hooks/finish'}), 'checker')
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            execute = mock.Mock(return_value=subprocess.CompletedProcess([], 0))
            with mock.patch.object(subprocess, 'check_output', return_value=b'.temper/hooks/finish\0'), \
                 redirect_stdout(io.StringIO()):
                self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), 0)
            execute.assert_called_once_with(['python3', '-I', '-B', 'tools/pre-pr/test_pre_pr.py'], cwd=root, timeout=600)

    def test_warm_hook_selects_checker_tests(self):
        path = '.temper/hooks/warm'
        suite = ['python3', '-I', '-B', 'tools/pre-pr/test_pre_pr.py']
        self.assertEqual(GATE.route({path}), 'checker')
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()):
            root = Path(tmp)
            with mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
                 mock.patch.object(PRE, 'citations', return_value=(0, [])), \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])):
                PRE.workspace_checks(root, [path], 'tree', {}, [], {})
            self.assertEqual([call.args[0] for call in run.call_args_list], [suite])
            execute = mock.Mock(return_value=subprocess.CompletedProcess([], 0))
            with mock.patch.object(subprocess, 'check_output', return_value=os.fsencode(path) + b'\0'):
                self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), 0)
            execute.assert_called_once_with(suite, cwd=root, timeout=600)

    def test_hook_config_selects_checker_tests(self):
        path = '.temper/hooks/config.toml'
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()):
            root = Path(tmp)
            self.assertEqual(PRE.code_inputs([path], {'packages': [], 'workspace_members': []}, root), [path])
            with mock.patch.object(PRE, 'run', return_value=(0, '')) as run, \
                 mock.patch.object(PRE, 'outward', return_value=(0, [])):
                PRE.workspace_checks(root, [path], 'tree', {}, [], {})
            self.assertEqual([call.args[0][3] for call in run.call_args_list],
                             ['tools/pre-pr/test_pre_pr.py', 'tools/citations/citations.py'])
            self.assertEqual(GATE.route({path}), 'checker')
            execute = mock.Mock(return_value=subprocess.CompletedProcess([], 0))
            with mock.patch.object(subprocess, 'check_output', return_value=os.fsencode(path) + b'\0'):
                self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), 0)
            execute.assert_called_once_with(['python3', '-I', '-B', 'tools/pre-pr/test_pre_pr.py'], cwd=root, timeout=600)

    def test_preflight_runs_tests_and_writes_real_outcome(self):
        for paths, status, expected in [(b'tools/pre-pr/pre_pr.py\0', 0, 0),
                                        (b'tools/pre-pr/pre_pr.py\0', 1, 2),
                                        (b'.temper/hooks/deliver\0crate/src/lib.rs\0', 0, 1)]:
            with self.subTest(paths=paths, status=status), tempfile.TemporaryDirectory() as tmp:
                execute = mock.Mock(return_value=subprocess.CompletedProcess([], status))
                root = Path(tmp)
                with mock.patch.object(subprocess, 'check_output', return_value=paths), redirect_stdout(io.StringIO()):
                    self.assertEqual(GATE.checks(root, 'base', 'head', root, execute), expected)
                execute.assert_called_once_with(['python3', '-I', '-B', 'tools/pre-pr/test_pre_pr.py'], cwd=root, timeout=600)
                if expected != 1:
                    self.assertEqual((root / 'failed-tests.txt').read_text(), 'gate::checker\n' if status else '')


if __name__ == '__main__':
    unittest.main()
