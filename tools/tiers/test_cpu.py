#!/usr/bin/env python3
"""Offline collector checks with private native fixtures (design.md, 7.4)."""

import contextlib
import copy
import io
import json
import os
from pathlib import Path
import resource
import runpy
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import tomllib
import unittest

HERE = Path(__file__).resolve().parent
CPU = runpy.run_path(str(HERE / 'cpu.py'))
REPAIR_LINE = CPU['REPAIR_LINE']

# Recorded from nextest's cancellation output (tools/tiers/design.md, 7.4).
GLOBAL_TIMEOUT_LINE = '  Cancelling due to global timeout: 1 test still running\n'


def clean_env(**fields):
    env = dict(os.environ)
    # pre-PR sets CARGO_TARGET_DIR, which would bypass the fixtures' metadata target.
    for key in ('TIERS_WRAPPER', 'TIERS_DISK_BYTES', 'CARGO_TARGET_DIR', 'CARGO_BUILD_TARGET_DIR'):
        env.pop(key, None)
    env.update(fields)
    return env


def abort(signal_number, name, kind='test abort', *, message=True):
    text = f'process aborted with signal {signal_number} ({name})'
    attribute = f' message="{text}"' if message else ''
    return f'<failure type="{kind}"{attribute}>{text}</failure>'


def setUpModule():
    global WRAPPER, SETTLEMENT_WRAPPER, COLLISION_WRAPPER
    native = tempfile.TemporaryDirectory(dir=HERE.parents[1], prefix='tiers-cpu-native-')
    unittest.addModuleCleanup(native.cleanup)
    WRAPPER = Path(native.name) / 'tiers-cpu-wrapper'
    SETTLEMENT_WRAPPER = Path(native.name) / 'cpu-settlement-fixture'
    COLLISION_WRAPPER = Path(native.name) / 'cpu-collision-fixture'
    compiler = ['cc', '-std=c11', '-O2', '-static', '-Wall', '-Wextra', '-Werror',
                str(HERE / 'cpu-wrapper.c')]
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    for arguments in (['-o', str(WRAPPER)],
                      [str(HERE / 'fixtures/cpu-settlement.c'),
                       '-Wl,--wrap=wait4,--wrap=clock_gettime,--wrap=open,--wrap=read,--wrap=lseek,--wrap=kill,--wrap=write',
                       '-o', str(SETTLEMENT_WRAPPER)],
                      [str(HERE / 'fixtures/cpu-collision.c'), '-Wl,--wrap=mkstemps',
                       '-o', str(COLLISION_WRAPPER)]):
        try:
            subprocess.run([*compiler, *arguments], check=True, stdin=subprocess.DEVNULL,
                           capture_output=True, text=True)
        except FileNotFoundError as error:
            raise RuntimeError('CPU collector tests require cc on PATH to build native fixtures') from error
        except subprocess.CalledProcessError as error:
            raise RuntimeError(f'CPU collector native fixture build failed: {error.stdout}{error.stderr}') from error
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    user_s = after.ru_utime - before.ru_utime
    system_s = after.ru_stime - before.ru_stime
    print(f'Native fixture build CPU: user {user_s:.6f}s, system {system_s:.6f}s, '
          f'total {user_s + system_s:.6f}s', flush=True)


NO_INSTRUCTION_BUDGET = dict(instructions_ceiling=None, instructions_budget=None, instructions_lowest=None,
                             main_instructions_budget=None, main_instructions_lowest=None,
                             ideal_instructions=None, instructions_growth=None)


class OneProcessTests(unittest.TestCase):
    """One-process result and caller contracts (design.md, 10.2 and 11.9)."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir=HERE.parents[1], prefix='tiers-one-summary-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.directory = self.root / 'run with spaces'
        self.run = dict(profile='default', mode='one-process', finished=True, starved=False,
                        wall_s=3.0, returncode=0, cancel_code=None, lanes=2)
        self.results = dict(profile='default', selected=2, no_tests='fail', cancelled=None,
                            layers=['step', 'io', 'simulated'], processes=[self.process(['z', 'a'])],
                            tests=[self.entry('z'), self.entry('a')], unobserved=[],
                            workspace=[dict(binary_id='pkg::suite', tree='temper', layer='simulated', listed=True)])

    def process(self, names, **fields):
        return dict(dict(binary_id='pkg::suite', kind='tests', tests=names, user_s=1.0,
                         system_s=0.5, wall_s=2.0, start_s=100.0, exit_code=0,
                         signal=None, leaked=False, tree='temper', layer='simulated'), **fields)

    def entry(self, name, **fields):
        return dict(dict(binary_id='pkg::suite', test_name=name, outcome='passed',
                         wall_s=0.25, process=0, before=[], alone=None,
                         output=None if fields.get('outcome', 'passed') == 'passed' else ''), **fields)

    def write(self):
        self.directory.mkdir(exist_ok=True)
        CPU['save'](self.directory / 'run.json', self.run)
        CPU['save'](self.directory / 'results.json', self.results)

    def summary(self, limits=None, gate=False, ledger=None, base=None):
        self.write()
        return CPU['summary'](self.directory, limits, gate=gate, ledger=ledger, base=base)

    def cli(self, *arguments):
        return subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-summary'),
                               str(self.directory), *arguments], text=True, capture_output=True,
                              stdin=subprocess.DEVNULL, timeout=10)

    def counts_case(self):
        self.results.update(layers=['step', 'domain'], selected=4,
            counting=dict(counted=True, why=None), commit='b' * 40,
            processes=[self.process(['a'], binary_id='A', layer='step', instructions=100),
                       self.process(['fresh'], binary_id='A', layer='step', kind='fresh', instructions=50),
                       self.process(['a'], binary_id='A', layer='step', kind='reference', instructions=None),
                       self.process(['b'], binary_id='B', layer='domain', instructions=None),
                       self.process(['c'], binary_id='C', layer='step', instructions=7)],
            tests=[self.entry('a', binary_id='A'), self.entry('fresh', binary_id='A', process=1),
                   self.entry('b', binary_id='B', process=3), self.entry('c', binary_id='C', process=4)],
            workspace=[dict(binary_id=binary, tree='temper', layer=layer, listed=True)
                       for binary, layer in [('A', 'step'), ('B', 'domain'), ('C', 'step')]])

    def test_counts_beside_cpu_and_printed(self):
        self.counts_case()
        result = self.summary()
        self.assertEqual([p['instructions'] for p in result['processes']], [100, 50, None, None, 7])
        self.assertEqual([r['instructions'] for r in result['layers']], [157, None])
        self.assertIsNone(result['trees'][0]['instructions'])
        self.assertTrue(all(r['main_instructions'] is None for r in result['layers'] + result['trees']))
        self.assertEqual(result['counting'], dict(counted=True, why=None))
        self.assertEqual((result['verdict'], result['over_budget'], result['warnings']), ('no budget set', [], []))
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        lines = output.getvalue().splitlines()
        for prefix, ending in [('layer temper step:', ', instructions 157'),
                               ('layer temper domain:', ', instructions none'),
                               ('tree temper:', ', instructions none'),
                               ('A process tests:', ' instructions 100'),
                               ('A process reference:', ' instructions none')]:
            self.assertTrue(next(line for line in lines if line.startswith(prefix)).endswith(ending), lines)
        self.assertNotIn('main instructions', output.getvalue())
        # Removing the uncounted binary makes the tree counted too.
        self.results['processes'][3]['instructions'] = 0
        self.assertEqual(self.summary()['trees'][0]['instructions'], 157)

    def test_repository_step_has_its_own_figures_and_does_not_raise_a_budget_red(self):
        step, checks = 'fabrig-boundary::repository', 'fabrig-boundary::sizes'
        self.results.update(counting=dict(counted=True, why=None), selected_layers=['checks'],
            processes=[self.process(['step'], binary_id=step, tree='repository', layer='repository-step',
                                    instructions=2000, wall_s=3.0, checks={'seed': 50}),
                       self.process(['check'], binary_id=checks, tree='repository', layer='checks',
                                    user_s=0.75, system_s=0.25, instructions=100, checks={'seed': 2})],
            tests=[self.entry('step', binary_id=step), self.entry('check', binary_id=checks, process=1)],
            workspace=[dict(binary_id=binary, tree='repository', layer=layer, listed=True)
                       for binary, layer in [(step, 'repository-step'), (checks, 'checks')]])
        self.limits = {'default': {'cpu_suite_s': 2},
                       'gate': {'default': {'repository': {'checks': {'cpu_s': 2}}}}}
        main = dict(ledger=7, profile='default', moves=[], budgets={}, binaries={
            checks: self.ledger_entry([1], tree='repository', layer='checks', tests={'check': [0.1]},
                                      counts=[dict(commit=None, instructions=100)], checks={'seed': 2}),
            step: self.ledger_entry([10], tree='repository', layer='checks', tests={'gone': [1]},
                                    alone={'gone': [0.1, 0.3, 0.2]}, checks={'seed': 1000},
                                    counts=[dict(commit=None, instructions=5000)]),
        })
        self.results['references'] = [dict(binary_id=step, test_name='step', why='new', cpu_s=100)]
        self.limits['gate']['default']['reasons'] = [dict(binary=step, test='step', cpu_s=1, why='legacy')]
        result = self.summary(self.limits, gate=True, ledger=main)
        self.assertEqual(result['verdict'], 'within budget')
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(result['warnings'], [])
        self.assertEqual(result['references'], [])
        self.assertEqual(result['swings'], [])
        self.assertEqual(result['checks'], {checks: {'seed': 2}})
        self.assertEqual(tuple(result['suite'][key] for key in ('cpu_s', 'user_s', 'system_s')), (1, 0.75, 0.25))
        self.assertEqual(result['suite']['tests'], 2)
        layer, = result['layers']
        tree, = result['trees']
        self.assertEqual((layer['tree'], layer['layer']), ('repository', 'checks'))
        self.assertEqual(tree['tree'], 'repository')
        for row in (layer, tree):
            self.assertEqual(tuple(row[k] for k in ('cpu_s', 'instructions', 'main_s', 'main_instructions')),
                             (1, 100, 1, 100))
        self.assertEqual(set(CPU['fold_ledger'](self.directory, result, self.limits, main)['binaries']), {checks})

        def printed(result):
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                CPU['print_summary'](result)
            return output.getvalue().splitlines()

        self.assertEqual(result['step'], dict(cpu_s=1.5, instructions=2000, wall_s=3.0))
        lines = printed(result)
        tree_index = next(i for i, line in enumerate(lines) if line.startswith('tree repository:'))
        self.assertEqual(lines[tree_index + 1], 'repository step: 1.50 CPU s, 2000 instructions, 3.00 s wall')
        self.results['processes'].insert(1, self.process(['other'], binary_id=step, tree='repository',
            layer='repository-step', kind='fresh', user_s=0.25, system_s=0.25, wall_s=1.0))
        self.results['tests'][1]['process'] = 2
        self.results['tests'].append(self.entry('other', binary_id=step, process=1))
        self.results['selected'] = 3
        result = self.summary(self.limits, gate=True, ledger=main)
        self.assertEqual(result['step'], dict(cpu_s=2.0, instructions=None, wall_s=4.0))
        self.assertIn('repository step: 2.00 CPU s, none instructions, 4.00 s wall', printed(result))
        self.assertEqual(result['layers'][0]['instructions'], 100)

    def test_repository_step_is_not_carried_from_an_old_ledger(self):
        step = 'fabrig-boundary::repository'
        self.limits = {'gate': {'default': {'repository': {'checks': {'cpu_s': 2}}}}}
        main = dict(ledger=7, profile='default', moves=[], budgets={}, binaries={
            step: self.ledger_entry([10], tree='repository', layer='checks', tests={'unrun': [1]},
                                    counts=[dict(commit=None, instructions=5000)], checks={'seed': 5}),
        })
        self.results['workspace'].append(dict(binary_id=step, tree='repository', layer='repository-step', listed=False))
        self.results['selected_layers'] = None
        for unobserved in (False, True):
            with self.subTest(unobserved=unobserved):
                if unobserved:
                    self.results.update(selected=3, cancelled='wall-hard',
                                        unobserved=[dict(binary_id=step, test_name='unrun')])
                    self.results['workspace'][-1]['listed'] = True
                result = self.summary(self.limits, gate=True, ledger=main)
                self.assertIsNone(result['step'])
                self.assertEqual([row['tree'] for row in result['trees']], ['temper'])
                self.assertNotIn(step, CPU['fold_ledger'](self.directory, result, self.limits, main)['binaries'])
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    CPU['print_summary'](result)
                self.assertNotIn('repository step:', output.getvalue())

    def test_before_counts_reads_as_uncounted(self):
        result = self.summary()
        self.assertIsNone(result['counting'])
        self.assertTrue(all(p['instructions'] is None for p in result['processes']))
        self.assertTrue(all(r['instructions'] is None and r['main_instructions'] is None
                            for r in result['layers'] + result['trees']))

    def test_count_results_refusals(self):
        for value in (True, 1.5, -1):
            with self.subTest(instructions=value):
                self.results['processes'][0]['instructions'] = value
                with self.assertRaisesRegex(ValueError, 'instructions'):
                    self.summary()
        self.results['processes'][0]['instructions'] = 0
        for value in (True, [], {}, {'counted': 1, 'why': None}, {'counted': True, 'why': 'no'},
                      {'counted': False, 'why': None}, {'counted': False, 'why': 0},
                      {'counted': True, 'why': None, 'other': 0}):
            with self.subTest(counting=value):
                self.results['counting'] = value
                with self.assertRaisesRegex(ValueError, 'counting'):
                    self.summary()
        for value in (None, {'counted': True, 'why': None}, {'counted': False, 'why': 'no counter'}):
            self.results['counting'] = value
            self.assertEqual(self.summary()['counting'], value)
        for value in (True, 1, 'ABC', 'a' * 39, 'A' * 40, 'a' * 65, 'a' * 40 + '\n'):
            with self.subTest(commit=value):
                self.results['commit'] = value
                with self.assertRaisesRegex(ValueError, 'commit'):
                    self.summary()
        for value in (None, 'a' * 40, 'a' * 64):
            self.results['commit'] = value
            self.assertEqual(self.summary()['processes'][0]['instructions'], 0)

    def test_passed_cpu_is_measured_by_process(self):
        result = self.summary()
        self.assertEqual(result['verdict'], 'no budget set')
        self.assertEqual(result['tests'], [dict(binary_id='pkg::suite', test_name=name,
                         attempts=1, cpu_s=None, user_s=None, system_s=None, wall_s=0.25,
                         starved=0, leaked=None, incomplete=None, alone=None, before=[])
                         for name in ('a', 'z')])
        self.assertEqual(result['suite'], dict(tests=2, attempts=2, cpu_s=1.5, user_s=1.0,
                         system_s=0.5, wall_s=3.0, test_wall_s=0.5, starved=0,
                         starved_run=False, unobserved=0, leaked=None, incomplete=None,
                         cpu_by='process'))
        self.assertEqual(result['processes'], [dict((key, value) for key, value in process.items()
                         if key != 'start_s') | {'cpu_s': process['user_s'] + process['system_s'],
                                                 'instructions': None, 'checks': {}}
                         for process in self.results['processes']])
        self.assertEqual((result['failures'], result['warnings'], result['over_budget'],
                          result['unobserved']), ([], [], [], []))
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertIn('pkg::suite a: CPU not measured', output.getvalue())
        self.assertIn('pkg::suite process tests: CPU 1.500000s', output.getvalue())
        self.assertIn('tests 2 exit 0', output.getvalue())
        self.assertLess(output.getvalue().index('pkg::suite z:'),
                        output.getvalue().index('pkg::suite process tests:'))
        cli = self.cli('--json')
        self.assertEqual(cli.returncode, 0, cli.stderr)
        self.assertEqual(json.loads(cli.stdout), result)

    def test_references_are_outside_every_cpu_sum(self):
        self.results['processes'].extend([
            self.process(['z'], kind='reference', user_s=20),
            self.process([], kind='empty', user_s=10)])
        result = self.summary()
        self.assertEqual(result['suite']['cpu_s'], 1.5)
        self.assertEqual((result['suite']['user_s'], result['suite']['system_s']), (1.0, 0.5))
        self.assertEqual((result['layers'][0]['cpu_s'], result['layers'][0]['measured_s']), (1.5, 1.5))
        head = CPU['head_binaries'](result['processes'], self.results['workspace'], None)
        self.assertEqual(head['pkg::suite']['cpu_s'], 1.5)
        folded = CPU['fold_ledger'](self.directory, result, {})
        self.assertEqual(folded['binaries']['pkg::suite']['cpu'], [1.5])
        self.assertEqual([p['kind'] for p in result['processes']], ['tests', 'reference', 'empty'])

    def test_crash_fresh_process_and_passing_alone_remain_failures(self):
        self.results['processes'] = [self.process(['z'], exit_code=None, signal=11, instructions=10),
                                    self.process(['a', 'b'], kind='fresh', exit_code=101, instructions=20),
                                    self.process(['b'], kind='alone', leaked=True, instructions=40)]
        self.results['counting'] = dict(counted=True, why=None)
        self.results['selected'] = 3
        self.results['tests'] = [self.entry('z', outcome='crashed', output='signal 11'),
                                self.entry('a', process=1),
                                self.entry('b', process=1, outcome='failed', before=['a'],
                                          alone='passed', output='panic')]
        result = self.summary()
        self.assertEqual(result['failures'], ['pkg::suite b', 'pkg::suite z'])
        self.assertEqual(result['warnings'], [
            'default pkg::suite b: may depend on an earlier test: it passed alone after 1 tests in its process',
            'default pkg::suite: a process left a descendant holding its output'])
        self.assertEqual((result['tests'][1]['alone'], result['tests'][1]['before']),
                         ('passed', ['a']))
        self.assertEqual((result['suite']['cpu_s'], result['suite']['user_s'], result['suite']['system_s']),
                         (3.0, 2.0, 1.0))
        self.assertEqual(result['layers'][0]['measured_s'], 3.0)
        for row in result['layers'] + result['trees']:
            self.assertEqual((row['cpu_s'], row['instructions']), (3.0, 30))
        folded = CPU['fold_ledger'](self.directory, result, {})['binaries']['pkg::suite']
        self.assertEqual(folded['cpu'], [3.0])
        self.assertEqual(folded['counts'], [dict(commit=None, instructions=30)])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertIn('signal 11', output.getvalue())
        self.assertIn('may depend on an earlier test', output.getvalue())
        self.assertIn('pkg::suite process alone: CPU 1.500000s', output.getvalue())
        self.assertEqual(result['processes'][2]['instructions'], 40)

    def test_cancelled_hang_and_unobserved_are_starved(self):
        self.run.update(starved=True, returncode=100)
        self.results.update(cancelled='global-timeout', tests=[self.entry('z', outcome='cancelled')],
                            processes=[self.process(['z'], exit_code=None, signal=15)],
                            unobserved=[dict(binary_id='pkg::suite', test_name='a')])
        result = self.summary()
        self.assertEqual((result['verdict'], result['suite']['starved'],
                          result['suite']['starved_run'], result['failures']), ('starved', 1, True, []))
        self.assertEqual((result['suite']['tests'], result['suite']['attempts'],
                          result['suite']['unobserved']), (1, 1, 1))
        self.assertEqual(result['unobserved'], [dict(binary_id='pkg::suite', test_name='a', attempt=1)])
        self.assertEqual(result['warnings'], [
            'default pkg::suite a: unobserved, the run was cancelled before it'])

    def test_starved_pass_is_a_warning_verdict_without_failure(self):
        self.results['tests'][0]['outcome'] = 'starved'
        result = self.summary()
        self.assertEqual((result['verdict'], result['suite']['starved'], result['failures']),
                         ('starved', 1, []))
        self.assertFalse(result['suite']['starved_run'])

    def test_forced_kill_keeps_reported_outcomes_without_a_process(self):
        self.run.update(starved=True, returncode=-9)
        self.results.update(cancelled='wall-hard', selected=3,
                            processes=[self.process(['z'])],
                            unobserved=[dict(binary_id='pkg::suite', test_name='b')])
        for outcome in ('failed', 'passed', 'starved'):
            with self.subTest(outcome=outcome):
                self.results['tests'] = [self.entry('z'),
                                        self.entry('a', outcome=outcome, process=None)]
                result = self.summary()
                self.assertEqual(result['failures'], ['pkg::suite a'] if outcome == 'failed' else [])
                self.assertEqual(result['unobserved'],
                                 [dict(binary_id='pkg::suite', test_name='b', attempt=1)])
                self.assertEqual([test['test_name'] for test in result['tests']], ['a', 'z'])
                self.assertEqual((result['tests'][0]['before'], result['tests'][0]['alone']),
                                 ([], None))
                self.assertEqual(result['tests'][0]['starved'], int(outcome == 'starved'))
                self.assertEqual((result['suite']['tests'], result['suite']['attempts'],
                                  result['suite']['starved'], result['suite']['starved_run']),
                                 (2, 2, int(outcome == 'starved'), True))
                self.assertEqual(len(result['processes']), 1)
                self.assertEqual(result['processes'][0]['tests'], ['z'])
                for field in ('cpu_s', 'user_s', 'system_s'):
                    self.assertEqual(result['suite'][field], result['processes'][0][field])
                code, _ = self.execute()
                self.assertEqual(code, 100 if outcome == 'failed' else 0)

    def test_split_binary_retains_both_processes_and_cpu(self):
        self.results['processes'] = [self.process(['z']), self.process(['a'], user_s=2.0)]
        self.results['tests'][1]['process'] = 1
        result = self.summary()
        self.assertEqual([p['tests'] for p in result['processes']], [['z'], ['a']])
        self.assertEqual(result['suite']['cpu_s'], 4.0)

    def test_budgets_charge_suite_and_wall_but_refuse_test_cpu(self):
        for limit, verdict in ((1.5, 'within budget'), (1.0, 'over budget')):
            with self.subTest(cpu_suite_s=limit):
                result = self.summary({'default': {'cpu_suite_s': limit}})
                self.assertEqual(result['verdict'], verdict)
                self.assertEqual(result['over_budget'], [] if limit == 1.5 else
                                 ['suite default: 1.500000s > 1.0s\n' + REPAIR_LINE])
        budget = self.root / 'budget.toml'
        budget.write_text('[default]\ncpu_suite_s=1.0\n')
        self.assertEqual(self.cli('--budgets', str(budget)).returncode, 1)
        with self.assertRaisesRegex(ValueError, 'cpu_test_s'):
            self.summary({'default': {'cpu_test_s': 1.0}})
        for wall, starved in ((3.0, False), (2.0, True)):
            with self.subTest(wall_hard_s=wall):
                result = self.summary({'default': {'wall_hard_s': wall}})
                self.assertEqual(result['suite']['starved_run'], starved)
                self.assertEqual(result['verdict'], 'starved' if starved else 'within budget')

    def layer_case(self):
        self.limits = {'gate': {'default': {
            'references': {'step': 0.04, 'simulated': 1, 'io': 0.2},
            'temper': {'ideal_s': 100, 'simulated': {'cpu_s': 470, 'ideal_s': 15, 'reference_s': 2},
                       'step': {'cpu_s': 253, 'ideal_s': 25}, 'io': {'cpu_s': 2}}}}}
        self.results['processes'] = [
            self.process(['z', 'a'], user_s=499, system_s=1),
            self.process(['z'], kind='alone', user_s=199, system_s=1),
            self.process([], kind='fresh', layer='step', user_s=9, system_s=1)]
        self.over_line = 'layer over budget: temper default simulated: 500.00 CPU s, budget 470 s'

    def test_layer_totals_and_gate_verdict(self):
        self.layer_case()
        for gate in (False, True):
            with self.subTest(gate=gate):
                result = self.summary(self.limits, gate=gate)
                self.assertEqual(result['layers'], [
                    dict(tree='temper', layer='step', cpu_s=10, measured_s=10, main_s=None, instructions=0, main_instructions=None,
                         ceiling_s=253, budget_s=253, main_budget_s=None, lowest_s=0,
                         main_over=False, grew=[], ideal_s=25, reference_s=0.04, over=False, **NO_INSTRUCTION_BUDGET),
                    dict(tree='temper', layer='simulated', cpu_s=500, measured_s=500, main_s=None, instructions=None, main_instructions=None,
                         ceiling_s=470, budget_s=470, main_budget_s=None, lowest_s=510,
                         main_over=False, grew=[], ideal_s=15, reference_s=2, over=True, **NO_INSTRUCTION_BUDGET)])
                self.assertEqual(result['trees'], [dict(tree='temper', cpu_s=510, main_s=None, instructions=None, main_instructions=None, ceiling_s=725, budget_s=725, ideal_s=100)])
                self.assertEqual(result['over_budget'], [self.over_line + '\n' + REPAIR_LINE] if gate else [])
                self.assertEqual(result['warnings'], [] if gate else [self.over_line])
                self.assertEqual(result['verdict'], 'over budget' if gate else 'no budget set')
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    CPU['print_summary'](result)
                text = output.getvalue()
                self.assertIn('layer temper step: cpu 10.0 s, ceiling 253 s, budget 253 s, ideal 25 s, reference 0.04 s', text)
                self.assertIn('tree temper: cpu 510.0 s, ceiling 725 s, budget 725 s, ideal 100 s', text)
                self.assertLess(text.index('default: 2 tests'), text.index('layer temper step:'))
                self.assertLess(text.index('layer temper simulated:'), text.index('tree temper:'))
                self.assertLess(text.index('tree temper:'), text.index(self.over_line))

    def test_moves_adjust_layer_ceilings_and_verdict(self):
        self.limits = {'gate': {'default': {
            'references': {'simulated': 1, 'domain': 0.2},
            'moves': [{'from': 'temper.simulated', 'to': 'temper.domain', 'cpu_s': 12,
                       'why': 'The mechanics are tested in domain worlds.'}],
            'temper': {'ideal_s': 100, 'simulated': {'cpu_s': 470}, 'domain': {'cpu_s': 20}}}}}
        self.results['layers'] = ['domain', 'simulated']
        self.results['processes'] = [
            self.process(['z', 'a'], user_s=459, system_s=1),
            self.process([], layer='domain', user_s=29, system_s=1)]
        for gate in (False, True):
            with self.subTest(gate=gate):
                result = self.summary(self.limits, gate=gate)
                self.assertEqual(result['layers'], [
                    dict(tree='temper', layer='domain', cpu_s=30, measured_s=30, main_s=None, instructions=0, main_instructions=None,
                         ceiling_s=32, budget_s=32, main_budget_s=None, lowest_s=0,
                         main_over=False, grew=[], ideal_s=None, reference_s=0.2, over=False, **NO_INSTRUCTION_BUDGET),
                    dict(tree='temper', layer='simulated', cpu_s=460, measured_s=460, main_s=None, instructions=None, main_instructions=None,
                         ceiling_s=458, budget_s=458, main_budget_s=None, lowest_s=490,
                         main_over=False, grew=[], ideal_s=None, reference_s=1, over=True, **NO_INSTRUCTION_BUDGET)])
                self.assertEqual(result['trees'], [
                    dict(tree='temper', cpu_s=490, main_s=None, instructions=None, main_instructions=None, ceiling_s=490, budget_s=490, ideal_s=100)])
                line = 'layer over budget: temper default simulated: 460.00 CPU s, budget 458 s'
                self.assertEqual(result['over_budget'], [line + '\n' + REPAIR_LINE] if gate else [])
                self.assertEqual(result['warnings'], [] if gate else [line])
                self.assertEqual(result['verdict'], 'over budget' if gate else 'no budget set')

    def test_move_gives_a_layer_its_first_seconds(self):
        self.layer_case()
        profile = self.limits['gate']['default']
        profile['references']['machine'] = 0.2
        self.results['layers'] = ['step', 'machine', 'io', 'simulated']
        self.results['processes'] = [self.process(['z', 'a'], layer='machine', user_s=1, system_s=1)]
        for moved in (False, True):
            with self.subTest(moved=moved):
                profile['moves'] = ([{'from': 'temper.simulated', 'to': 'temper.machine',
                                     'cpu_s': 3, 'why': 'The mechanics run in machine worlds.'}]
                                    if moved else [])
                result = self.summary(self.limits, gate=True)
                self.assertEqual(result['layers'], [
                    dict(tree='temper', layer='machine', cpu_s=2, measured_s=2, main_s=None, instructions=None, main_instructions=None,
                         ceiling_s=3 if moved else None, budget_s=3 if moved else None,
                         main_budget_s=None, lowest_s=2 if moved else None, main_over=False, grew=[],
                         ideal_s=None, reference_s=0.2, over=not moved, **NO_INSTRUCTION_BUDGET)])
                self.assertEqual(result['trees'], [
                    dict(tree='temper', cpu_s=2, main_s=None, instructions=None, main_instructions=None, ceiling_s=725, budget_s=725, ideal_s=100)])
                self.assertEqual(result['over_budget'], [] if moved else [
                    'layer over budget: temper default machine: 2.00 CPU s, no budget\n' + REPAIR_LINE])

    def test_layer_gate_exit_statuses(self):
        self.layer_case()
        budget = self.root / 'budget.toml'
        budget.write_text(CPU['toml_config'](self.limits))
        for gate in (False, True):
            with self.subTest(gate=gate):
                code, _ = self.execute(self.limits, gate=gate)
                self.assertEqual(code, int(gate))
                cli = self.cli('--budgets', str(budget), '--json', *(['--gate'] if gate else []))
                self.assertEqual(cli.returncode, int(gate), cli.stderr)
                self.assertEqual(json.loads(cli.stdout), self.summary(self.limits, gate=gate))

    def test_missing_layer_budget_unplaced_warning_and_order(self):
        self.layer_case()
        del self.limits['gate']['default']['temper']['io']
        self.results['processes'] = [
            self.process([], tree='repository', layer='checks'),
            self.process([], layer=None), self.process([], layer=None, kind='alone'),
            self.process([], layer='simulated', user_s=0, system_s=0),
            self.process([], layer='io', user_s=0.25, system_s=0.25),
            self.process([], layer='step', user_s=252.5),
            self.process([], tree='jig', layer='step'),
            self.process([], tree='smith', layer='step')]
        for gate in (False, True):
            with self.subTest(gate=gate):
                result = self.summary(self.limits, gate=gate)
                self.assertEqual([(r['tree'], r['layer']) for r in result['layers']], [
                    ('smith', 'step'), ('jig', 'step'), ('temper', 'step'), ('temper', 'io'),
                    ('temper', 'simulated'), ('temper', None), ('repository', 'checks')])
                self.assertEqual([r['tree'] for r in result['trees']], ['smith', 'jig', 'temper', 'repository'])
                self.assertEqual([r['over'] for r in result['layers']], [False, False, False, True, False, False, False])
                line = 'layer over budget: temper default io: 0.50 CPU s, no budget'
                self.assertEqual(result['over_budget'], [line + '\n' + REPAIR_LINE] if gate else [])
                self.assertEqual(result['warnings'], ['unplaced: pkg::suite has no layer (tools/tiers/layers.md)',
                                                     *([] if gate else [line])])
                self.assertIsNone(result['layers'][5]['budget_s'])
                self.assertIsNone(result['layers'][5]['reference_s'])
                self.assertEqual(result['layers'][5]['cpu_s'], 1.5)

    def test_absent_placement_keys_read_as_null(self):
        process = self.results['processes'][0]
        del process['tree'], process['layer'], self.results['layers']
        result = self.summary(gate=True)
        self.assertEqual((result['processes'][0]['tree'], result['processes'][0]['layer']), (None, None))
        self.assertEqual(result['layers'], [dict(tree=None, layer=None, cpu_s=1.5, measured_s=1.5, main_s=None, instructions=None, main_instructions=None,
                                               ceiling_s=None, budget_s=None, main_budget_s=None, lowest_s=None,
                                               main_over=False, grew=[], ideal_s=None, reference_s=None, over=False, **NO_INSTRUCTION_BUDGET)])
        self.assertEqual(result['trees'], [dict(tree=None, cpu_s=1.5, main_s=None, instructions=None, main_instructions=None, ceiling_s=None, budget_s=None, ideal_s=None)])
        self.assertEqual(result['warnings'], ['unplaced: pkg::suite has no layer (tools/tiers/layers.md)'])
        self.assertEqual(result['over_budget'], [])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertIn('budget none s, ideal none s, reference none s', output.getvalue())

    def test_gate_profile_and_verdict_precedence(self):
        self.layer_case()
        for profile, gate, starved, pair_budget, expected in (
                ('default', True, False, None, 'over budget'),
                ('default', True, True, None, 'over budget'),
                ('default', False, True, None, 'starved'),
                ('fuzzy', True, False, None, 'no budget set'),
                ('fuzzy', False, False, None, 'no budget set'),
                ('default', False, False, 600, 'within budget'),
                ('default', False, False, 1, 'over budget')):
            with self.subTest(profile=profile, gate=gate, starved=starved, pair_budget=pair_budget):
                self.run.update(profile=profile, starved=starved)
                self.results['profile'] = profile
                limits = copy.deepcopy(self.limits)
                if pair_budget is not None:
                    limits[profile] = {'cpu_suite_s': pair_budget}
                result = self.summary(limits, gate=gate)
                self.assertEqual(result['verdict'], expected)
                if profile == 'fuzzy':
                    self.assertTrue(all(r['budget_s'] is None and r['ideal_s'] is None
                                        and r['reference_s'] is None and not r['over']
                                        for r in result['layers']))
                    self.assertIsNone(result['trees'][0]['budget_s'])
        self.run.update(profile='fuzzy', starved=False)
        self.results['profile'] = 'fuzzy'
        fuzzy = {'gate': {'fuzzy': {'references': {'step': 10, 'simulated': 10},
                                  'temper': {'ideal_s': 180, 'step': {'cpu_s': 13},
                                             'simulated': {'cpu_s': 196}}}}}
        result = self.summary(fuzzy, gate=True)
        self.assertEqual([r['reference_s'] for r in result['layers']], [10, 10])
        self.assertEqual([r['budget_s'] for r in result['layers']], [13, 196])
        self.assertEqual(result['over_budget'], [
            'layer over budget: temper fuzzy simulated: 500.00 CPU s, budget 196 s\n' + REPAIR_LINE])
        self.run.update(profile='default', starved=False)
        self.results['profile'] = 'default'
        self.results['processes'][0].update(user_s=0, system_s=0)
        self.results['processes'][1].update(user_s=0, system_s=0)
        self.assertEqual(self.summary(self.limits, gate=True)['verdict'], 'within budget')
        self.run['starved'] = True
        self.assertEqual(self.summary(self.limits, gate=True)['verdict'], 'starved')

    def test_invalid_results_raise_and_cli_exits_two(self):
        cases = [
            ('unfinished', ('run', 'finished'), False),
            ('mode', ('run', 'mode'), 'other'),
            ('duplicate coverage', ('results', 'unobserved'), [dict(binary_id='pkg::suite', test_name='a')]),
            ('duplicate observed', ('results', 'tests', 1, 'test_name'), 'z'),
            ('selected', ('results', 'selected'), 3),
            ('outcome', ('results', 'tests', 0, 'outcome'), 'unknown'),
            ('kind', ('results', 'processes', 0, 'kind'), 'unknown'),
            ('process index', ('results', 'tests', 0, 'process'), 1),
            ('negative index', ('results', 'tests', 0, 'process'), -1),
            ('null process without cancellation', ('results', 'tests', 0, 'process'), None),
            ('crashed without process', ('results', 'tests', 0),
             self.entry('z', outcome='crashed', process=None)),
            ('cancelled without process', ('results', 'tests', 0),
             self.entry('z', outcome='cancelled', process=None)),
            ('alone index', ('results', 'processes', 0, 'kind'), 'alone'),
            ('negative CPU', ('results', 'processes', 0, 'user_s'), -1),
            ('infinite CPU', ('results', 'processes', 0, 'system_s'), float('inf')),
            ('nonfinite test wall', ('results', 'tests', 0, 'wall_s'), float('nan')),
            ('negative process wall', ('results', 'processes', 0, 'wall_s'), -1),
            ('negative start', ('results', 'processes', 0, 'start_s'), -1),
            ('cancelled without reason', ('results', 'tests', 0, 'outcome'), 'cancelled'),
            ('unobserved without reason', ('results', 'unobserved'), [dict(binary_id='pkg::suite', test_name='b')]),
        ]
        original_run, original_results = copy.deepcopy((self.run, self.results))
        for name, path, value in cases:
            with self.subTest(rule=name):
                self.run, self.results = copy.deepcopy((original_run, original_results))
                target = {'run': self.run, 'results': self.results}
                for part in path[:-1]:
                    target = target[part]
                target[path[-1]] = value
                if name in ('duplicate coverage', 'unobserved without reason'):
                    self.results['selected'] = 3
                if name in ('duplicate coverage', 'crashed without process', 'cancelled without process'):
                    self.results['cancelled'] = 'global-timeout'
                self.directory.mkdir(exist_ok=True)
                # Nonfinite JSON is deliberately malformed input, not saved by save.
                (self.directory / 'run.json').write_text(json.dumps(self.run))
                (self.directory / 'results.json').write_text(json.dumps(self.results))
                with self.assertRaises(ValueError):
                    CPU['summary'](self.directory)
                cli = self.cli()
                self.assertEqual(cli.returncode, 2, cli.stdout + cli.stderr)

    def test_nextest_and_tools_add_test_cpu_and_empty_processes(self):
        item = dict(profile='default', binary_id='pkg::suite', test_name='one', attempt=1,
                    user_s=1.0, system_s=0.5, wall_s=2.0, start_s=100.0,
                    wrapper_cpu_s=0.001, complete=True, leaked=0, pending=False,
                    interrupted=0, exit_code=0, signal=None)
        self.directory.mkdir()
        (self.directory / 'records').mkdir()
        CPU['save'](self.directory / 'run.json', dict(profile='default', finished=True,
                                                   starved=False, wall_s=3.0, returncode=0))
        CPU['save'](self.directory / 'records' / 'one', item)
        (self.directory / 'junit.xml').write_text(
            '<testsuites><testsuite name="pkg::suite"><testcase name="one"/></testsuite></testsuites>')
        tools = self.root / 'tools'
        tools.mkdir()
        CPU['save'](tools / 'one.json', dict(item, profile='tools', test_name='suite', starved=False))
        for result in (CPU['summary'](self.directory),
                       CPU['summary'](tools, pair='tools', expected=['pkg::suite'])):
            self.assertIsNone(result['counting'])
            self.assertEqual(result['suite']['cpu_by'], 'test')
            self.assertEqual(result['processes'], [])
            self.assertEqual(result['layers'], [])
            self.assertEqual(result['trees'], [])
            self.assertEqual(result['references'], [])
            self.assertEqual(result['swings'], [])
            self.assertEqual(result['suite']['cpu_s'], 1.5)

    def reference_case(self, why='new', cpu=0.05):
        self.limits = {'gate': {'default': {'references': {'step': 0.04},
                       'temper': {'ideal_s': 100, 'step': {'cpu_s': 253}}}}}
        self.results['processes'][0]['layer'] = 'step'
        self.results['workspace'][0]['layer'] = 'step'
        self.results['references'] = [self.reference('z', why=why, cpu_s=cpu)]
        self.main = dict(ledger=4, profile='default', binaries={'pkg::suite':
            self.ledger_entry([1.5], layer='step', tests={'z': [0.03, 0.01, 0.02]},
                              alone={'z': [0.02, 0.03, 0.025]})}, budgets={}, moves=[])

    def reference(self, name, **fields):
        return dict(dict(binary_id='pkg::suite', test_name=name, why='new', outcome='passed',
                         process=None, empty_process=None, cpu_s=0.03), **fields)

    def base(self, cpu):
        base = self.root / 'base'
        base.mkdir(exist_ok=True)
        CPU['save'](base / 'results.json', dict(profile='default', processes=[], tests=[], unobserved=[],
                    references=[self.reference('z', why='base', cpu_s=cpu,
                                               outcome='missing' if cpu is None else 'passed')]))
        return base

    def test_reference_new_gate_line_and_cli(self):
        self.reference_case()
        message = 'test over its reference: pkg::suite z: 0.050 CPU s alone, limit 0.040 s'
        for gate in (False, True):
            with self.subTest(gate=gate):
                result = self.summary(self.limits, gate=gate)
                self.assertEqual(result['verdict'], 'over budget' if gate else 'no budget set')
                self.assertEqual(result['over_budget'], [message + '\n' + REPAIR_LINE] if gate else [])
                self.assertEqual(result['warnings'], [] if gate else [message])
                self.assertEqual(result['references'][0]['limit_s'], 0.04)
                self.assertTrue(result['references'][0]['over'])
        path = self.root / 'budgets.toml'
        path.write_text(CPU['toml_config'](self.limits))
        cli = self.cli('--budgets', str(path), '--gate')
        self.assertEqual(cli.returncode, 1, cli.stdout + cli.stderr)
        self.assertIn(message, cli.stdout)
        self.limits['gate']['default']['reasons'] = [dict(binary='pkg::suite', test='z', cpu_s=0.1, why='story')]
        result = self.summary(self.limits, gate=True)
        row = result['references'][0]
        self.assertEqual((row['line_s'], row['limit_s'], row['over']), (0.1, 0.1, False))
        self.assertEqual((result['verdict'], result['over_budget']), ('within budget', []))
        self.results['references'][0]['cpu_s'] = 0.1
        self.assertFalse(self.summary(self.limits, gate=True)['references'][0]['over'])

    def test_reference_flagged_base_precedes_ledger(self):
        self.reference_case('flagged', 0.12)
        base = self.base(0.1)
        for cpu, over in ((0.12, False), (0.16, True)):
            with self.subTest(cpu=cpu):
                self.results['references'][0]['cpu_s'] = cpu
                result = self.summary(self.limits, gate=True, ledger=self.main, base=base)
                row = result['references'][0]
                self.assertEqual((row['main_cpu_s'], row['main_from'], row['main_wall_s']), (0.1, 'base', 0.02))
                self.assertAlmostEqual(row['limit_s'], 0.15)
                self.assertEqual(row['over'], over)
                self.assertEqual(bool(result['over_budget']), over)
        path = self.root / 'budgets.toml'
        path.write_text(CPU['toml_config'](self.limits))
        cli = self.cli('--budgets', str(path), '--base', str(base), '--gate', '--json')
        self.assertEqual(cli.returncode, 1, cli.stdout + cli.stderr)
        self.assertEqual(json.loads(cli.stdout)['references'][0]['main_from'], 'base')
        # A line replaces R, not the base's growth allowance.
        self.limits['gate']['default']['reasons'] = [dict(binary='pkg::suite', test='z', cpu_s=0.2, why='story')]
        row = self.summary(self.limits, base=base)['references'][0]
        self.assertEqual((row['limit_s'], row['over']), (0.2, False))
        self.limits['gate']['default']['reasons'][0]['cpu_s'] = 0.05
        self.assertAlmostEqual(self.summary(self.limits, base=base)['references'][0]['limit_s'], 0.15)
        self.reference_case('new')
        row = self.summary(self.limits, ledger=self.main, base=base)['references'][0]
        self.assertEqual((row['main_cpu_s'], row['main_from'], row['main_wall_s']), (None, None, None))
        self.assertEqual(row['limit_s'], 0.04)

    def test_reference_round_figures_at_head_and_base(self):
        self.reference_case('flagged')
        base = self.base(0.100)
        base_data = json.loads((base / 'results.json').read_text())
        base_data['references'][0]['runs'] = [dict(cpu_s=cpu) for cpu in (0.080, 0.100, 0.090)]
        CPU['save'](base / 'results.json', base_data)
        for figures, over in (((0.170, 0.140, 0.160), False), ((0.170, 0.160, 0.165), True)):
            with self.subTest(figures=figures):
                self.results['references'][0].update(cpu_s=min(figures), runs=[dict(cpu_s=cpu) for cpu in figures])
                result = self.summary(self.limits, gate=True, ledger=self.main, base=base)
                row, = result['references']
                self.assertEqual((row['cpu_s'], row['main_cpu_s']), (min(figures), 0.100))
                self.assertAlmostEqual(row['limit_s'], 0.150)
                self.assertEqual((row['alone'], row['main_alone'], row['swinging']),
                                 (list(figures), [0.080, 0.100, 0.090], False))
                self.assertEqual((row['over'], bool(result['over_budget'])), (over, over))
        row, = self.summary(self.limits, ledger=self.main, base=self.base(0.100))['references']
        self.assertEqual(row['main_alone'], [0.100])
        row, = self.summary(self.limits, ledger=self.main)['references']
        self.assertEqual(row['main_alone'], [])

    def test_reference_head_swing_warns_without_changing_verdict_or_exit(self):
        self.reference_case()
        path = self.root / 'budgets.toml'
        path.write_text(CPU['toml_config'](self.limits))
        for figures, swinging in (((0.052, 0.047, 0.031), True), ((0.052, 0.047, 0.040), False),
                                  ((0.000, 0.001, 0.000), True), ((0.000, 0.000, 0.000), False),
                                  ((0.052, 0.031), False), ((0.052, None, 0.031), False)):
            for gate in (False, True):
                with self.subTest(figures=figures, gate=gate):
                    self.results['references'][0].update(
                        cpu_s=min(cpu for cpu in figures if cpu is not None),
                        runs=[dict(cpu_s=cpu, outcome='passed' if cpu is not None else 'cancelled') for cpu in figures])
                    result = self.summary(self.limits, gate=gate)
                    row, = result['references']
                    self.assertEqual((row['alone'], row['swinging'], row['over']), (list(figures), swinging, False))
                    warnings = ["test not measured alone: pkg::suite z: cancelled"] if None in figures else []
                    if swinging:
                        text = ', '.join(f'{cpu:.3f}' for cpu in figures)
                        warnings.append(f'test swings alone at the head: pkg::suite z: {text} CPU s alone')
                    self.assertEqual(result['warnings'], warnings)
                    self.assertEqual((result['over_budget'], result['verdict']),
                                     ([], 'within budget' if gate else 'no budget set'))
                    cli = self.cli('--budgets', str(path), *(['--gate'] if gate else []), '--json')
                    self.assertEqual(cli.returncode, 0, cli.stdout + cli.stderr)
                    self.assertEqual(json.loads(cli.stdout)['warnings'], warnings)
        # A swing does not mask an over-budget figure; its line follows other warnings.
        self.results['references'][0].update(cpu_s=0.050, runs=[dict(cpu_s=cpu) for cpu in (0.080, 0.050, 0.060)])
        for gate in (False, True):
            result = self.summary(self.limits, gate=gate)
            self.assertEqual(bool(result['over_budget']), gate)
            self.assertTrue(result['references'][0]['over'])
            self.assertTrue(result['warnings'][-1].startswith('test swings alone at the head:'))
            self.assertEqual(len(result['warnings']), 1 if gate else 2)
            cli = self.cli('--budgets', str(path), *(['--gate'] if gate else []))
            self.assertEqual(cli.returncode, 1 if gate else 0, cli.stdout + cli.stderr)

    def test_reference_unmeasured_later_run_warns(self):
        self.reference_case(cpu=0.031)
        self.results['references'][0]['runs'] = [dict(cpu_s=0.052, outcome='passed'),
            dict(cpu_s=None, outcome='crashed'), dict(cpu_s=0.031, outcome='passed')]
        for gate in (False, True):
            result = self.summary(self.limits, gate=gate)
            self.assertEqual(result['warnings'], ['test not measured alone: pkg::suite z: crashed'])
            self.assertEqual(result['over_budget'], [])
            self.assertEqual(result['references'][0]['alone'], [0.052, None, 0.031])
            self.assertFalse(result['references'][0]['swinging'])

    def test_ledger_folds_head_round_figure(self):
        self.reference_case(cpu=0.031)
        self.results['references'][0]['runs'] = [dict(cpu_s=cpu) for cpu in (0.052, 0.047, 0.031)]
        folded = self.folded(self.main)
        self.assertEqual(folded['ledger'], 7)
        self.assertEqual(folded['binaries']['pkg::suite']['alone']['z'], [0.03, 0.025, 0.031])

    def test_reference_flagged_ledger_fallback(self):
        self.reference_case('flagged')
        for base in (None, self.base(None)):
            with self.subTest(base=base):
                result = self.summary(self.limits, gate=True, ledger=self.main, base=base)
                row = result['references'][0]
                self.assertEqual((row['main_cpu_s'], row['main_from'], row['limit_s'], row['over']),
                                 (0.025, 'ledger', 0.04, True))
                self.assertEqual(result['verdict'], 'over budget')
        self.main['binaries']['pkg::suite']['alone']['z'] = [0.04]
        row = self.summary(self.limits, ledger=self.main)['references'][0]
        self.assertEqual(row['limit_s'], 0.06)
        # Zero at the base is a measured figure, not a missing one.
        row = self.summary(self.limits, ledger=self.main, base=self.base(0))['references'][0]
        self.assertEqual((row['main_cpu_s'], row['main_from'], row['limit_s']), (0, 'base', 0.04))

    def test_reference_missing_main_and_measurement_warn_only(self):
        self.reference_case('flagged')
        result = self.summary(self.limits, gate=True)
        row = result['references'][0]
        self.assertEqual((row['main_cpu_s'], row['main_from'], row['limit_s'], row['over']), (None, None, None, False))
        self.assertEqual(result['warnings'], [
            'test flagged without its figure at main: pkg::suite z: 0.050 CPU s alone, reference 0.040 s'])
        self.assertEqual((result['verdict'], result['over_budget']), ('within budget', []))
        for cpu in (0.03, 0.04):
            self.results['references'][0]['cpu_s'] = cpu
            self.assertEqual(self.summary(self.limits, gate=True)['warnings'], [])
        self.results['references'][0].update(cpu_s=None, outcome='crashed')
        result = self.summary(self.limits, gate=True)
        self.assertEqual(result['warnings'], ['test not measured alone: pkg::suite z: crashed'])
        self.assertEqual(result['over_budget'], [])
        self.results['references'][0].update(cpu_s=0.12, outcome='passed')
        self.limits['gate']['default']['reasons'] = [dict(binary='pkg::suite', test='z', cpu_s=0.1, why='story')]
        result = self.summary(self.limits, gate=True)
        self.assertEqual(result['warnings'], [])
        self.assertTrue(result['references'][0]['over'])
        self.assertEqual(result['references'][0]['limit_s'], 0.1)

    def test_reference_rows_order_placement_and_print(self):
        self.reference_case()
        self.results['references'] += [self.reference('a'), self.reference('remote', binary_id='other'),
                                       self.reference('unknown', binary_id='unplaced'), self.reference('base', why='base')]
        self.results['workspace'] += [dict(binary_id='other', tree='temper', layer='step', listed=False)]
        # Suite placement wins over workspace placement; then workspace, then null.
        self.results['workspace'][0]['layer'] = 'io'
        self.limits['gate']['default']['temper']['step']['reference_s'] = 0.06
        result = self.summary(self.limits)
        self.assertEqual(result['references'], [
            dict(binary_id='pkg::suite', test_name=name, tree='temper', layer='step', why='new',
                 wall_s=0.25, main_wall_s=None, cpu_s=cpu, main_cpu_s=None, main_from=None,
                 reference_s=0.06, line_s=None, limit_s=0.06, over=False,
                 alone=[cpu], main_alone=[], swinging=False) for name, cpu in [('z', 0.05), ('a', 0.03)]] + [
            dict(binary_id='other', test_name='remote', tree='temper', layer='step', why='new',
                 wall_s=None, main_wall_s=None, cpu_s=0.03, main_cpu_s=None, main_from=None,
                 reference_s=0.06, line_s=None, limit_s=0.06, over=False,
                 alone=[0.03], main_alone=[], swinging=False)])
        self.limits['gate']['default']['reasons'] = [dict(binary='unplaced', test='unknown', cpu_s=0.1, why='story')]
        row = self.summary(self.limits)['references'][-1]
        self.assertEqual((row['tree'], row['layer'], row['reference_s'], row['limit_s']), (None, None, None, 0.1))
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        printed = [line for line in output.getvalue().splitlines() if line.startswith('reference ')]
        self.assertEqual(len(printed), 3)
        for line, row in zip(printed, result['references']):
            self.assertIn(f"{row['binary_id']} {row['test_name']}", line)
            self.assertIn(str(row['limit_s']), line)
        self.results['references'] = []
        self.assertEqual(self.summary(self.limits)['references'], [])

    def test_reference_base_refusals(self):
        self.reference_case()
        base = self.base(0.1)
        CPU['save'](base / 'results.json', {})
        with self.assertRaisesRegex(ValueError, 'base.*references'):
            self.summary(base=base)
        cli = self.cli('--base', str(base))
        self.assertEqual(cli.returncode, 2, cli.stdout + cli.stderr)
        del self.run['mode']
        self.run['returncode'] = 4
        self.write()
        with self.assertRaisesRegex(ValueError, 'base.*one-process'):
            CPU['summary'](self.directory, base=self.base(0.1))
        cli = self.cli('--base', str(base))
        self.assertEqual(cli.returncode, 2, cli.stdout + cli.stderr)
        with self.assertRaisesRegex(ValueError, 'base.*one-process'):
            CPU['summary'](self.directory, pair='tools', expected=['tool'], base=base)

    def test_swings_three_figures_in_whole_milliseconds(self):
        self.ledger_case()
        for alone, swings in (([0.100, 0.160, 0.120], True),
                              ([0.100, 0.150, 0.120], False),
                              ([0.036, 0.054, 0.045], False),
                              ([0.100, 0.200], False),
                              ([0.000, 0.002, 0.001], True)):
            with self.subTest(alone=alone):
                self.main['binaries']['temper-engine::domain'] = self.ledger_entry(
                    [1], tests={'forge::opens': [0.01]}, alone={'forge::opens': alone})
                result = self.summary(ledger=self.main)
                self.assertEqual(result['swings'], [dict(binary_id='temper-engine::domain',
                    test_name='forge::opens', tree='temper', layer='domain', alone=alone)] if swings else [])
                figures = ', '.join(f'{figure:.3f}' for figure in alone)
                warnings = [
                    f'test swings alone at main: temper-engine::domain forge::opens: {figures} CPU s alone'
                ] if swings else []
                warnings.append("checks note: temper-engine::domain: 1 tests main ran didn't run at the head: forge::opens")
                self.assertEqual(result['warnings'], warnings)

    def test_swings_use_given_ledger_in_binary_and_test_order(self):
        self.ledger_case()
        # Neither binary ran: one is unlisted, the other absent from workspace.
        self.main['binaries']['temper-b::domain'].update(
            tests={'z': [0.01], 'a': [0.01]},
            alone={'z': [0.120, 0.100, 0.160], 'a': [0.100, 0.160, 0.120]})
        self.main['binaries']['skein-c::io'].update(
            tests={'gone': [0.01]}, alone={'gone': [0.000, 0.002, 0.001]})
        # A swing only in the run's folded ledger is not a swing at main.
        folded = copy.deepcopy(self.main)
        folded['binaries']['temper-a::domain']['alone'] = {'z': [0.100, 0.200, 0.100]}
        self.write()
        CPU['save'](self.directory / 'ledger.json', folded)
        result = self.summary(ledger=self.main)
        self.assertEqual(result['swings'], [
            dict(binary_id='skein-c::io', test_name='gone', tree='skein', layer='io', alone=[0.000, 0.002, 0.001]),
            dict(binary_id='temper-b::domain', test_name='a', tree='temper', layer='domain', alone=[0.100, 0.160, 0.120]),
            dict(binary_id='temper-b::domain', test_name='z', tree='temper', layer='domain', alone=[0.120, 0.100, 0.160])])
        self.assertEqual(result['warnings'], [
            'test swings alone at main: skein-c::io gone: 0.000, 0.002, 0.001 CPU s alone',
            'test swings alone at main: temper-b::domain a: 0.100, 0.160, 0.120 CPU s alone',
            'test swings alone at main: temper-b::domain z: 0.120, 0.100, 0.160 CPU s alone',
            "checks note: skein-c::io: 1 tests main ran didn't run at the head: gone"])
        result = self.summary()
        self.assertEqual((result['swings'], result['warnings']), ([], []))

    def test_swings_warn_last_without_changing_judgement(self):
        self.reference_case()
        self.results['references'].append(self.reference('a', cpu_s=None, outcome='crashed'))
        path = self.root / 'main.json'
        budgets = self.root / 'budgets.toml'
        budgets.write_text(CPU['toml_config'](self.limits))
        message = 'test swings alone at main: pkg::suite z: 0.100, 0.160, 0.120 CPU s alone'
        for gate in (False, True):
            for cpu in (0.03, 0.05):
                with self.subTest(gate=gate, cpu=cpu):
                    self.results['references'][0]['cpu_s'] = cpu
                    self.main['binaries']['pkg::suite']['alone']['z'] = [0.120] * 3
                    baseline = self.summary(self.limits, gate=gate, ledger=self.main)
                    CPU['save'](path, self.main)
                    arguments = ['--budgets', str(budgets), '--ledger', str(path)] + (['--gate'] if gate else [])
                    baseline_cli = self.cli(*arguments)
                    self.assertEqual(baseline_cli.returncode, int(gate and cpu > 0.04), baseline_cli.stderr)
                    self.main['binaries']['pkg::suite']['alone']['z'] = [0.100, 0.160, 0.120]
                    result = self.summary(self.limits, gate=gate, ledger=self.main)
                    self.assertEqual(result['warnings'], baseline['warnings'] + [message])
                    self.assertIn('test not measured alone: pkg::suite a: crashed', baseline['warnings'])
                    self.assertEqual({key: value for key, value in result.items() if key not in ('warnings', 'swings')},
                                     {key: value for key, value in baseline.items() if key not in ('warnings', 'swings')})
                    CPU['save'](path, self.main)
                    cli = self.cli(*arguments)
                    self.assertEqual(cli.returncode, baseline_cli.returncode, cli.stdout + cli.stderr)
                    self.assertIn('warning: ' + message, cli.stdout)

    def test_swings_print_and_cli_json(self):
        self.ledger_case()
        self.main['binaries']['temper-engine::domain'] = self.ledger_entry(
            [1], tests={'forge::opens': [0.01]}, alone={'forge::opens': [0.100, 0.160, 0.120]})
        self.results['workspace'].append(dict(binary_id='temper-engine::domain', tree='temper',
                                              layer='domain', listed=False))
        result = self.summary(ledger=self.main)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertEqual([line for line in output.getvalue().splitlines() if line.startswith('warning:')], [
            'warning: test swings alone at main: temper-engine::domain forge::opens: 0.100, 0.160, 0.120 CPU s alone'])
        path = self.root / 'main.json'
        for version in (4, 3, 2, 1):
            with self.subTest(version=version):
                main = copy.deepcopy(self.main)
                main['ledger'] = version
                for entry in main['binaries'].values():
                    if version < 4:
                        del entry['counts']
                    if version < 3:
                        entry['cpu_s'] = entry.pop('cpu')[0]
                    if version == 1:
                        del entry['alone']
                CPU['save'](path, main)
                cli = self.cli('--ledger', str(path), '--json')
                self.assertEqual(cli.returncode, 0, cli.stdout + cli.stderr)
                expected = result if version != 1 else dict(result, swings=[], warnings=[])
                self.assertEqual(json.loads(cli.stdout), expected)

    def test_ledger_fold_alone_history(self):
        self.reference_case()
        old = self.main['binaries']['pkg::suite']
        old['cpu'] = [1.2, 1.6, 1.5]
        old['tests'].update(a=[0.1], gone=[0.2])
        old['alone'] = {'z': [0.01, 0.02, 0.025], 'a': [0.01], 'gone': [0.2]}
        for cpu in (0.03, None, 'absent'):
            with self.subTest(cpu=cpu):
                self.results['references'] = [] if cpu == 'absent' else [self.reference('z', cpu_s=cpu)]
                folded = self.folded(self.main)
                self.assertEqual(folded['ledger'], 7)
                self.assertEqual(folded['binaries']['pkg::suite']['cpu'], [1.6, 1.5, 1.5])
                self.assertEqual(folded['binaries']['pkg::suite']['alone'],
                    {'z': [0.02, 0.025, 0.03] if cpu == 0.03 else [0.01, 0.02, 0.025], 'a': [0.01]})
                self.assertNotIn('gone', folded['binaries']['pkg::suite']['tests'])
        self.results['references'] = [self.reference('z', cpu_s=0)]
        self.assertEqual(self.folded(self.main)['binaries']['pkg::suite']['alone']['z'], [0.02, 0.025, 0])
        self.results['cancelled'] = 'wall-hard'
        self.results['tests'][0]['outcome'] = 'starved'
        self.run['starved'] = True
        self.assertEqual(self.folded(self.main)['binaries']['pkg::suite']['alone'],
                         {name: old['alone'][name] for name in ('a', 'z')})
        self.assertEqual(self.folded(self.main)['binaries']['pkg::suite']['cpu'], old['cpu'])
        path = self.root / 'folded.json'
        CPU['save'](path, self.folded(self.main))
        self.assertEqual(CPU['ledger'](path)['ledger'], 7)

    def ledger_entry(self, cpu, tree='temper', layer='domain', tests=None, alone=None, counts=None, **fields):
        return dict(tree=tree, layer=layer, cpu=cpu, tests=tests or {}, alone=alone or {}, counts=counts or [], **fields)

    def ledger_with_empty_checks(self, **fields):
        return dict(self.main, binaries={name: dict(entry, checks={})
                                        for name, entry in self.main['binaries'].items()}, **fields)

    def ledger_case(self):
        self.main = dict(ledger=4, profile='default', binaries={
            'temper-a::domain': self.ledger_entry([50], tests={'z': [1, 2, 3]}),
            'temper-b::domain': self.ledger_entry([70]),
            'temper-d::domain': self.ledger_entry([7]),
            'skein-c::io': self.ledger_entry([2], tree='skein', layer='io')},
            budgets={'temper': {'domain': {'ceiling_s': 141, 'lowest_s': 118.4}}}, moves=[])
        self.limits = {'gate': {'default': {
            'references': {'domain': 0.2, 'system': 0.6, 'simulated': 1},
            'temper': {'ideal_s': 100, 'domain': {'cpu_s': 141},
                       'system': {'cpu_s': 30}, 'simulated': {'cpu_s': 100}}}}}
        self.results.update(layers=['domain', 'system', 'io', 'simulated'], selected=2, unobserved=[], cancelled=None,
            processes=[self.process(['z', 'new'], binary_id='temper-a::domain', layer='domain',
                                    user_s=54, system_s=1)],
            tests=[self.entry('z', binary_id='temper-a::domain', wall_s=4),
                   self.entry('new', binary_id='temper-a::domain', wall_s=0.5)],
            workspace=[dict(binary_id=binary, tree='temper', layer='domain', listed=listed)
                       for binary, listed in [('temper-a::domain', True), ('temper-b::domain', False),
                                              ('temper-d::domain', True)]])

    def held_case(self, head=132, main=120):
        self.ledger_case()
        self.main['binaries'] = {'temper-a::domain': self.ledger_entry([main])}
        self.results['workspace'] = self.results['workspace'][:1]
        self.results['processes'][0].update(user_s=head, system_s=0)

    def folded(self, ledger=None):
        result = self.summary(self.limits, ledger=ledger)
        return CPU['fold_ledger'](self.directory, result, self.limits, ledger)

    def checks_case(self, *, tests=None, checks=None):
        self.main = dict(ledger=7, profile='default', binaries={
            'pkg::suite': self.ledger_entry([1.5], layer='simulated',
                                           tests=tests, checks=checks or {})}, budgets={}, moves=[])
        self.results['selected_layers'] = ['simulated', 'step']
        self.limits = {'gate': {'default': {'references': {}}}}

    def run_check_tests(self, binary, names, **fields):
        index = len(self.results['processes'])
        self.results['processes'].append(self.process(names, binary_id=binary, layer='step', **fields))
        self.results['tests'].extend(self.entry(name, binary_id=binary, process=index) for name in names)
        self.results['selected'] += len(names)

    def test_checks_lost_tests_are_notes_and_lists_are_bounded(self):
        self.checks_case(tests={f'lost_{index:02d}': [1] for index in range(12)})
        names = ', '.join(f'lost_{index:02d}' for index in range(10))
        note = f"checks note: pkg::suite: 12 tests main ran didn't run at the head: {names}, ... (2 more)"
        for gate in (False, True):
            result = self.summary(self.limits, gate=gate, ledger=self.main)
            self.assertEqual(result['over_budget'], [])
            self.assertEqual(result['warnings'], [note])
        path = self.root / 'main.json'
        CPU['save'](path, self.main)
        cli = self.cli('--ledger', str(path), '--gate')
        self.assertEqual(cli.returncode, 0, cli.stdout + cli.stderr)
        self.assertIn('warning: ' + note, cli.stdout)

    def test_checks_a_test_moved_to_another_binary_passes(self):
        self.checks_case(tests={'z': [1], 'moved': [1]})
        self.results['tests'].append(self.entry('moved', binary_id='lower', process=1))
        self.results['processes'].append(self.process(['moved'], binary_id='lower', layer='step'))
        self.results['selected'] += 1
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['warnings'], [])
        self.assertEqual(len(result['check_moves']), 1)
        self.results['cancelled'] = 'wall-hard'
        self.results['processes'].pop()
        self.results['tests'][-1]['process'] = None
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['warnings'], [])
        self.assertEqual(len(result['check_moves']), 1)

    def test_checks_moves_follow_new_module_paths_and_report_both_names(self):
        self.checks_case(tests={'before::moved': [1], 'before::already_there': [1]})
        self.main['binaries']['older'] = self.ledger_entry(
            [1], layer='step', tests={'after::already_there': [1]})
        self.run_check_tests('lower', ['after::moved'])
        self.run_check_tests('older', ['after::already_there'])
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['check_moves'], [{
            'from': dict(binary_id='pkg::suite', test_name='before::moved'),
            'to': dict(binary_id='lower', test_name='after::moved')}])
        self.assertEqual(result['over_budget'], [])
        note, = result['warnings']
        self.assertTrue(note.endswith(': before::already_there'))

        del self.main['binaries']['pkg::suite']['tests']['before::already_there']
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertEqual([line for line in output.getvalue().splitlines() if line.startswith('check moves:')],
                         ['check moves: pkg::suite: 1'])
        self.assertIn('  moved test: before::moved to lower after::moved', output.getvalue())

    def test_checks_move_pairs_each_new_test_once_in_name_order(self):
        self.checks_case(tests={'z_old::round_trip': [1]})
        self.main['binaries']['source'] = self.ledger_entry(
            [1], layer='step', tests={'a_old::round_trip': [1]})
        names = ['z_new::round_trip']
        self.results['processes'].append(self.process(names, binary_id='lower', layer='step'))
        self.results['tests'].append(self.entry(names[0], binary_id='lower', process=1))
        self.results['selected'] += 1
        result = self.summary(self.limits, gate=True, ledger=self.main)
        move, = result['check_moves']
        self.assertEqual(move, {
            'from': dict(binary_id='source', test_name='a_old::round_trip'),
            'to': dict(binary_id='lower', test_name='z_new::round_trip')})
        self.assertEqual(result['over_budget'], [])
        note, = result['warnings']
        self.assertTrue(note.endswith(': z_old::round_trip'))

        names.append('a_new::round_trip')
        self.results['tests'].append(self.entry(names[1], binary_id='lower', process=1))
        self.results['selected'] += 1
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['check_moves'], [
            dict(move, to=dict(binary_id='lower', test_name='a_new::round_trip')),
            {'from': dict(binary_id='pkg::suite', test_name='z_old::round_trip'), 'to': move['to']}])
        self.assertEqual(result['over_budget'], [])

    def test_checks_binary_moved_out_needs_a_moved_reason_for_its_counts(self):
        self.checks_case(tests={'a': [1]}, checks={'seed': 2})
        self.results.update(selected=0, tests=[], processes=[])
        self.results['workspace'][0].update(layer='real-loop', listed=False)
        result = self.summary(self.limits, gate=True, ledger=self.main)
        line, = result['over_budget']
        self.assertIn('layer checks lost: temper default simulated: pkg::suite', line)
        self.assertIn('moved to unselected layer: real-loop', line)
        self.assertIn('seed: 2 at main, 0 at the head', line)
        note, = result['warnings']
        self.assertTrue(note.endswith(': a'))
        reason = dict(binary='pkg::suite', checks={'seed': 2}, kind='removed',
                      why='No longer in the run.', by='Maintainer')
        self.limits['gate']['default']['check_reasons'] = [reason]
        self.assertTrue(self.summary(self.limits, ledger=self.main)['over_budget'])
        reason['kind'] = 'moved'
        result = self.summary(self.limits, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(result['warnings'], [note])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertIn('check reason applied: ' + result['check_reasons'][0], output.getvalue())

    def test_checks_existing_binary_does_not_mask_loss_or_take_an_automatic_move(self):
        self.checks_case(tests={'shared': [1], 'old::round_trip': [1]})
        self.main['binaries']['other'] = self.ledger_entry([1], layer='step', tests={'shared': [1]})
        self.run_check_tests('other', ['shared', 'new::round_trip'])
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['check_moves'], [])
        self.assertEqual(result['over_budget'], [])
        note, = result['warnings']
        self.assertTrue(note.endswith(': old::round_trip, shared'))

    def test_checks_unlisted_binary_in_selected_package_has_zero_checks(self):
        self.checks_case(tests={'kept_at_main': [1]}, checks={'seed': 2})
        self.results.update(selected=0, tests=[], processes=[], selected_packages=['other'])
        self.results['workspace'][0]['listed'] = False
        self.assertEqual(self.summary(self.limits, gate=True, ledger=self.main)['over_budget'], [])
        self.results['selected_packages'].append('pkg')
        result = self.summary(self.limits, gate=True, ledger=self.main)
        line, = result['over_budget']
        self.assertTrue(result['warnings'][0].endswith(': kept_at_main'))
        self.assertIn('seed: 2 at main, 0 at the head', line)
        entry = self.folded(self.main)['binaries']['pkg::suite']
        self.assertEqual((entry['tests'], entry['checks']), ({}, {}))

    def test_checks_partial_binary_compares_selected_names_and_skips_counts(self):
        self.checks_case(tests={'z': [1], 'a': [1], 'unobserved': [1], 'deleted': [1]}, checks={'seed': 2})
        self.results.update(selected=3, cancelled='wall-hard',
                            unobserved=[dict(binary_id='pkg::suite', test_name='unobserved')])
        self.results['processes'][0]['tests'] = ['z']
        self.results['tests'][1]['outcome'] = 'cancelled'
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        notes = [warning for warning in result['warnings'] if warning.startswith('checks note:')]
        note, = notes
        self.assertTrue(note.endswith(': deleted'))
        entry = self.folded(self.main)['binaries']['pkg::suite']
        self.assertEqual(set(entry['tests']), {'z', 'a', 'unobserved'})
        self.assertEqual(entry['checks'], {'seed': 2})

    def test_checks_follow_a_split_and_detect_less_work_across_it(self):
        self.checks_case(tests={'z': [1], 'a': [1], 'split::move': [1]}, checks={'store-check': 8})
        self.results['processes'][0]['checks'] = {'store-check': 3}
        self.run_check_tests('lower', ['split::move'], checks={'store-check': 5})
        result = self.summary(self.limits, gate=True, ledger=self.main)
        move, = result['check_moves']
        self.assertEqual(move['to']['binary_id'], 'lower')
        self.assertEqual(result['over_budget'], [])
        self.results['processes'][-1]['checks'] = {'store-check': 4}
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertIn('checks across: lower, pkg::suite', line)
        self.assertIn('store-check: 8 at main, 7 at the head', line)

    def test_checks_existing_binary_cannot_cover_fewer_checks(self):
        for outcome in ('starved', 'passed'):
            with self.subTest(outcome=outcome):
                self.checks_case(tests={'old::moved': [1]}, checks={'store-check': 100})
                self.main['binaries']['other'] = self.ledger_entry(
                    [1], layer='step', tests={'stable': [1]}, checks={'store-check': 10})
                self.results.update(processes=[self.process(['z', 'a'], checks={'store-check': 10})],
                                    tests=[self.entry('z'), self.entry('a')], selected=2)
                self.run_check_tests('other', ['new::moved', 'stable'], checks={'store-check': 100})
                self.results['tests'][-1]['outcome'] = outcome
                result = self.summary(self.limits, gate=True, ledger=self.main)
                self.assertEqual(result['check_moves'], [])
                self.assertTrue(result['warnings'][-1].endswith(': old::moved'))
                self.assertEqual(result['verdict'], 'over budget')
                line, = result['over_budget']
                self.assertIn('temper default simulated: pkg::suite', line)
                self.assertIn('store-check: 100 at main, 10 at the head', line)
                self.assertNotIn('checks across:', line)

    def test_checks_partial_split_checks_each_whole_binary(self):
        self.checks_case(tests={'split::one': [1]}, checks={'store-check': 100})
        self.main['binaries']['other'] = self.ledger_entry(
            [1], layer='step', tests={'split::two': [1]}, checks={'store-check': 20})
        self.results['processes'][0]['checks'] = {'store-check': 10}
        self.run_check_tests('other', ['stable'], checks={'store-check': 19})
        self.run_check_tests('lower', ['new::one', 'new::two', 'wait'], checks={'store-check': 91})
        self.results['tests'][-1]['outcome'] = 'starved'
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(len(result['check_moves']), 2)
        source, other = result['over_budget']
        self.assertIn('temper default simulated: pkg::suite', source)
        self.assertIn('store-check: 100 at main, 10 at the head', source)
        self.assertIn('temper default step: other', other)
        self.assertIn('store-check: 20 at main, 19 at the head', other)

    def test_checks_prints_ten_move_pairs_but_keeps_all_in_json(self):
        self.checks_case(tests={f'before::test_{index:02}': [1] for index in range(12)})
        self.run_check_tests('lower', [f'after::test_{index:02}' for index in range(12)])
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(len(result['check_moves']), 12)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertEqual(output.getvalue().count('  moved test: '), 10)
        self.assertIn('  2 more moved tests', output.getvalue())

    def test_checks_skips_caller_test_filter_with_one_warning(self):
        self.checks_case(tests={'omitted': [1]}, checks={'seed': 2})
        self.results['test_filtered'] = True
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(result['warnings'], ['checks comparison skipped: the run used a caller test filter'])

    def test_checks_gone_binaries_only_in_selected_layers(self):
        self.checks_case()
        for binary, layer in [('selected', 'step'), ('unselected', 'real-loop')]:
            self.main['binaries'][binary] = self.ledger_entry([1], layer=layer, tests={binary: [1]})
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        note, = result['warnings']
        self.assertTrue(note.endswith(': selected'))

    def test_checks_newly_ignored_test_is_noted_when_the_binary_runs_other_tests(self):
        self.checks_case(tests={'newly_ignored': [1]})
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        note, = result['warnings']
        self.assertTrue(note.endswith(': newly_ignored'))

    def test_checks_loses_every_test_when_a_listed_binary_is_entirely_ignored(self):
        self.checks_case(tests={'first_ignored': [1], 'second_ignored': [1]}, checks={'seed': 2})
        self.results.update(selected=0, tests=[])
        for processes in ([], [self.process([], kind='tests'), self.process(['first_ignored'], kind='reference')]):
            with self.subTest(processes=processes):
                self.results['processes'] = processes
                result = self.summary(self.limits, gate=True, ledger=self.main)
                line, = result['over_budget']
                self.assertIn('seed: 2 at main, 0 at the head', line)
                note, = result['warnings']
                self.assertTrue(note.endswith(': first_ignored, second_ignored'))

    def test_checks_check_totals_compare_exactly_and_ignore_diagnostics(self):
        self.checks_case(checks={'store-check': 10})
        self.results['processes'][0].update(tests=['z'], checks={'store-check': 4, 'seed': 1})
        self.results['processes'].extend([
            self.process(['a'], kind='fresh'), self.process(['a'], kind='reference', checks={'store-check': 100})])
        self.results['tests'][1]['process'] = 1
        for head in (9, 10, 11):
            with self.subTest(head=head):
                self.results['processes'][1]['checks'] = {'store-check': head - 4, 'seed': 2}
                result = self.summary(self.limits, gate=True, ledger=self.main)
                self.assertEqual(result['checks'], {'pkg::suite': {'store-check': head, 'seed': 3}})
                if head == 9:
                    line, = result['over_budget']
                    self.assertTrue(line.startswith('layer checks lost: temper default simulated: pkg::suite\n'))
                    self.assertIn('store-check: 10 at main, 9 at the head', line)
                    self.assertIn('[[gate.default.check_reasons]]', line)
                else:
                    self.assertEqual(result['over_budget'], [])
        self.results['processes'][1]['checks']['store-check'] = 5
        self.limits['gate']['default']['check_reasons'] = [
            dict(binary='pkg::suite', checks={'store-check': 1}, kind='budget',
                 why='The user approved sampling one fewer commit.', by='the user')]
        self.assertIn('store-check: 10 at main, 9 at the head',
                      self.summary(self.limits, gate=True, ledger=self.main)['over_budget'][0])
        self.main['check_reasons'] = self.limits['gate']['default']['check_reasons']
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        self.assertIn('matched store-check', result['check_reasons'][0])
        folded = self.folded(self.main)
        self.assertEqual(folded['spent_check_reasons'], self.main['check_reasons'])
        path = self.root / 'approved.json'
        CPU['save'](path, folded)
        self.results['processes'][1]['checks']['store-check'] = 4
        result = self.summary(self.limits, gate=True, ledger=CPU['ledger'](path))
        self.assertIn('store-check: 9 at main, 8 at the head', result['over_budget'][0])
        self.assertEqual(result['check_reasons'], [])

    def test_checks_stale_reason_warns(self):
        self.checks_case(checks={'seed': 2})
        self.results['processes'][0]['checks'] = {'seed': 2}
        self.limits['gate']['default']['check_reasons'] = [
            dict(binary='pkg::suite', checks={'seed': 1}, kind='duplicate',
                 why='Another test covers it.', by='Maintainer')]
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(result['check_reasons'], [])
        warning, = result['warnings']
        self.assertIn('stale check reason: pkg::suite', warning)

    def test_checks_reason_covers_only_the_change_that_adds_it(self):
        self.checks_case(checks={'seed': 12})
        limits = self.limits['gate']['default']
        reason = dict(binary='pkg::suite', checks={'seed': 1}, kind='removed', why='Dead code.', by='Maintainer')
        limits['check_reasons'] = [reason]
        self.results['processes'][0]['checks'] = {'seed': 11}
        first_run = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(first_run['over_budget'], [])
        self.assertIn('matched seed', first_run['check_reasons'][0])

        landed = CPU['fold_ledger'](self.directory, first_run, self.limits, self.main)
        path = self.root / 'checks.json'
        CPU['save'](path, landed)
        main = CPU['ledger'](path)
        self.assertEqual(main['check_reasons'], [reason])

        self.results['processes'][0]['checks'] = {'seed': 10}
        for reasons in ([reason], [reason, dict(reason)], []):
            with self.subTest(reasons=reasons):
                limits['check_reasons'] = reasons
                result = self.summary(self.limits, gate=True, ledger=main)
                self.assertIn('seed: 11 at main, 10 at the head', result['over_budget'][0])
                self.assertEqual(result['check_reasons'], [])
                self.assertEqual(result['warnings'], [])
        self.assertEqual(self.folded(main)['check_reasons'], [])

        for version, reasons in ((5, [reason]), (6, [reason]), (7, {}), (7, [dict(reason, by='')])):
            with self.subTest(version=version, reasons=reasons):
                CPU['save'](path, dict(landed, ledger=version, check_reasons=reasons))
                with self.assertRaisesRegex(ValueError, 'ledger keys|check_reasons'):
                    CPU['ledger'](path)

    def test_checks_ledger_v6_upgrades_reasons_and_preserves_counts(self):
        self.checks_case(checks={'seed': 12})
        counts = [{'instructions': 5, 'commit': None}]
        self.main['binaries']['pkg::suite']['counts'] = counts
        budget = dict(binary='pkg::suite', kind='budget', checks={'seed': 1}, by='the user', why='Approved.')
        legacy = dict(binary='pkg::suite', kind='renamed', tests=['old'], to=['new'], by='Maintainer', why='Renamed.')
        retired_budget = dict(binary='pkg::suite', kind='budget', tests=['a'], by='the user', why='Approved.')
        path = self.root / 'ledger-v6.json'
        CPU['save'](path, dict(self.main, ledger=6, coverage_reasons=[budget, legacy],
                              spent_coverage_reasons=[retired_budget, budget]))
        upgraded = CPU['ledger'](path)
        self.assertEqual(upgraded, dict(self.main, check_reasons=[budget], spent_check_reasons=[budget]))
        self.assertEqual(upgraded['binaries']['pkg::suite']['counts'], counts)

    def test_checks_ledger_versions_and_whole_counts(self):
        self.checks_case(tests={'a': [1]})
        path = self.root / 'checks.json'
        old = dict(self.main, ledger=5, binaries={'pkg::suite': self.ledger_entry([1.5], layer='simulated')})
        CPU['save'](path, old)
        self.assertEqual(CPU['ledger'](path)['binaries']['pkg::suite']['checks'], {})
        self.results['processes'][0]['checks'] = {'store-check': 5}
        folded = self.folded(self.main)
        self.assertEqual(folded['ledger'], 7)
        self.assertEqual(folded['binaries']['pkg::suite']['checks'], {'store-check': 5})
        CPU['save'](path, folded)
        self.assertEqual(CPU['ledger'](path), folded)
        self.results['processes'][0]['checks'] = {'store-check': 1}
        self.results['tests'][0]['outcome'] = 'starved'
        result = self.summary(self.limits, gate=True, ledger=folded)
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(self.folded(folded)['binaries']['pkg::suite']['checks'], {'store-check': 5})

    def instruction_case(self, head, main, *, lowest=100, ceiling=200):
        billion = 10**9
        self.held_case(head=160)
        self.results['counting'] = dict(counted=True, why=None)
        self.results['processes'][0]['instructions'] = head * billion
        self.main['binaries']['temper-a::domain']['counts'] = [dict(commit=None, instructions=main * billion)]
        self.limits['gate']['default']['temper']['domain'].update(
            instructions=ceiling * billion, ideal_instructions=50 * billion)
        if lowest is not None:
            self.main['ledger'] = 5
            self.main['budgets']['temper']['domain'].update(
                instructions_ceiling=ceiling * billion, instructions_lowest=lowest * billion)

    def test_instruction_verdict_at_thresholds(self):
        for head, main, red, warning in (
                (102, 100, None, None),
                (103, 100, 'layer instruction growth', None),
                (111, 110, 'layer over budget', 'layer instruction drift'),
                (113, 111, None, 'layer over budget at main'),
                (114, 111, 'layer over budget', None),
                (108, 108, None, 'layer instruction drift'),
                (107, 107, None, None)):
            with self.subTest(head=head, main=main):
                self.instruction_case(head, main)
                result = self.summary(self.limits, gate=True, ledger=self.main)
                row = result['layers'][0]
                self.assertEqual((row['cpu_s'], row['budget_s'], row['main_s']), (160, 131, 120))
                self.assertEqual(row['instructions_budget'], 110 * 10**9)
                self.assertEqual(row['instructions_ceiling'], 200 * 10**9)
                self.assertEqual(row['ideal_instructions'], 50 * 10**9)
                self.assertAlmostEqual(row['instructions_growth'], (head - main) * 100 / main)
                self.assertEqual(len(result['warnings']), int(warning is not None))
                if warning:
                    self.assertTrue(result['warnings'][0].startswith(f'{warning}: temper default domain'))
                self.assertEqual(len(result['over_budget']), int(red is not None))
                if red:
                    line = result['over_budget'][0]
                    self.assertTrue(line.startswith(f'{red}: temper default domain: {head * 10**9} instructions, '
                                                    'budget 110000000000 instructions, ceiling 200000000000 instructions'))
                    self.assertIn(f'at main {main * 10**9} instructions, growth ', line)
                    self.assertIn(f'temper-a::domain: {head * 10**9} instructions, +', line)
                    self.assertTrue(line.endswith('\n' + REPAIR_LINE))
                    advisory = self.summary(self.limits, ledger=self.main)
                    self.assertEqual(advisory['over_budget'], [])
                    self.assertIn(line.removesuffix('\n' + REPAIR_LINE), advisory['warnings'])

        self.instruction_case(102, 100)
        self.results['processes'][0]['instructions'] += 1
        self.assertTrue(self.summary(self.limits, gate=True, ledger=self.main)['over_budget'])

    def test_instruction_growth_floor_at_threshold(self):
        for main in (0, 1):
            with self.subTest(main=main):
                self.instruction_case(main + 1, main, lowest=main)
                result = self.summary(self.limits, gate=True, ledger=self.main)
                self.assertEqual(result['over_budget'], [])
                self.assertIn('1000000000 instruction growth floor', result['warnings'][0])
                self.results['processes'][0]['instructions'] += 1
                line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
                self.assertTrue(line.startswith('layer instruction growth: temper default domain:'))
                self.assertIn('1000000000 instruction growth floor', line)
                self.assertTrue(line.endswith('\n' + REPAIR_LINE))

    def test_cpu_only_move_credits_growth_at_threshold(self):
        self.instruction_case(107, 100)
        self.main['binaries']['temper-a::domain']['cpu'] = [0.3]
        move = {'from': 'temper.simulated', 'to': 'temper.domain', 'cpu_s': 0.015,
                'why': 'Test the mechanics lower.'}
        self.limits['gate']['default']['moves'] = [move, dict(move)]
        self.main['moves'] = [dict(move)]
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_budget'], 110 * 10**9)
        self.assertEqual(result['over_budget'], [])
        self.assertIn('5000000000 instructions of credit from new moves', result['warnings'][0])

        self.results['processes'][0]['instructions'] += 1
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertTrue(line.startswith('layer instruction growth: temper default domain:'))
        self.assertIn('growth allowance 7000000000 instructions', line)
        self.assertTrue(line.endswith('\n' + REPAIR_LINE))

        self.results['processes'][0]['instructions'] -= 1
        budget = self.main['budgets']['temper']['domain']
        budget['instructions_lowest'] = 96 * 10**9
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertTrue(line.startswith('layer over budget: temper default domain:'))
        budget['instructions_lowest'] = 100 * 10**9
        self.main['binaries']['temper-a::domain']['cpu'] = [0]
        self.assertTrue(self.summary(self.limits, gate=True, ledger=self.main)['over_budget'])

    def test_instruction_move_credits_growth_at_threshold(self):
        self.instruction_case(16, 10, lowest=10)
        profile = self.limits['gate']['default']
        profile['temper']['simulated'].update(cpu_s=150, instructions=200 * 10**9)
        profile['moves'] = [{'from': 'temper.simulated', 'to': 'temper.domain', 'cpu_s': 120,
                             'instructions': 5 * 10**9, 'why': 'Test the mechanics lower.'}]
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_budget'], 25 * 10**9)
        self.assertEqual(result['over_budget'], [])
        warning, = result['warnings']
        self.assertIn('1000000000 instruction growth floor', warning)
        self.assertIn('5000000000 instructions of credit from new moves', warning)

        self.results['processes'][0]['instructions'] += 1
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertIn('growth allowance 6000000000 instructions', line)
        self.assertTrue(line.endswith('\n' + REPAIR_LINE))

    def test_accepted_level_passes_growth_up_to_it(self):
        self.instruction_case(106, 100)
        self.limits['gate']['default']['temper']['domain']['accepted_instructions'] = 106 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['over_budget'], [])
        self.assertIn("growth allowance 6000000000 instructions (the user's accepted level of 106000000000 "
                      'instructions)', result['warnings'][0])

        self.results['processes'][0]['instructions'] += 1
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertTrue(line.startswith('layer instruction growth: temper default domain:'))
        self.assertIn("the user's accepted level of 106000000000 instructions", line)
        self.assertTrue(line.endswith('\n' + REPAIR_LINE))

    def test_accepted_level_floors_the_held_instruction_budget_above_the_ceiling(self):
        self.instruction_case(120, 100, lowest=70, ceiling=115)
        self.limits['gate']['default']['temper']['domain']['accepted_instructions'] = 120 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        row = result['layers'][0]
        self.assertEqual((row['main_instructions_budget'], row['instructions_budget']), (120 * 10**9,) * 2)
        self.assertEqual(row['instructions_ceiling'], 115 * 10**9)
        self.assertEqual(result['over_budget'], [])
        folded = self.folded(self.main)['budgets']['temper']['domain']
        self.assertEqual(folded['instructions_ceiling'], 115 * 10**9)
        self.assertEqual(folded['instructions_lowest'], 70 * 10**9)

        self.results['processes'][0]['instructions'] += 1
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertTrue(line.startswith('layer over budget: temper default domain:'))
        self.assertIn('budget 120000000000 instructions, ceiling 115000000000 instructions', line)

    def test_instruction_budget_holds_its_calculated_value_without_an_accepted_level(self):
        self.instruction_case(110, 110)
        result = self.summary(self.limits, gate=True, ledger=self.main)
        row = result['layers'][0]
        self.assertEqual((row['main_instructions_budget'], row['instructions_budget']), (110 * 10**9,) * 2)
        self.assertEqual(result['over_budget'], [])

        self.results['processes'][0]['instructions'] += 1
        line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
        self.assertIn('budget 110000000000 instructions', line)

    def test_accepted_level_below_the_held_instruction_budget_leaves_it_intact(self):
        self.instruction_case(110, 110)
        without_level = self.summary(self.limits, gate=True, ledger=self.main)
        self.limits['gate']['default']['temper']['domain']['accepted_instructions'] = 105 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        row = result['layers'][0]
        self.assertEqual((row['main_instructions_budget'], row['instructions_budget']), (110 * 10**9,) * 2)
        self.assertEqual(result, without_level)

    def test_move_out_does_not_credit_growth(self):
        self.instruction_case(103, 100)
        for fields in ({}, {'instructions': 5 * 10**9}):
            with self.subTest(fields=fields):
                self.limits['gate']['default']['moves'] = [dict(fields, **{
                    'from': 'temper.domain', 'to': 'temper.step', 'cpu_s': 12,
                    'why': 'Test the mechanics lower.'})]
                line, = self.summary(self.limits, gate=True, ledger=self.main)['over_budget']
                self.assertTrue(line.startswith('layer instruction growth: temper default domain:'))
                self.assertNotIn('credit from new moves', line)

    def test_instruction_verdict_uses_layer_compared_with_main(self):
        self.instruction_case(105, 100)
        old = self.ledger_entry([10], counts=[dict(commit=None, instructions=200 * 10**9)])
        self.main['binaries']['unlisted'] = old
        self.results['workspace'].append(dict(binary_id='unlisted', tree='temper', layer='domain', listed=False))
        self.main['budgets']['temper']['domain'].update(
            instructions_ceiling=400 * 10**9, instructions_lowest=300 * 10**9)
        self.limits['gate']['default']['temper']['domain']['instructions'] = 400 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        row = result['layers'][0]
        self.assertEqual((row['instructions'], row['main_instructions']), (305 * 10**9, 300 * 10**9))
        self.assertEqual(result['over_budget'], [])
        self.results['processes'][0]['instructions'] += 2 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual([binary['binary_id'] for binary in result['layers'][0]['grew']], ['temper-a::domain'])
        self.assertIn('growth 2.33%', result['over_budget'][0])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        line = next(line for line in output.getvalue().splitlines() if line.startswith('layer temper domain:'))
        for figure in ('ceiling instructions 400000000000', 'budget instructions 330000000000',
                       'lowest instructions 300000000000', 'ideal instructions 50000000000',
                       'instruction growth 2.33%'):
            self.assertIn(figure, line)

    def test_instruction_ceiling_and_ledger_are_used_by_cpu_summary_cli(self):
        self.instruction_case(103, 100)
        self.write()
        budget = self.root / 'budgets.toml'
        budget.write_text(CPU['toml_config'](self.limits))
        ledger = self.root / 'ledger.json'
        CPU['save'](ledger, self.main)
        args = ('--budgets', str(budget), '--gate', '--json')
        whole = self.cli(*args, '--ledger', str(ledger))
        self.assertEqual(whole.returncode, 1, whole.stdout + whole.stderr)
        result = json.loads(whole.stdout)
        self.assertEqual(result['layers'][0]['instructions_growth'], 3.0)
        self.assertIn('growth 3.00%', result['over_budget'][0])
        local = self.cli(*args)
        self.assertEqual(local.returncode, 0, local.stdout + local.stderr)
        row = json.loads(local.stdout)['layers'][0]
        self.assertEqual(row['instructions_budget'], row['instructions_ceiling'])
        self.assertIsNone(row['instructions_growth'])

    def test_instruction_unavailability_warns_and_cpu_only_layers_still_judge(self):
        for missing in ('run', 'head', 'main', 'both'):
            with self.subTest(missing=missing):
                self.instruction_case(200, 100)
                if missing == 'run':
                    self.results['counting'] = dict(counted=False, why='no counter')
                if missing in ('head', 'both'):
                    self.results['processes'][0]['instructions'] = None
                if missing in ('main', 'both'):
                    self.main['binaries']['temper-a::domain']['counts'] = []
                self.results['processes'].append(self.process([], layer='system', binary_id='other', user_s=40))
                result = self.summary(self.limits, gate=True, ledger=self.main)
                self.assertEqual(len(result['over_budget']), 1)
                self.assertIn('temper default system:', result['over_budget'][0])
                self.assertEqual(len(result['warnings']), 2)
                why, comparison = result['warnings']
                self.assertIn('instruction budget enforcement off:', why)
                self.assertIn({'run': 'no counter', 'head': 'the head', 'main': 'main',
                               'both': 'the head and main'}[missing], why)
                self.assertIn('temper default domain: 160.00 CPU s', comparison)
                self.assertNotIn(REPAIR_LINE, comparison)

    def test_instruction_lowest_seeds_at_main_then_only_falls(self):
        self.instruction_case(90, 100, lowest=None)
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_budget'], 110 * 10**9)
        self.main = self.folded(self.main)
        self.assertEqual(self.main['budgets']['temper']['domain']['instructions_lowest'], 90 * 10**9)
        self.results['processes'][0]['instructions'] = 91 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_budget'], 100 * 10**9)
        self.assertEqual(self.folded(self.main)['budgets']['temper']['domain']['instructions_lowest'], 90 * 10**9)
        self.results['processes'][0]['instructions'] = None
        self.assertEqual(self.folded(self.main)['budgets']['temper']['domain']['instructions_lowest'], 90 * 10**9)
        path = self.root / 'ledger.json'
        CPU['save'](path, self.main)
        self.assertEqual(CPU['ledger'](path), self.main)
        for field, value in (('instructions_ceiling', None), ('instructions_ceiling', True),
                             ('instructions_lowest', 1.5), ('instructions_lowest', -1)):
            with self.subTest(field=field, value=value):
                invalid = copy.deepcopy(self.main)
                invalid['budgets']['temper']['domain'][field] = value
                CPU['save'](path, invalid)
                with self.assertRaisesRegex(ValueError, 'instructions'):
                    CPU['ledger'](path)

    def test_cut_short_binary_uses_its_last_whole_count(self):
        self.instruction_case(300, 100)
        self.results['cancelled'] = 'wall-hard'
        self.results['tests'][0]['outcome'] = 'starved'
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['processes'][0]['instructions'], 300 * 10**9)
        self.assertEqual(result['layers'][0]['instructions'], 100 * 10**9)
        self.assertEqual(result['over_budget'], [])

    def test_only_instruction_moves_shift_instruction_budget(self):
        self.instruction_case(100, 100)
        profile = self.limits['gate']['default']
        profile['temper']['simulated']['instructions'] = 200 * 10**9
        move = dict(cpu_s=12, why='Test the mechanics lower.',
                    **{'from': 'temper.simulated', 'to': 'temper.domain'})
        profile['moves'] = [move]
        self.main['moves'] = [dict(move)]
        self.main['budgets']['temper']['domain']['ceiling_s'] = 153
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_budget'], 110 * 10**9)
        move['instructions'] = 5 * 10**9
        result = self.summary(self.limits, gate=True, ledger=self.main)
        row = result['layers'][0]
        self.assertEqual((row['ceiling_s'], row['budget_s']), (153, 131))
        self.assertEqual((row['instructions_ceiling'], row['instructions_budget']), (205 * 10**9, 115 * 10**9))
        folded = self.folded(self.main)
        path = self.root / 'ledger.json'
        CPU['save'](path, folded)
        self.assertEqual(CPU['ledger'](path), folded)
        del profile['temper']['domain']['instructions']
        result = self.summary(self.limits, gate=True, ledger=self.main)
        self.assertEqual(result['layers'][0]['instructions_ceiling'], 5 * 10**9)
        self.assertIn('160.00 CPU s', result['over_budget'][0])

    def test_ledger_count_history_form_and_older_versions(self):
        self.ledger_case()
        path = self.root / 'ledger.json'
        entry = self.main['binaries']['temper-a::domain']
        entry['counts'] = [dict(commit=None, instructions=0), dict(commit='a' * 40, instructions=900),
                           dict(commit='b' * 64, instructions=950)]
        CPU['save'](path, self.main)
        self.assertEqual(CPU['ledger'](path), self.ledger_with_empty_checks())
        for version in (1, 2, 3):
            with self.subTest(version=version):
                older = copy.deepcopy(self.main)
                older['ledger'] = version
                for binary in older['binaries'].values():
                    del binary['counts']
                    if version < 3:
                        binary['cpu_s'] = binary.pop('cpu')[0]
                    if version == 1:
                        del binary['alone']
                CPU['save'](path, older)
                normalized = CPU['ledger'](path)
                self.assertEqual(normalized, dict(self.main, ledger=version, binaries={
                    name: dict(binary, counts=[], checks={}) for name, binary in self.main['binaries'].items()}))
        invalid = [None, {}, [dict(commit=None, instructions=0)] * 101,
                   [dict(commit=None, instructions=1, other=0)], [{'instructions': 1}],
                   *[[dict(commit=None, instructions=value)] for value in (None, True, 1.5, -1)],
                   *[[dict(commit=value, instructions=1)]
                     for value in ('ABC', 'a' * 39, 'A' * 40, 'a' * 41, 0)]]
        for counts in invalid:
            with self.subTest(counts=counts):
                entry['counts'] = counts
                CPU['save'](path, self.main)
                with self.assertRaises(ValueError):
                    CPU['ledger'](path)
        entry['counts'] = []
        CPU['save'](path, dict(self.main, ledger=3))
        with self.assertRaisesRegex(ValueError, 'keys'):
            CPU['ledger'](path)
        del entry['counts']
        CPU['save'](path, self.main)
        with self.assertRaisesRegex(ValueError, 'keys'):
            CPU['ledger'](path)

    def test_ledger_counts_at_head_main_and_placement(self):
        self.ledger_case()
        for binary, count in [('temper-a::domain', 900), ('temper-b::domain', 800), ('temper-d::domain', 3)]:
            self.main['binaries'][binary]['counts'] = [dict(commit=None, instructions=count)]
        self.main['binaries']['temper-b::domain']['counts'].append(dict(commit=None, instructions=850))
        self.results['processes'][0]['instructions'] = 150
        self.results['workspace'][1]['layer'] = 'system'
        result = self.summary(self.limits, ledger=self.main)
        rows = {(r['tree'], r['layer']): r for r in result['layers']}
        self.assertEqual([(rows[key]['instructions'], rows[key]['main_instructions'])
                          for key in [('skein', 'io'), ('temper', 'domain'), ('temper', 'system')]],
                         [(0, None), (150, 1753), (850, 0)])
        self.assertEqual([(r['instructions'], r['main_instructions']) for r in result['trees']],
                         [(0, None), (1000, 1753)])
        head = CPU['head_binaries'](result['processes'], self.results['workspace'], self.main)
        self.assertEqual(head['temper-b::domain']['instructions'], 850)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        lines = output.getvalue().splitlines()
        for prefix, ending in [('layer skein io:', ', instructions 0, main instructions none'),
                               ('tree skein:', ', instructions 0, main instructions none'),
                               ('layer temper domain:', ', instructions 150, main instructions 1753'),
                               ('tree temper:', ', instructions 1000, main instructions 1753')]:
            self.assertTrue(next(line for line in lines if line.startswith(prefix)).endswith(ending), lines)
        self.main['binaries']['temper-b::domain']['counts'] = []
        result = self.summary(self.limits, ledger=self.main)
        self.assertIsNone(result['trees'][1]['instructions'])
        self.assertIsNone(result['trees'][1]['main_instructions'])

    def test_ledger_fold_counts_keeps_last_100_counted_landings(self):
        self.ledger_case()
        old = self.main['binaries']['temper-a::domain']
        old['counts'] = [dict(commit='a' * 40, instructions=count) for count in range(100)]
        unlisted = self.main['binaries']['temper-b::domain']
        unlisted['counts'] = [dict(commit=None, instructions=800)]
        self.results.update(commit='b' * 40, counting=dict(counted=True, why=None))
        self.results['processes'][0].update(tests=['z'], instructions=100)
        self.results['processes'].append(self.process(['new'], binary_id='temper-a::domain', layer='domain',
                                                      kind='fresh', instructions=50))
        self.results['tests'][1]['process'] = 1
        self.results['processes'].append(self.process(['first'], binary_id='new::domain', layer='domain'))
        self.results['tests'].append(self.entry('first', binary_id='new::domain', process=2))
        self.results['selected'] += 1
        folded = self.folded(self.main)
        self.assertEqual(folded['ledger'], 7)
        self.assertEqual(folded['binaries']['temper-a::domain']['counts'],
                         old['counts'][1:] + [dict(commit='b' * 40, instructions=150)])
        self.assertEqual(len(folded['binaries']['temper-a::domain']['counts']), 100)
        self.assertEqual(folded['binaries']['temper-b::domain'], dict(unlisted, checks={}))
        self.assertEqual(folded['binaries']['new::domain']['counts'], [])
        path = self.root / 'folded.json'
        CPU['save'](path, folded)
        self.assertEqual(CPU['ledger'](path), folded)
        # Whole but partly uncounted leaves the count history untouched.
        self.results['processes'][1]['instructions'] = None
        folded = self.folded(self.main)
        self.assertEqual(folded['binaries']['temper-a::domain']['counts'], old['counts'])
        # A counted landing with no commit still keeps its count.
        self.results['processes'][1]['instructions'] = 0
        self.results['commit'] = None
        self.assertEqual(self.folded(self.main)['binaries']['temper-a::domain']['counts'][-1],
                         dict(commit=None, instructions=100))

    def test_ledger_form_and_refusals(self):
        self.ledger_case()
        path = self.root / 'ledger.json'
        # A ledger is read without today's layer or move tables.
        self.main['binaries']['old'] = self.ledger_entry([0], layer='retired')
        self.main['moves'] = [{'from': 'temper.retired', 'to': 'skein.gone', 'cpu_s': 1, 'why': 'old move'}]
        CPU['save'](path, self.main)
        self.assertEqual(CPU['ledger'](path), self.ledger_with_empty_checks())
        valid = json.dumps(self.main)
        cases = [
            (valid[:-1] + ', "other": 0}', 'keys'),
            (valid.replace('"ledger": 4', '"ledger": 8'), 'version'),
            (valid.replace('"default"', '"slow"'), 'profile'),
            (valid.replace('"temper"', '"tools"'), 'group'),
            (valid.replace('"cpu": [50]', '"cpu": []'), 'one to three figures'),
            (valid.replace('"cpu": [50]', '"cpu": [1, 2, 3, 4]'), 'one to three figures'),
            (valid.replace('"cpu": [50]', '"cpu": 50'), 'one to three figures'),
            (valid.replace('"cpu": [50]', '"cpu": [-1]'), 'finite nonnegative'),
            (valid.replace('"cpu": [50]', '"cpu": [NaN]'), 'finite nonnegative'),
            (valid.replace('"cpu": [50]', '"cpu": [true]'), 'finite nonnegative'),
            (valid.replace('"cpu": [50]', '"cpu": [Infinity]'), 'finite nonnegative'),
            (valid.replace('"cpu": [50]', '"cpu_s": 50'), 'keys'),
            (valid.replace('[1, 2, 3]', '[]'), 'one to three walls'),
            (valid.replace('[1, 2, 3]', '[1, 2, 3, 4]'), 'one to three walls'),
            (valid.replace('"temper-a::domain":', '"":'), 'binary id'),
            (valid.replace('"z":', '"":'), 'test name'),
            (valid.replace(', "why": "old move"', ''), 'move'),
            (valid.replace('"layer": "domain"', '"layer": ""'), 'layer'),
            (valid.replace('"lowest_s": 118.4', '"lowest_s": false'), 'finite nonnegative'),
            (valid.replace('"cpu_s": 1, "why"', '"cpu_s": 0, "why"'), 'positive'),
            (valid.replace('"temper.retired"', '"repository.retired"'), 'TREE.LAYER'),
            (valid.replace('"why": "old move"', '"why": ""'), 'why')]
        for text, words in cases:
            with self.subTest(text=text):
                path.write_text(text)
                with self.assertRaisesRegex(ValueError, words):
                    CPU['ledger'](path)

    def test_ledger_v1_normalizes_and_v2_checks_alone(self):
        self.ledger_case()
        path = self.root / 'ledger.json'
        version2 = copy.deepcopy(self.main)
        version2['ledger'] = 2
        for entry in version2['binaries'].values():
            entry['cpu_s'] = entry.pop('cpu')[0]
            del entry['counts']
        version1 = copy.deepcopy(version2)
        version1['ledger'] = 1
        for entry in version1['binaries'].values():
            del entry['alone']
        CPU['save'](path, version1)
        self.assertEqual(CPU['ledger'](path), self.ledger_with_empty_checks(ledger=1))
        version2['binaries']['temper-a::domain']['alone'] = {'z': [0, 0.02, 0.025]}
        CPU['save'](path, version2)
        normalized = CPU['ledger'](path)
        self.main['binaries']['temper-a::domain']['alone'] = {'z': [0, 0.02, 0.025]}
        self.assertEqual(normalized, self.ledger_with_empty_checks(ledger=2))
        self.assertEqual(normalized['binaries']['temper-a::domain']['cpu'], [50])
        self.assertNotIn('cpu_s', normalized['binaries']['temper-a::domain'])
        CPU['save'](path, dict(self.main, ledger=2))
        with self.assertRaisesRegex(ValueError, 'keys'):
            CPU['ledger'](path)
        invalid = [None, [], {'z': []}, {'z': [1, 2, 3, 4]}, {'gone': [1]},
                   {'z': [-1]}, {'z': [True]}, {'z': [float('inf')]}]
        for alone in invalid:
            with self.subTest(alone=alone):
                data = copy.deepcopy(version2)
                if alone is None:
                    del data['binaries']['temper-a::domain']['alone']
                else:
                    data['binaries']['temper-a::domain']['alone'] = alone
                path.write_text(json.dumps(data))
                with self.assertRaises(ValueError):
                    CPU['ledger'](path)

    def test_ledger_head_main_and_placement(self):
        self.ledger_case()
        self.main['binaries']['temper-a::domain']['cpu'] = [50, 70, 52]
        self.main['binaries']['temper-b::domain']['cpu'] = [60, 64]
        self.limits['gate']['default']['temper']['domain']['cpu_s'] = 100
        result = self.summary(self.limits, ledger=self.main)
        rows = {(r['tree'], r['layer']): r for r in result['layers']}
        self.assertEqual([(r['tree'], r['layer']) for r in result['layers']], [('skein', 'io'), ('temper', 'domain')])
        self.assertEqual([rows['temper', 'domain'][key] for key in ('cpu_s', 'measured_s', 'main_s')], [117, 55, 121])
        self.assertEqual([rows['skein', 'io'][key] for key in ('cpu_s', 'measured_s', 'main_s')], [0, 0, 2])
        self.assertEqual([(r['tree'], r['cpu_s'], r['main_s']) for r in result['trees']],
                         [('skein', 0, 2), ('temper', 117, 121)])
        self.assertEqual(result['trees'][1]['budget_s'], 100 + 30 + 100)
        self.assertEqual(rows['temper', 'domain']['grew'], [dict(binary_id='temper-a::domain', cpu_s=55, main_s=52,
            tests=[dict(test_name='z', wall_s=4, main_wall_s=2),
                   dict(test_name='new', wall_s=0.5, main_wall_s=None)])])
        self.results['workspace'][1]['layer'] = 'system'
        result = self.summary(self.limits, ledger=self.main)
        rows = {r['layer']: r for r in result['layers'] if r['tree'] == 'temper'}
        self.assertEqual((rows['domain']['cpu_s'], rows['domain']['main_s']), (55, 121))
        self.assertEqual((rows['system']['cpu_s'], rows['system']['main_s']), (62, 0))
        self.assertEqual(rows['system']['grew'], [dict(binary_id='temper-b::domain', cpu_s=62, main_s=None, tests=[])])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        self.assertIn('main 121.0 s', output.getvalue())

    def test_ledger_held_red_and_noise(self):
        for head, main, budget, red, inherited in (
                (132, 120, 131, True, False), (132, 131.5, 131, False, True),
                (138, 131.5, 131, False, True), (139, 131.5, 131, True, True),
                (131, 120, 131, False, False), (12.9, 12, 11, False, True), (13.1, 12, 11, True, True)):
            for gate in (False, True):
                with self.subTest(head=head, main=main, gate=gate):
                    self.held_case(head, main)
                    if budget == 11:
                        self.main['budgets']['temper']['domain']['lowest_s'] = 10
                    code, _ = self.execute(self.limits, gate=gate, ledger=self.main)
                    self.assertEqual(code, int(gate and red))
                    result = CPU['summary'](self.directory, self.limits, gate=gate, ledger=self.main)
                    row = result['layers'][0]
                    self.assertEqual((row['budget_s'], row['main_budget_s'], row['over'], row['main_over']),
                                     (budget, budget, red, inherited))
                    if red:
                        line = (f'layer over budget: temper default domain: {head:.2f} CPU s, budget {budget} s, '
                                f'ceiling 141 s, at main {main:.2f} CPU s')
                        self.assertTrue((result['over_budget'] if gate else result['warnings'])[0].startswith(line + '\n'))
                        self.assertEqual(len(row['grew']), 1)
                    elif head > budget:
                        self.assertEqual(result['warnings'], [
                            f'layer over budget at main: temper default domain: {main:.2f} CPU s at main, '
                            f'budget {budget} s; {head:.2f} CPU s at the head'])
                        self.assertEqual(row['grew'], [])
                    self.assertEqual(len(result['over_budget']), int(gate and red))

    def test_ledger_ceiling_reset_and_millisecond_rounding(self):
        self.held_case(head=125)
        for ceiling, lowest, expected in ((150, 118.4, 150), (141.0004, 118.4, 131),
                                           (141.0006, 118.4, 141.0006), (141, 120.0001, 132),
                                           (141, 120.0006, 133), (141, 0.1, 2)):
            with self.subTest(ceiling=ceiling, lowest=lowest):
                self.limits['gate']['default']['temper']['domain']['cpu_s'] = ceiling
                self.main['budgets']['temper']['domain']['lowest_s'] = lowest
                row = self.summary(self.limits, ledger=self.main)['layers'][0]
                self.assertEqual(row['budget_s'], expected)
        self.main['budgets'] = {}
        row = self.summary(self.limits, ledger=self.main)['layers'][0]
        self.assertEqual((row['budget_s'], row['main_budget_s']), (141, None))

    def test_ledger_moves_once_as_whole_multiset(self):
        self.held_case(head=125)
        move = {'from': 'temper.simulated', 'to': 'temper.domain', 'cpu_s': 12, 'why': 'moves down'}
        profile = self.limits['gate']['default']
        profile['moves'] = [move, dict(move)]
        self.main['moves'] = [dict(move)]
        self.main['budgets']['temper'].update(domain={'ceiling_s': 153, 'lowest_s': 118.4},
                                            simulated={'ceiling_s': 88, 'lowest_s': 70})
        # There are two identical moves at the head, only one at main.
        self.results['processes'].append(self.process([], binary_id='other', user_s=0, system_s=0))
        rows = {r['layer']: r for r in self.summary(self.limits, ledger=self.main)['layers']}
        self.assertEqual((rows['domain']['ceiling_s'], rows['domain']['budget_s']), (165, 143))
        self.assertEqual((rows['simulated']['ceiling_s'], rows['simulated']['budget_s']), (76, 65))
        profile['moves'] = [move]
        rows = {r['layer']: r for r in self.summary(self.limits, ledger=self.main)['layers']}
        self.assertEqual(rows['domain']['budget_s'], 131)
        self.assertEqual(rows['simulated']['budget_s'], 77)
        self.main['moves'][0]['why'] = 'another whole move'
        # The explanation belongs to the multiset identity too.
        self.main['budgets']['temper']['domain']['ceiling_s'] = 141
        self.main['budgets']['temper']['simulated']['ceiling_s'] = 100
        rows = {r['layer']: r for r in self.summary(self.limits, ledger=self.main)['layers']}
        self.assertEqual(rows['domain']['budget_s'], 143)
        self.assertEqual(rows['simulated']['budget_s'], 65)
        folded = self.folded(self.main)
        self.assertEqual(folded['moves'], [move])
        self.assertEqual(folded['budgets']['temper']['domain']['lowest_s'], 122.5)
        self.assertEqual(rows['domain']['lowest_s'], 122.5)

    def excluded_layer_case(self):
        self.ledger_case()
        self.results['layers'].append('real-loop')
        self.results['selected_layers'] = ['domain', 'system', 'io', 'simulated', 'checks']
        for binary, listed in (('temper-real::listed', True), ('temper-real::unlisted', False)):
            self.main['binaries'][binary] = self.ledger_entry([500], layer='real-loop',
                                                            tests={'a': [1]}, alone={'a': [1, 2, 3]})
            self.results['workspace'].append(dict(binary_id=binary, tree='temper', layer='real-loop', listed=listed))
        self.main['binaries']['temper-real::gone'] = self.ledger_entry([500], layer='real-loop')
        self.main['budgets']['temper']['real-loop'] = {'ceiling_s': 1, 'lowest_s': 0}
        self.limits['gate']['default']['temper']['real-loop'] = {'cpu_s': 1}

    def test_unselected_layers_have_no_rows_warnings_or_folded_figures(self):
        self.excluded_layer_case()
        for gate in (False, True):
            with self.subTest(gate=gate):
                result = self.summary(self.limits, gate=gate, ledger=self.main)
                self.assertEqual([row['layer'] for row in result['layers']], ['io', 'domain'])
                self.assertEqual(result['warnings'], [])
                self.assertEqual(result['over_budget'], [])
                self.assertEqual(result['swings'], [])
                tree = next(row for row in result['trees'] if row['tree'] == 'temper')
                self.assertEqual((tree['ceiling_s'], tree['budget_s'], tree['cpu_s'], tree['main_s']),
                                 (271, 261, 125, 127))
                folded = CPU['fold_ledger'](self.directory, result, self.limits, self.main)
                self.assertEqual(folded['binaries'], {
                    'temper-a::domain': self.ledger_entry([50, 55], tests={'z': [2, 3, 4], 'new': [0.5]}, checks={}),
                    'temper-b::domain': self.ledger_entry([70], checks={})})
                self.assertEqual(folded['budgets'], {'temper': {
                    'domain': {'ceiling_s': 141, 'lowest_s': 118.4},
                    'system': {'ceiling_s': 30, 'lowest_s': 0},
                    'simulated': {'ceiling_s': 100, 'lowest_s': 0}}})
                output = io.StringIO()
                with contextlib.redirect_stdout(output):
                    CPU['print_summary'](result)
                self.assertNotIn('real-loop', output.getvalue())

    def test_absent_or_null_selected_layers_judges_every_layer(self):
        self.excluded_layer_case()
        for absent in (False, True):
            with self.subTest(absent=absent):
                if absent:
                    self.results.pop('selected_layers')
                else:
                    self.results['selected_layers'] = None
                result = self.summary(self.limits, gate=True, ledger=self.main)
                real = next(row for row in result['layers'] if row['layer'] == 'real-loop')
                self.assertEqual((real['cpu_s'], real['main_s']), (500, 1500))
                self.assertTrue(any('real-loop' in line for line in result['warnings']))
                folded = CPU['fold_ledger'](self.directory, result, self.limits, self.main)
                self.assertIn('temper-real::unlisted', folded['binaries'])
                self.assertIn('real-loop', folded['budgets']['temper'])

    def test_workspace_exclusion_keeps_old_selected_placement_only_at_main(self):
        self.excluded_layer_case()
        self.results['workspace'][1]['layer'] = 'real-loop'
        result = self.summary(self.limits, ledger=self.main)
        domain = next(row for row in result['layers'] if row['layer'] == 'domain')
        self.assertEqual((domain['cpu_s'], domain['main_s']), (55, 127))
        folded = CPU['fold_ledger'](self.directory, result, self.limits, self.main)
        self.assertNotIn('temper-b::domain', folded['binaries'])

    def test_ledger_fold_whole_unlisted_and_gone(self):
        self.ledger_case()
        self.main['binaries']['temper-a::domain']['cpu'] = [60, 64, 61.2]
        self.main['binaries']['temper-a::domain']['tests']['removed'] = [8]
        self.main['binaries']['temper-b::domain']['cpu'] = [50, 70, 52]
        self.results['workspace'][1]['layer'] = 'system'
        self.results['workspace'][0]['layer'] = 'system'
        self.results['processes'][0].update(layer='system', user_s=60)
        # Whole means all selected outcomes observed; failed and crashed count too.
        self.results['tests'][0]['outcome'] = 'crashed'
        self.results['tests'][1]['outcome'] = 'failed'
        self.results['processes'].append(self.process(['z'], binary_id='temper-a::domain',
                                                      layer='system', kind='alone', user_s=2, system_s=0))
        self.results['processes'].append(self.process(['first'], binary_id='new::domain',
                                                     layer='domain', user_s=3, system_s=0))
        self.results['tests'].append(self.entry('first', binary_id='new::domain', process=2))
        self.results['selected'] += 1
        folded = self.folded(self.main)
        self.assertEqual(folded['ledger'], 7)
        self.assertEqual(folded['binaries'], {
            'temper-a::domain': self.ledger_entry([64, 61.2, 61], layer='system',
                                                  tests={'z': [2, 3, 4], 'new': [0.5]}, checks={}),
            'temper-b::domain': self.ledger_entry([50, 70, 52], layer='system', checks={}),
            'new::domain': self.ledger_entry([3], tests={'first': [0.25]}, checks={})})
        path = self.root / 'folded.json'
        CPU['save'](path, folded)
        self.assertEqual(CPU['ledger'](path), folded)
        self.assertEqual(self.main['binaries']['temper-a::domain']['tests']['z'], [1, 2, 3])
        self.assertEqual(self.main['binaries']['temper-a::domain']['cpu'], [60, 64, 61.2])

    def test_ledger_fold_cut_short_keeps_last_whole(self):
        for outcome in ('starved', 'cancelled', 'unobserved', 'no process'):
            with self.subTest(outcome=outcome):
                self.held_case()
                self.main['binaries']['temper-a::domain']['cpu'] = [60, 64, 61.2]
                counts = [dict(commit=None, instructions=900)]
                self.main['binaries']['temper-a::domain']['counts'] = counts
                self.results['workspace'][0]['layer'] = 'system'
                self.results['processes'][0].update(layer='system', instructions=100)
                self.results['cancelled'] = 'wall-hard'
                if outcome == 'unobserved':
                    self.results['unobserved'] = [dict(binary_id='temper-a::domain', test_name='z')]
                    self.results['processes'] = []
                    self.results['tests'] = []
                    self.results['unobserved'].append(dict(binary_id='temper-a::domain', test_name='new'))
                elif outcome == 'no process':
                    self.results['processes'] = []
                    for test in self.results['tests']:
                        test['process'] = None
                else:
                    self.results['tests'][0]['outcome'] = outcome
                folded = self.folded(self.main)
                self.assertEqual(folded['binaries'], {
                    'temper-a::domain': self.ledger_entry([60, 64, 61.2], layer='system', counts=counts, checks={})})
                self.main['binaries'] = {}
                self.assertEqual(self.folded(self.main)['binaries'], {})

    def test_ledger_fold_budgets(self):
        for head, ceiling, lowest in ((125, 141, 118.4), (112, 141, 116.0), (125, 150, 122.5)):
            with self.subTest(head=head, ceiling=ceiling):
                self.held_case(head=head)
                self.limits['gate']['default']['temper']['domain']['cpu_s'] = ceiling
                self.main['budgets']['temper']['gone'] = {'ceiling_s': 10, 'lowest_s': 5}
                folded = self.folded(self.main)
                self.assertEqual(folded['budgets'], {'temper': {
                    'domain': {'ceiling_s': ceiling, 'lowest_s': lowest},
                    'system': {'ceiling_s': 30, 'lowest_s': 0},
                    'simulated': {'ceiling_s': 100, 'lowest_s': 0}}})
                row = self.summary(self.limits, ledger=self.main)['layers'][0]
                self.assertEqual(row['lowest_s'], lowest)

    def test_ledger_causes_order_and_cut(self):
        self.held_case()
        self.main['binaries'] = {}
        self.results.update(processes=[], tests=[], workspace=[])
        for index in range(12):
            binary = f'pkg-{index}::domain'
            names = [f'test-{n}' for n in range(7)]
            self.results['processes'].append(self.process(names, binary_id=binary, layer='domain',
                                                         user_s=100 if index == 0 else index + 1, system_s=0))
            self.results['tests'].extend(self.entry(name, binary_id=binary, process=index, wall_s=n + 1)
                                         for n, name in enumerate(names))
            if index < 11:
                self.main['binaries'][binary] = self.ledger_entry([99 if index == 0 else 0],
                                                               tests={name: [0.5, 1, 2] for name in names})
        self.results['selected'] = len(self.results['tests'])
        self.limits['gate']['default']['temper']['domain']['cpu_s'] = 1
        result = self.summary(self.limits, gate=True, ledger=self.main)
        grew = result['layers'][0]['grew']
        self.assertEqual([b['binary_id'] for b in grew], [f'pkg-{n}::domain' for n in reversed(range(12))])
        self.assertEqual(grew[0]['main_s'], None)
        self.assertEqual(grew[1]['tests'], [dict(test_name=f'test-{n}', wall_s=n + 1, main_wall_s=1)
                                          for n in reversed(range(1, 7))])
        text = result['over_budget'][0]
        self.assertEqual(text.splitlines()[0], 'layer over budget: temper default domain: '
                         '177.00 CPU s, budget 1 s, ceiling 1 s, at main 99.00 CPU s')
        self.assertEqual(text.splitlines()[-1], REPAIR_LINE)
        self.assertEqual(text.count(REPAIR_LINE), 1)
        self.assertEqual(sum(line.startswith('  pkg-') for line in text.splitlines()), 10)
        self.assertIn('  2 more binaries', text)
        self.assertIn('    2 more tests', text)
        self.assertIn('pkg-11::domain: 12.00 CPU s, new', text)
        self.assertIn('test-6: 7.000000 wall s, new', text)
        self.assertNotIn('    test-0:', text)
        self.assertIn('main median 1.000000 wall s', text)

    def test_ledger_summary_refusals(self):
        self.held_case()
        self.main['profile'] = 'fuzzy'
        with self.assertRaisesRegex(ValueError, 'ledger profile'):
            self.summary(ledger=self.main)
        self.main['profile'] = 'default'
        del self.results['workspace']
        with self.assertRaisesRegex(ValueError, 'workspace'):
            self.summary(ledger=self.main)
        self.run.pop('mode')
        self.write()
        with self.assertRaisesRegex(ValueError, 'nextest'):
            CPU['summary'](self.directory, ledger=self.main)
        with self.assertRaisesRegex(ValueError, 'tools'):
            CPU['summary'](self.directory, pair='tools', expected=['fixture'], ledger=self.main)

    def test_execute_without_ledger_writes_ledger(self):
        self.held_case(head=125)
        code, _ = self.execute(self.limits)
        self.assertEqual(code, 0)
        folded = CPU['ledger'](self.directory / 'ledger.json')
        self.assertEqual(folded['binaries'], {
            'temper-a::domain': self.ledger_entry([125], tests={'z': [4], 'new': [0.5]}, checks={})})
        self.assertEqual(folded['budgets']['temper']['domain'], {'ceiling_s': 141, 'lowest_s': 125})
        row = CPU['summary'](self.directory, self.limits)['layers'][0]
        self.assertEqual([row[key] for key in ('measured_s', 'main_s', 'main_budget_s', 'main_over', 'grew')],
                         [125, None, None, False, []])

    def test_command_ledger_before_cargo_and_again(self):
        scripts, env = self.command_setup()
        # Even output-directory discovery must not run cargo for a refused ledger.
        (self.root / 'bin/cargo').write_text('#!/bin/sh\necho called > "' + str(self.root / 'cargo-called') + '"\nexit 99\n')
        self.held_case()
        path = self.root / 'ledger.json'
        for text, args, words in (
                ('{}', ['default'], 'keys'),
                (json.dumps(dict(self.main, profile='fuzzy')), ['default'], 'ledger profile'),
                (json.dumps(self.main), ['--again', 'missing', 'binary', 'test'], '--ledger is not supported with --again')):
            with self.subTest(words=words):
                (self.root / 'cargo-called').unlink(missing_ok=True)
                path.write_text(text)
                result = self.command(scripts, env, '--ledger', str(path), *args)
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn(words, result.stderr)
                self.assertFalse((self.root / 'cargo-called').exists())
                self.assertFalse((self.directory / 'called.json').exists())

    def test_command_ledger_and_read_only_summary(self):
        scripts, env = self.command_setup()
        self.held_case()
        self.stand_in(scripts / 'one_process.py')
        path = self.root / 'main ledger.json'
        CPU['save'](path, self.main)
        budget = self.root / 'budget.toml'
        budget.write_text(CPU['toml_config'](self.limits))
        layers = self.root / 'tools/tiers/layers.toml'
        layers.parent.mkdir(parents=True)
        layers.write_text('layers=["domain", "system", "simulated"]\n')
        result = self.command(scripts, env, '--out', str(self.directory), '--ledger', str(path),
                              '--budgets', str(budget), '--gate', 'default')
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(json.loads((self.directory / 'ledger-arg.json').read_text()), self.ledger_with_empty_checks())
        self.assertEqual(CPU['ledger'](self.directory / 'ledger.json')['binaries']['temper-a::domain']['cpu'], [120, 132])
        (self.directory / 'ledger.json').unlink()
        before = {p.name: p.read_bytes() for p in self.directory.iterdir()}
        cli = self.cli('--ledger', str(path), '--budgets', str(budget), '--gate', '--json')
        self.assertEqual(cli.returncode, 1, cli.stderr)
        self.assertEqual(json.loads(cli.stdout), CPU['summary'](self.directory, self.limits, gate=True, ledger=self.main))
        self.assertEqual({p.name: p.read_bytes() for p in self.directory.iterdir()}, before)
        path.write_text('{}')
        cli = self.cli('--ledger', str(path))
        self.assertEqual(cli.returncode, 2)
        self.assertIn('ledger keys', cli.stderr)

    def stand_in(self, path, body=None):
        path.write_text('import json, os\nfrom pathlib import Path\n'
                       "def run(command, env, directory, profile, limits, config=Path('.config/nextest.toml'), walls=None, ledger=None, selected_layers=None):\n"
                       + (body if body is not None else
                       f'    run = {self.run!r}\n    results = {self.results!r}\n'
                       '    directory = Path(directory)\n    directory.mkdir(parents=True, exist_ok=True)\n'
                       '    recorded_env = {key: env[key] for key in ("fixture", "TIERS_WRAPPER") if key in env}\n'
                       '    (directory / "called.json").write_text(json.dumps([command, recorded_env, profile, limits, str(config)]))\n'
                       '    (directory / "ledger-arg.json").write_text(json.dumps(ledger))\n'
                        '    (directory / "layers-arg.json").write_text(json.dumps(selected_layers))\n'
                       '    (directory / "mode").write_text(str(os.umask(0o077)))\n'
                       '    (directory / "run.json").write_text(json.dumps(run))\n'
                       '    (directory / "results.json").write_text(json.dumps(results))\n'
                       '    (directory / "command-output.txt").write_text("runner output\\n")\n'))

    def execute(self, limits=None, body=None, gate=False, ledger=None, selected_layers=None):
        stand_in = self.root / 'stand_in.py'
        self.stand_in(stand_in, body)
        execute = CPU['execute_one_process']
        previous = execute.__globals__['ONE_PROCESS']
        execute.__globals__['ONE_PROCESS'] = stand_in
        try:
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                code = execute(['prefix', 'cargo', 'nextest', 'run'], {'fixture': 'yes'},
                               self.directory, 'default', limits or {}, self.root / 'config.toml', gate=gate, ledger=ledger, selected_layers=selected_layers)
            return code, output.getvalue()
        finally:
            execute.__globals__['ONE_PROCESS'] = previous

    def test_execute_forwards_selected_layers(self):
        code, _ = self.execute(selected_layers=['checks'])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads((self.directory / 'layers-arg.json').read_text()), ['checks'])

    def test_execute_status_precedence_and_appended_summary(self):
        for outcome, starved, cancelled, limit, no_tests, expected in (
                ('passed', False, None, None, 'fail', 0),
                ('failed', True, None, None, 'fail', 100),
                ('crashed', False, None, None, 'fail', 100),
                ('starved', False, None, None, 'fail', 0),
                ('cancelled', True, 'global-timeout', None, 'fail', 0),
                ('passed', False, None, 1.0, 'fail', 1),
                ('failed', True, None, 1.0, 'fail', 1),
                (None, False, None, None, 'fail', 4),
                (None, False, None, None, 'pass', 0),
                (None, False, None, None, 'warn', 0),
                (None, True, 'wall-hard', None, 'fail', 0)):
            with self.subTest(outcome=outcome, limit=limit, no_tests=no_tests, starved=starved):
                self.run.update(starved=starved, returncode=None if outcome is None else 100)
                self.results.update(cancelled=cancelled, no_tests=no_tests)
                self.results['tests'] = [] if outcome is None else [self.entry('a', outcome=outcome)]
                self.results['selected'] = len(self.results['tests'])
                self.results['processes'] = [] if outcome is None else [self.process(['a'])]
                limits = {} if limit is None else {'default': {'cpu_suite_s': limit}}
                code, output = self.execute(limits)
                self.assertEqual(code, expected)
                self.assertIn('default:', output)
                self.assertEqual((self.directory / 'command-output.txt').read_text(), 'runner output\n' + output)
                called = json.loads((self.directory / 'called.json').read_text())
                self.assertEqual(called, [['prefix', 'cargo', 'nextest', 'run'], {'fixture': 'yes'},
                                         'default', limits, str(self.root / 'config.toml')])

    def test_execute_propagates_runner_errors_and_refuses_test_cpu_before_run(self):
        for exception in (ValueError, KeyboardInterrupt):
            with self.subTest(exception=exception):
                with self.assertRaisesRegex(exception, 'runner refused'):
                    self.execute(body=f'    raise {exception.__name__}("runner refused")\n')
        with self.assertRaisesRegex(ValueError, 'cpu_test_s'):
            self.execute({'default': {'cpu_test_s': 1}}, body='    raise AssertionError("must not run")\n')
        self.assertFalse(self.directory.exists())

    def command_setup(self):
        scripts = self.root / 'scripts'
        scripts.mkdir()
        for name in ('cpu.py', 'run', 'one-process'):
            shutil.copy2(HERE / name, scripts / name)
        fake_bin = self.root / 'bin'
        fake_bin.mkdir()
        cargo = fake_bin / 'cargo'
        cargo.write_text('#!/usr/bin/env python3\nimport json,os,sys\n'
                         'assert sys.argv[1:] == ["metadata", "--format-version", "1", "--no-deps"]\n'
                         'print(json.dumps({"target_directory": os.environ["FIXTURE_TARGET"]}))\n')
        cargo.chmod(0o700)
        env = clean_env(PATH=str(fake_bin) + os.pathsep + os.environ['PATH'],
                        FIXTURE_TARGET=str(self.root / 'target with spaces'),
                        TIERS_WRAPPER='wrap --flag one')
        env.pop('TIERS_HOLD', None)
        return scripts, env

    def command(self, scripts, env, *args):
        return subprocess.run([str(scripts / 'one-process'), *args], env=env,
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10, cwd=self.root)

    def test_command_selection_output_directory_budgets_and_status(self):
        scripts, env = self.command_setup()
        self.assertTrue(os.access(HERE / 'one-process', os.X_OK))
        self.assertEqual((HERE / 'one-process').read_text().splitlines()[0],
                         '#!/usr/bin/env -S python3 -I -B')
        self.stand_in(scripts / 'one_process.py')
        budget = self.root / 'budget.toml'
        budget.write_text('[default]\ncpu_suite_s=1.0\n')
        for index, extra in enumerate(([], ['-p', 'pkg', '-E', 'test(a)'],
                                       ['--package', 'pkg'], ['--package=pkg'], ['-ppkg'])):
            with self.subTest(extra=extra):
                directory = self.root / f'out {index}'
                result = self.command(scripts, env, '--out', str(directory), '--budgets', str(budget),
                                      'default', *extra)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                called = json.loads((directory / 'called.json').read_text())
                self.assertEqual(called[0], ['wrap', '--flag', 'one', 'cargo', 'nextest', 'run',
                                            '--profile', 'default', '--no-fail-fast',
                                            *([] if extra else ['--workspace']), *extra])
                self.assertEqual(called[2:4], ['default', {'default': {'cpu_suite_s': 1.0}}])
                self.assertEqual((directory / 'mode').read_text(), str(0o077))
        self.stand_in(scripts / 'one_process.py', '    raise ValueError("fixture refusal")\n')
        result = self.command(scripts, env, 'default')
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn('fixture refusal', result.stderr)
        for sig in ('SIGTERM', 'SIGHUP'):
            with self.subTest(interruption=sig):
                self.stand_in(scripts / 'one_process.py',
                              f'    import signal\n    signal.raise_signal(signal.{sig})\n')
                result = self.command(scripts, env, 'default')
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('KeyboardInterrupt', result.stderr)

    def test_command_default_directory_is_fresh_under_metadata_target_and_printed_first(self):
        scripts, env = self.command_setup()
        self.stand_in(scripts / 'one_process.py')
        directories = []
        for _ in range(2):
            result = self.command(scripts, env, 'default')
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            directory = Path(result.stdout.splitlines()[0])
            self.assertEqual(directory.parent, Path(env['FIXTURE_TARGET']) / 'tiers-one-process' / 'runs')
            self.assertTrue((directory / 'called.json').exists())
            self.assertEqual(json.loads((directory / 'called.json').read_text())[3], {})
            directories.append(directory)
        self.assertNotEqual(*directories)

    def test_command_default_budgets_and_gate(self):
        scripts, env = self.command_setup()
        self.layer_case()
        self.stand_in(scripts / 'one_process.py')
        budgets = self.root / 'tools/tiers/budgets.toml'
        budgets.parent.mkdir(parents=True)
        (budgets.parent / 'layers.toml').write_text('layers=["step", "io", "simulated"]')
        for present, gate in ((False, False), (True, False), (True, True)):
            with self.subTest(present=present, gate=gate):
                if present:
                    budgets.write_text(CPU['toml_config'](self.limits))
                directory = self.root / f'out-{present}-{gate}'
                result = self.command(scripts, env, '--out', str(directory),
                                      *(['--gate'] if gate else []), 'default')
                self.assertEqual(result.returncode, int(gate), result.stdout + result.stderr)
                called = json.loads((directory / 'called.json').read_text())
                self.assertEqual(called[3], self.limits if present else {})
                self.assertEqual(self.over_line in result.stdout, present)
                self.assertEqual(('warning: ' + self.over_line) in result.stdout, present and not gate)


class CollectorTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(dir=HERE.parents[1], prefix='tiers-cpu-test-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.directory = self.root / 'records with spaces'
        self.config = self.root / 'original.toml'
        self.config.write_text('[profile.default]\nslow-timeout={period="6s"}\n')
        self.overlay = CPU['prepare'](self.directory, 'qa-jig', WRAPPER, self.config)
        self.item = dict(profile='qa-jig', binary_id='fixture::suite', test_name='one', attempt=1,
                         user_s=1.0, system_s=0.5, wall_s=2.0, start_s=100.0,
                         wrapper_cpu_s=0.001, complete=True, leaked=0, pending=False,
                         interrupted=0, exit_code=0, signal=None)
        self.finished()
        self.xml('<testcase name="one"/>')

    def finished(self, **fields):
        CPU['save'](self.directory / 'run.json', dict(profile='qa-jig', finished=True,
                                                     starved=False, wall_s=3.0, returncode=0, **fields))

    def xml(self, cases):
        (self.directory / 'junit.xml').write_text(
            '<testsuites><testsuite name="fixture::suite">' + cases + '</testsuite></testsuites>')

    def record(self, name='cpu-one', **fields):
        CPU['save'](self.directory / 'records' / name, dict(self.item, **fields))

    def cli(self, *arguments):
        return subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-summary'),
                               str(self.directory), *arguments], text=True, capture_output=True,
                              stdin=subprocess.DEVNULL, timeout=10)

    def test_overlay_arguments_and_every_profile(self):
        self.assertEqual(self.overlay, ['--config-file', str(self.directory / 'repository.toml'),
                                        '--tool-config-file', f'tiers-cpu:{self.directory}/nextest.toml'])
        overlay = CPU['tomllib'].loads((self.directory / 'nextest.toml').read_text())
        repository = CPU['tomllib'].loads((self.directory / 'repository.toml').read_text())
        self.assertEqual(repository['experimental'], ['wrapper-scripts'])
        self.assertEqual(repository['profile']['default']['slow-timeout'], {'period': '6s'})
        self.assertEqual(overlay['scripts']['wrapper']['@tool:tiers-cpu:account']['command'],
                         [str(WRAPPER), str(self.directory / 'records')])
        self.assertEqual(overlay['profile']['qa-jig']['scripts'],
                         [{'filter': 'all()', 'run-wrapper': '@tool:tiers-cpu:account'}])
        self.assertEqual(overlay['profile']['qa-jig']['junit']['path'], str(self.directory / 'junit.xml'))
        with self.assertRaisesRegex(ValueError, 'must be empty'):
            CPU['prepare'](self.directory, 'default', WRAPPER)
        for profile in ('default', 'fuzzy', 'live-temper', 'exhaustive-skein'):
            path = self.root / profile
            CPU['prepare'](path, profile, WRAPPER, self.config)
            self.assertIn(profile, CPU['tomllib'].loads((path / 'nextest.toml').read_text())['profile'])

    def test_summary_totals_json_and_verdict_exits(self):
        self.record()
        result = self.cli('--json')
        self.assertEqual(result.returncode, 0, result.stderr)
        suite = json.loads(result.stdout)['suite']
        self.assertEqual((suite['cpu_s'], suite['user_s'], suite['system_s'], suite['wall_s']), (1.5, 1, 0.5, 3))
        self.assertEqual((suite['tests'], suite['attempts']), (1, 1))
        budget = self.root / 'budgets.toml'
        budget.write_text('[qa-jig]\ncpu_suite_s = 1.5\ncpu_test_s = 1.5\n')
        self.assertEqual(self.cli('--budgets', str(budget), '--pair', 'qa-jig').returncode, 0)
        budget.write_text('[qa-jig]\ncpu_suite_s = 1.0\ncpu_test_s = 1.0\n')
        result = self.cli('--budgets', str(budget))
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('test fixture::suite one', result.stdout)
        self.assertIn('suite qa-jig', result.stdout)
        entries = CPU['summary'](self.directory, {'qa-jig': {'cpu_suite_s': 1.0, 'cpu_test_s': 1.0}})['over_budget']
        self.assertEqual(entries, [line + '\n' + REPAIR_LINE for line in
                                  ('test fixture::suite one: 1.500000s > 1.0s',
                                   'suite qa-jig: 1.500000s > 1.0s')])
        self.assertEqual(self.cli('--pair', 'qa-skein').returncode, 2)

    def test_real_pair_layers_warn_against_both_suites(self):
        pair = 'real-skein'
        run = dict(profile=pair, finished=True, starved=False, wall_s=3.0, returncode=0)
        CPU['save'](self.directory / 'run.json', run)
        loop, end, unknown = 'fixture::loop', 'fixture::end', 'fixture::unknown'
        self.record('loop-one', profile=pair, binary_id=loop, user_s=6, system_s=0.25)
        self.record('loop-two', profile=pair, binary_id=loop, attempt=2, user_s=6, system_s=0.25)
        self.record('end', profile=pair, binary_id=end)
        self.record('unknown', profile=pair, binary_id=unknown)
        (self.directory / 'junit.xml').write_text(
            f'<testsuites><testsuite name="{loop}"><testcase name="one"><flakyFailure type="test failure"/>'
            f'</testcase></testsuite><testsuite name="{end}"><testcase name="one"/></testsuite>'
            f'<testsuite name="{unknown}"><testcase name="one"/></testsuite></testsuites>')
        layers = self.root / 'tools/tiers/layers.toml'
        layers.parent.mkdir(parents=True)
        layers.write_text(f'layers = ["step", "simulated", "real-loop", "end-to-end"]\n'
                          f'[skein]\n"{loop}" = "real-loop"\n"{end}" = "end-to-end"\n')
        budget = self.root / 'budgets.toml'
        budget.write_text('[gate.default.references]\nreal-loop = 1\n'
                          '[gate.default.skein]\nideal_s = 1\nreal-loop = {cpu_s = 7}\n'
                          '[[gate.default.moves]]\nfrom = "skein.real-loop"\nto = "skein.simulated"\n'
                          'cpu_s = 2\nwhy = "The replaying work moved below the real loop."\n'
                          '[gate.fuzzy.references]\nreal-loop = 1\n'
                          '[gate.fuzzy.skein]\nideal_s = 1\nreal-loop = {cpu_s = 5}\n')
        limits = CPU['budgets'](budget, layers=layers)
        result = CPU['summary'](self.directory, limits, pair=pair, layers=layers)
        loop_row, end_row, unplaced_row = result['layers']
        self.assertEqual(loop_row, dict(tree='skein', layer='real-loop', cpu_s=12.5, ceiling_s=10,
                                       budget_s=10, ideal_s=None, reference_s=None, instructions=None, over=True))
        self.assertEqual(end_row, dict(tree='skein', layer='end-to-end', cpu_s=1.5, ceiling_s=None,
                                      budget_s=None, ideal_s=None, reference_s=None, instructions=None, over=False))
        self.assertEqual((unplaced_row['layer'], unplaced_row['cpu_s'], unplaced_row['over']), (None, 1.5, False))
        warning = 'layer over budget: skein real real-loop: 12.50 CPU s, budget 10 s'
        self.assertEqual(result['warnings'], [f'unplaced: {unknown} has no layer (tools/tiers/layers.md)', warning])
        self.assertEqual(result['trees'], [])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            CPU['print_summary'](result)
        for row in result['layers']:
            self.assertIn(f"layer skein {row['layer']}: cpu {row['cpu_s']} s, ceiling ", output.getvalue())
        gated = CPU['summary'](self.directory, limits, pair=pair, gate=True, layers=layers)
        self.assertEqual(gated['warnings'], result['warnings'])
        self.assertEqual(gated['over_budget'], [])
        self.assertEqual(gated['verdict'], 'no budget set')
        cli = subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-summary'), str(self.directory),
                              '--budgets', str(budget), '--pair', pair, '--gate', '--json'],
                             cwd=self.root, text=True, capture_output=True, stdin=subprocess.DEVNULL, timeout=10)
        self.assertEqual(cli.returncode, 0, cli.stderr)
        self.assertEqual(json.loads(cli.stdout)['warnings'], result['warnings'])

        self.record('loop-two', profile=pair, binary_id=loop, attempt=2, user_s=3.5, system_s=0.25)
        at_budget = CPU['summary'](self.directory, limits, layers=layers)
        self.assertFalse(at_budget['layers'][0]['over'])
        self.assertNotIn(warning, at_budget['warnings'])
        layers.unlink()
        absent = CPU['summary'](self.directory, limits, layers=layers)
        self.assertEqual(len(absent['layers']), 1)
        self.assertIsNone(absent['layers'][0]['layer'])
        self.assertEqual(absent['warnings'], [f'unplaced: {binary} has no layer (tools/tiers/layers.md)'
                                              for binary in (end, loop, unknown)])

        run['profile'] = 'browser-skein'
        CPU['save'](self.directory / 'run.json', run)
        for path in (self.directory / 'records').iterdir():
            record = json.loads(path.read_text())
            record['profile'] = 'browser-skein'
            CPU['save'](path, record)
        browser = CPU['summary'](self.directory, limits, layers=layers)
        self.assertEqual(browser['layers'], [])
        self.assertEqual(browser['warnings'], [])

    def test_campaign_pair_layers_warn_against_fuzzy_with_moves(self):
        pair = 'campaign-temper'
        CPU['save'](self.directory / 'run.json', dict(profile=pair, finished=True,
                                                     starved=False, wall_s=3.0, returncode=0))
        world, library, unknown = 'fixture::world', 'fixture', 'fixture::unknown'
        self.record('world-one', profile=pair, binary_id=world, user_s=6, system_s=0.25)
        self.record('world-two', profile=pair, binary_id=world, attempt=2, user_s=6, system_s=0.25)
        self.record('library', profile=pair, binary_id=library)
        self.record('unknown', profile=pair, binary_id=unknown)
        (self.directory / 'junit.xml').write_text(
            f'<testsuites><testsuite name="{world}"><testcase name="one"><flakyFailure type="test failure"/>'
            f'</testcase></testsuite><testsuite name="{library}"><testcase name="one"/></testsuite>'
            f'<testsuite name="{unknown}"><testcase name="one"/></testsuite></testsuites>')
        layers = self.root / 'tools/tiers/layers.toml'
        layers.parent.mkdir(parents=True)
        layers.write_text(f'layers = ["step", "domain", "simulated"]\n[temper]\n"{world}" = "domain"\n')
        budget = self.root / 'budgets.toml'
        budget.write_text('[gate.default.references]\nstep = 1\ndomain = 1\n'
                          '[gate.default.temper]\nideal_s = 1\nstep = {cpu_s = 1}\ndomain = {cpu_s = 20}\n'
                          '[gate.fuzzy.references]\ndomain = 1\nsimulated = 1\n'
                          '[gate.fuzzy.temper]\nideal_s = 1\ndomain = {cpu_s = 5}\nsimulated = {cpu_s = 4}\n'
                          '[[gate.fuzzy.moves]]\nfrom = "temper.simulated"\nto = "temper.domain"\n'
                          'cpu_s = 2\nwhy = "The domain work moved below the simulated world."\n')
        limits = CPU['budgets'](budget, layers=layers)
        result = CPU['summary'](self.directory, limits, pair=pair, layers=layers)
        step, domain, unplaced = result['layers']
        self.assertEqual(domain, dict(tree='temper', layer='domain', cpu_s=12.5, ceiling_s=7,
                                      budget_s=7, ideal_s=None, reference_s=None, instructions=None, over=True))
        self.assertEqual(step, dict(tree='temper', layer='step', cpu_s=1.5, ceiling_s=None,
                                    budget_s=None, ideal_s=None, reference_s=None, instructions=None, over=False))
        self.assertIsNone(unplaced['layer'])
        warning = 'layer over budget: temper campaign domain: 12.50 CPU s, budget 7 s'
        self.assertEqual(result['warnings'], [f'unplaced: {unknown} has no layer (tools/tiers/layers.md)', warning])
        self.assertEqual(result['trees'], [])
        self.assertEqual(result['over_budget'], [])
        self.assertEqual(result['verdict'], 'no budget set')

        cli = subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-summary'), str(self.directory),
                              '--budgets', str(budget), '--pair', pair, '--gate'],
                             cwd=self.root, text=True, capture_output=True, stdin=subprocess.DEVNULL, timeout=10)
        self.assertEqual(cli.returncode, 0, cli.stderr)
        self.assertIn('layer temper domain: cpu 12.5 s, ceiling 7 s, budget 7 s', cli.stdout)
        self.assertIn('layer temper step: cpu 1.5 s, ceiling none s, budget none s', cli.stdout)
        self.assertIn(f'warning: {warning}', cli.stdout)
        self.assertIn('; no budget set\n', cli.stdout)

    def test_missing_extra_duplicate_malformed_and_unfinished_records(self):
        self.assertIn('missing', self.cli().stderr)
        self.record()
        self.record('cpu-two')
        self.assertEqual(self.cli().returncode, 2)
        (self.directory / 'records/cpu-two').unlink()
        for fields in ({'user_s': -1}, {'user_s': '1'}, {'attempt': 0}, {'attempt': True},
                       {'complete': False}, {'interrupted': '15'}, {'signal': 9}, {'pending': True, 'exit_code': None, 'complete': False}):
            with self.subTest(fields=fields):
                self.record(**fields)
                self.assertEqual(self.cli().returncode, 2)
        self.record(test_name='unreported')
        self.assertIn('unexpected', self.cli().stderr)
        self.record()
        (self.directory / 'junit.xml').unlink()
        self.assertIn('missing nextest JUnit', self.cli().stderr)
        self.finished(finished_unused=True)
        data = json.loads((self.directory / 'run.json').read_text())
        data['finished'] = False
        CPU['save'](self.directory / 'run.json', data)
        self.assertIn('not finished', self.cli().stderr)

    def test_retries_skips_timeouts_and_real_failures(self):
        self.xml('<testcase name="one"><flakyFailure type="test timeout"/></testcase>'
                 '<testcase name="skip"><skipped/></testcase>')
        self.record(exit_code=None, signal=15)
        self.record('cpu-two', attempt=2)
        result = CPU['summary'](self.directory)
        self.assertEqual(result['suite']['attempts'], 2)
        self.assertEqual(result['suite']['cpu_s'], 3)
        self.assertEqual(result['suite']['starved'], 1)
        self.assertEqual(result['failures'], [])
        self.xml('<testcase name="one"><failure type="test failure"/><rerunFailure type="test timeout"/></testcase>')
        result = CPU['summary'](self.directory)
        self.assertEqual(result['suite']['starved'], 1)
        self.assertEqual(result['failures'], ['fixture::suite one'])
        (self.directory / 'records/cpu-two').unlink()
        self.assertIn('missing', self.cli().stderr)

    def test_starved_run_retains_incomplete_and_existing_failures(self):
        data = dict(profile='qa-jig', finished=True, starved=True, wall_s=3, returncode=130)
        CPU['save'](self.directory / 'run.json', data)
        (self.directory / 'junit.xml').unlink()
        self.record(pending=True, complete=False, exit_code=None)
        result = CPU['summary'](self.directory)
        self.assertEqual(result['verdict'], 'starved')
        self.assertEqual(result['suite']['incomplete'], 1)
        self.assertEqual(result['suite']['starved'], 1)
        self.record('cpu-two', test_name='failed', exit_code=1)
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite failed'])

    def test_finished_run_past_hard_wall_is_still_starved(self):
        self.record()
        result = CPU['summary'](self.directory, {'qa-jig': {'wall_hard_s': 1}})
        self.assertEqual(result['verdict'], 'starved')
        self.assertTrue(result['suite']['starved_run'])
        self.assertEqual(result['failures'], [])

    def test_timeout_pass_and_failure_after_timeout(self):
        self.record(exit_code=None, signal=15, interrupted=15)
        result = CPU['summary'](self.directory)
        self.assertEqual(result['suite']['starved'], 1)
        self.assertEqual(result['failures'], [])
        self.xml('<testcase name="one"><failure type="test timeout"/><rerunFailure type="test failure"/></testcase>')
        self.record('cpu-two', attempt=2, exit_code=1)
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])

    def test_timeout_pass_after_group_signal_uses_junit_success(self):
        self.record(exit_code=None, signal=15, interrupted=0)
        result = CPU['summary'](self.directory)
        self.assertEqual(result['suite']['starved'], 1)
        self.assertEqual(result['failures'], [])

    def test_budget_validation(self):
        path = self.root / 'budgets.toml'
        for content in ('[unknown]\ncpu_test_s=1', '[qa-jig]\nwall_hard_s=0',
                        '[qa-jig]\ncpu_suite_s=-1', '[qa-jig]\ncpu_test_s=nan',
                        '[qa-jig]\ncpu_test_s=inf', '[qa-jig]\ncpu_test_s=true',
                        '[qa-jig]\nunknown=1', 'qa-jig=1', '[qa-jig'):
            with self.subTest(content=content):
                path.write_text(content)
                with self.assertRaises(ValueError):
                    CPU['budgets'](path, {'qa-jig'})
        path.write_text('')
        self.assertEqual(CPU['budgets'](path, {'qa-jig'}), {})

    def test_gate_budget_validation(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        layers.write_text('layers = ["step", "domain", "system", "machine", "protocol", '
                          '"io", "simulated", "real-loop", "end-to-end"]')
        example = (
            '[gate.default]\nreferences = { step = 0.04, domain = 0.2, system = 0.6, machine = 0.2, '
            'protocol = 0.2, io = 0.2, simulated = 1, real-loop = 1, end-to-end = 1, checks = 1 }\n'
            '[gate.default.temper]\nideal_s = 100\n'
            '[gate.default.temper.step]\ncpu_s = 253\nideal_s = 25\n'
            '[gate.default.temper.protocol]\ncpu_s = 9\nideal_s = 1\nreference_s = 1\n'
            '[gate.default.repository]\nideal_s = 30\n'
            '[gate.default.repository.checks]\ncpu_s = 72\n')
        for pairs in (None, {'qa-jig'}):
            path.write_text(example)
            self.assertEqual(CPU['budgets'](path, pairs, layers=layers), tomllib.loads(example))
        # A layer can supply its own reference without a profile entry.
        own_reference = example.replace('protocol = 0.2, ', '')
        path.write_text(own_reference)
        self.assertEqual(CPU['budgets'](path, layers=layers), tomllib.loads(own_reference))
        cases = [
            ('unknown profile', example.replace('gate.default', 'gate.other')),
            ('unknown group', example.replace('.temper', '.other')),
            ('unknown profile key', example + '[gate.fuzzy]\nunknown=1'),
            ('unknown reference', example.replace('step = 0.04', 'step = 0.04, other = 0.04')),
            ('unknown group key', example.replace('ideal_s = 100', 'ideal_s = 100\nunknown=1')),
            ('unknown layer key', example.replace('cpu_s = 253', 'cpu_s = 253\nunknown=1')),
            ('unknown layer', example.replace('.step]', '.other]').replace('cpu_s = 253',
                                                                         'cpu_s = 253\nreference_s = 1')),
            ('checks under tree', example.replace('.step]', '.checks]')),
            ('tree layer under repository', example.replace('.repository.checks]', '.repository.step]')),
            ('missing ideal', example.replace('ideal_s = 100\n', '')),
            ('missing cpu', example.replace('cpu_s = 253\n', '')),
            ('missing reference', example.replace('step = 0.04, ', '')),
            ('boolean reference', example.replace('step = 0.04', 'step = true')),
            ('nonfinite reference', example.replace('step = 0.04', 'step = nan')),
            ('boolean ideal', example.replace('ideal_s = 100', 'ideal_s = true')),
            ('nonfinite ideal', example.replace('ideal_s = 100', 'ideal_s = inf')),
            ('boolean cpu', example.replace('cpu_s = 253', 'cpu_s = true')),
            ('nonfinite cpu', example.replace('cpu_s = 253', 'cpu_s = nan')),
            ('zero seconds', example.replace('cpu_s = 253', 'cpu_s = 0')),
            ('negative seconds', example.replace('ideal_s = 25', 'ideal_s = -1')),
            ('boolean own reference', example.replace('reference_s = 1', 'reference_s = true')),
            ('nonfinite own reference', example.replace('reference_s = 1', 'reference_s = inf')),
            ('old tree/profile form', '[gate.hearth.default]\ncpu_suite_s=30'),
            ('old cpu_suite_s key', example.replace('cpu_s = 253', 'cpu_suite_s = 253')),
            ('gate scalar', 'gate=1'),
            ('profile scalar', '[gate]\ndefault=1'),
            ('group scalar', '[gate.default]\nreferences={}\ntemper=1'),
            ('layer scalar', '[gate.default]\nreferences={step=0.04}\n'
                             '[gate.default.temper]\nideal_s=100\nstep=1'),
        ]
        for rule, content in cases:
            with self.subTest(rule=rule):
                path.write_text(content)
                with self.assertRaises(ValueError):
                    CPU['budgets'](path, layers=layers)

    def test_gate_reasons_preserved_and_refused(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        layers.write_text('layers = ["step"]')
        prefix = '[gate.default]\nreferences = {step = 0.04}\n'
        line = ('[[gate.default.reasons]]\nbinary = "pkg::suite"\ntest = "one"\n'
                'cpu_s = 0.1\nwhy = "whole story"\n')
        path.write_text(prefix + line)
        self.assertEqual(CPU['budgets'](path, layers=layers)['gate']['default']['reasons'],
                         [dict(binary='pkg::suite', test='one', cpu_s=0.1, why='whole story')])
        invalid = [line + 'other = 1\n', line.replace('why = "whole story"\n', ''),
                   line.replace('"pkg::suite"', '""'), line.replace('"one"', '""'),
                   line.replace('"whole story"', '""'), line.replace('"one"', 'true'),
                   *[line.replace('cpu_s = 0.1', f'cpu_s = {value}') for value in ('0', '-1', 'inf', 'nan', 'true')],
                   line + line, 'reasons = 1\n', 'reasons = [1]\n']
        for text in invalid:
            with self.subTest(text=text):
                path.write_text(prefix + text)
                with self.assertRaises(ValueError):
                    CPU['budgets'](path, layers=layers)
        # Different tests, binaries and profiles are independent pairs.
        text = (prefix + line + line.replace('"one"', '"two"') + line.replace('"pkg::suite"', '"other"')
                + '[gate.fuzzy]\nreferences = {step = 10}\n' + line.replace('default', 'fuzzy'))
        path.write_text(text)
        self.assertEqual(CPU['budgets'](path, layers=layers), tomllib.loads(text))

    def test_gate_check_reasons_are_validated(self):
        path = self.directory / 'checks.toml'
        header = '[gate.default]\nreferences = {}\n[[gate.default.check_reasons]]\n'
        common = 'binary = "pkg::suite"\nwhy = "A test still supplies it."\n'
        for fields, problem in [
                ('kind = "budget"\nby = "Maintainer"\nchecks = {store-check = 1}', 'the user'),
                ('kind = "duplicate"\nby = "Maintainer"\nchecks = {store-check = true}', 'positive integer'),
                ('kind = "removed"\nby = "Maintainer"\nchecks = {Bad = 1}', 'invalid check kind'),
                ('kind = "removed"\nby = "Maintainer"\nchecks = {}', 'at least one kind'),
                ('kind = "removed"\nby = "Maintainer"\ntests = ["old"]', 'reason keys'),
                ('kind = "renamed"\nby = "Maintainer"\nchecks = {seed = 1}', 'kind'),
                ('kind = "moved"\nby = "Maintainer"\ntests = ["a"]\nchecks = {seed = 1}', 'reason keys')]:
            with self.subTest(fields=fields):
                path.write_text(header + common + fields)
                with self.assertRaisesRegex(ValueError, problem):
                    CPU['budgets'](path)
        path.write_text(header + common + 'kind = "budget"\nby = "the user, 11-23"\nchecks = {store-check = 1}')
        reason, = CPU['budgets'](path)['gate']['default']['check_reasons']
        self.assertEqual(reason['checks'], {'store-check': 1})
        path.write_text(path.read_text().replace('check_reasons', 'coverage_reasons'))
        with self.assertRaisesRegex(ValueError, 'invalid budget groups'):
            CPU['budgets'](path)

    def test_gate_moves_preserved_and_ceilings_composed(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        # The file owns the order, not a fixed list in the reader.
        layers.write_text('layers = ["domain", "machine", "simulated"]')
        for profile in ('default', 'fuzzy'):
            with self.subTest(profile=profile):
                text = (
                    f'[gate.{profile}]\nreferences = {{ simulated = 1, domain = 0.2, machine = 0.2 }}\n'
                    'moves = [\n'
                    ' { from = "jig.machine", to = "temper.domain", cpu_s = 3.5, why = "Domain mechanics." },\n'
                    ' { from = "temper.simulated", to = "jig.machine", cpu_s = 12, why = "Machine mechanics." },\n'
                    ']\n'
                    f'[gate.{profile}.temper]\nideal_s = 100\nsimulated = {{ cpu_s = 12 }}\n'
                    f'[gate.{profile}.jig]\nideal_s = 10\n')
                path.write_text(text)
                result = CPU['budgets'](path, layers=layers)
                self.assertEqual(result, tomllib.loads(text))
                self.assertEqual(CPU['gate_ceilings'](result['gate'][profile]), {
                    ('temper', 'simulated'): 0, ('temper', 'domain'): 3.5, ('jig', 'machine'): 8.5})
        # Reversing the configured order reverses which direction is below.
        layers.write_text('layers = ["simulated", "machine", "domain"]')
        with self.assertRaisesRegex(ValueError, 'to must be below from'):
            CPU['budgets'](path, layers=layers)

    def test_gate_instruction_figures_require_positive_integers(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        layers.write_text('layers = ["domain", "simulated"]')
        example = (
            '[gate.default]\nreferences = { simulated = 1, domain = 0.2 }\n'
            'moves = [{ from = "temper.simulated", to = "temper.domain", cpu_s = 12, '
            'why = "Domain mechanics.", instructions = 10000000000 }]\n'
            '[gate.default.temper]\nideal_s = 100\n'
            'simulated = { cpu_s = 470, instructions = 30000000000, ideal_instructions = 20000000000 }\n'
            'domain = { cpu_s = 10, instructions = 40000000000 }\n')
        path.write_text(example)
        profile = CPU['budgets'](path, layers=layers)['gate']['default']
        self.assertEqual(CPU['gate_ceilings'](profile, 'instructions'), {
            ('temper', 'simulated'): 20 * 10**9, ('temper', 'domain'): 50 * 10**9})
        for field in ('instructions = 10000000000', 'instructions = 30000000000',
                      'ideal_instructions = 20000000000'):
            for value in ('0', '-1', '1.0', 'true', 'inf', 'nan', '"1"'):
                with self.subTest(field=field, value=value):
                    path.write_text(example.replace(field, field.split('=')[0] + '= ' + value))
                    with self.assertRaisesRegex(ValueError, 'positive integer'):
                        CPU['budgets'](path, layers=layers)
        path.write_text(example.replace('instructions = 10000000000', 'instructions = 31000000000'))
        with self.assertRaisesRegex(ValueError, 'instruction ceiling below 0'):
            CPU['budgets'](path, layers=layers)

    def test_gate_layer_row_may_hold_instructions_alone(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        layers.write_text('layers = ["simulated", "real-loop"]')
        example = (
            '[gate.default]\nreferences = { simulated = 1, real-loop = 1 }\n'
            'moves = [{ from = "hearth.real-loop", to = "hearth.simulated", cpu_s = 3.9, why = "Replaying tests split out." }]\n'
            '[gate.default.hearth]\nideal_s = 30\n'
            'real-loop = { cpu_s = 11 }\n'
            'simulated = { instructions = 25300000000 }\n')
        path.write_text(example)
        profile = CPU['budgets'](path, layers=layers)['gate']['default']
        self.assertEqual(CPU['gate_ceilings'](profile)[('hearth', 'simulated')], 3.9)
        self.assertEqual(CPU['gate_ceilings'](profile, 'instructions'), {('hearth', 'simulated'): 25300000000})
        path.write_text(example.replace('simulated = { instructions = 25300000000 }', 'simulated = { ideal_s = 1 }'))
        with self.assertRaisesRegex(ValueError, 'invalid budget keys'):
            CPU['budgets'](path, layers=layers)
        path.write_text(example.replace('instructions = 25300000000 }',
                                        'instructions = 25300000000, accepted_instructions = 26000000000 }'))
        profile = CPU['budgets'](path, layers=layers)['gate']['default']
        self.assertEqual(profile['hearth']['simulated']['accepted_instructions'], 26000000000)
        # An accepted level needs the layer's instruction ceiling.
        path.write_text(example.replace('instructions = 25300000000', 'cpu_s = 1, accepted_instructions = 26000000000'))
        with self.assertRaisesRegex(ValueError, 'invalid budget keys'):
            CPU['budgets'](path, layers=layers)

    def test_gate_move_validation(self):
        path = self.root / 'budgets.toml'
        layers = self.root / 'layers.toml'
        layers.write_text('layers = ["step", "domain", "machine", "simulated"]')
        example = (
            '[gate.default]\nreferences = { simulated = 1, domain = 0.2 }\n'
            'moves = [{ from = "temper.simulated", to = "temper.domain", cpu_s = 12, why = "Domain mechanics." }]\n'
            '[gate.default.temper]\nideal_s = 100\nsimulated = { cpu_s = 470 }\n')
        cases = [
            (example.replace('why =', 'extra = 1, why ='), 'invalid move keys'),
            (example.replace(', why = "Domain mechanics."', ''), 'invalid move keys'),
            (example.replace('moves = [{', 'moves = {').replace('}]', '}'), 'moves must be an array of tables'),
            (example.replace('moves = [{ from', 'moves = [1, { from'), 'invalid move keys'),
            (example.replace('"temper.simulated"', 'false'), 'from must be TREE.LAYER'),
            (example.replace('"temper.domain"', '12'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'simulated'), 'from must be TREE.LAYER'),
            (example.replace('temper.domain', 'temper.domain.extra'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'other.simulated'), 'from must be TREE.LAYER'),
            (example.replace('temper.domain', 'other.domain'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'temper.other'), 'from must be TREE.LAYER'),
            (example.replace('temper.domain', 'temper.other'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'repository.simulated'), 'from must be TREE.LAYER'),
            (example.replace('temper.domain', 'repository.domain'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'temper.checks'), 'from must be TREE.LAYER'),
            (example.replace('temper.domain', 'temper.checks'), 'to must be TREE.LAYER'),
            (example.replace('temper.simulated', 'temper.step'), 'to must be below from'),
            (example.replace('temper.domain', 'temper.simulated'), 'to must be below from'),
            (example.replace('temper.domain', 'jig.simulated'), 'to must be below from'),
            (example.replace('cpu_s = 12', 'cpu_s = 0'), 'cpu_s must be finite positive seconds'),
            (example.replace('cpu_s = 12', 'cpu_s = -1'), 'cpu_s must be finite positive seconds'),
            (example.replace('cpu_s = 12', 'cpu_s = nan'), 'cpu_s must be finite positive seconds'),
            (example.replace('cpu_s = 12', 'cpu_s = inf'), 'cpu_s must be finite positive seconds'),
            (example.replace('cpu_s = 12', 'cpu_s = true'), 'cpu_s must be finite positive seconds'),
            (example.replace('cpu_s = 12', 'cpu_s = "12"'), 'cpu_s must be finite positive seconds'),
            (example.replace('"Domain mechanics."', '""'), 'why must be a nonempty string'),
            (example.replace('"Domain mechanics."', 'true'), 'why must be a nonempty string'),
            (example.replace('temper.domain', 'jig.domain'), 'to tree has no table'),
            (example.replace('cpu_s = 12', 'cpu_s = 471'), 'temper.simulated ceiling below 0'),
            (example.replace('temper.simulated', 'temper.machine'), 'temper.machine ceiling below 0'),
            (example.replace('temper.simulated', 'smith.simulated'), 'smith.simulated ceiling below 0'),
            (example.replace('}]', '}, { from = "temper.simulated", to = "temper.domain", '
                                     'cpu_s = 459, why = "More domain mechanics." }]'),
             'temper.simulated ceiling below 0'),
        ]
        for content, words in cases:
            with self.subTest(content=content, words=words):
                path.write_text(content)
                with self.assertRaisesRegex(ValueError, words):
                    CPU['budgets'](path, layers=layers)

    def test_real_gate_budgets_validate(self):
        result = CPU['budgets'](HERE / 'budgets.toml', layers=HERE / 'layers.toml')
        self.assertEqual(set(result['gate']), {'default', 'fuzzy'})

    def test_pair_only_budgets_do_not_read_layers(self):
        path = self.root / 'budgets.toml'
        path.write_text('[qa-jig]\ncpu_suite_s=30')
        self.assertEqual(CPU['budgets'](path, {'qa-jig'}, layers=self.root / 'absent.toml'),
                         {'qa-jig': {'cpu_suite_s': 30}})

    def test_auto_reap_budget_declaration_warns_without_refusal(self):
        path = self.root / 'budgets.toml'
        self.record()
        for names in ('[]', '["one"]'):
            with self.subTest(names=names):
                path.write_text(f'[qa-jig]\nauto_reap={names}\n')
                limits = CPU['budgets'](path, {'qa-jig'})
                self.assertEqual(limits['qa-jig']['auto_reap'], json.loads(names))
                result = self.cli('--budgets', str(path))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual('warning:' in result.stdout, names != '[]')
        self.record(complete=False)
        self.assertEqual(self.cli('--budgets', str(path)).returncode, 2)
        for names in ('"one"', '[1]', '[""]', 'true'):
            with self.subTest(names=names):
                path.write_text(f'[qa-jig]\nauto_reap={names}\n')
                with self.assertRaises(ValueError):
                    CPU['budgets'](path, {'qa-jig'})

    def execute_driver(self, command, *, limits=None, grace=0.15):
        driver = self.root / 'driver.py'
        driver.write_text(
            'import os,runpy,sys\n'
            f"cpu=runpy.run_path({str(HERE / 'cpu.py')!r})\n"
            f"cpu['execute'].__globals__['GRACE_S']={grace!r}\n"
            'try:\n'
            f"    code=cpu['execute']({command!r},os.environ,{str(self.directory)!r},"
            f"'qa-jig',{limits or {}!r})\n"
            'except KeyboardInterrupt:\n'
            f"    open({str(self.root / 'interrupted')!r},'w').close()\n"
            '    raise\n'
            'sys.exit(code)\n')
        return [sys.executable, '-I', '-B', str(driver)]

    def command_tree(self, *, ignore=False, escape=False, fault=False):
        (self.directory / 'junit.xml').unlink(missing_ok=True)
        child_pid = self.root / 'child-pid'
        command_pid = self.root / 'command-pid'
        terminated = self.root / 'terminated'
        child = ("import os,signal,time\nfrom pathlib import Path\n"
                 f"signal.signal(signal.SIGTERM, {int(signal.SIG_IGN if ignore else signal.SIG_DFL)})\n"
                 f"Path({str(child_pid)!r}).write_text(str(os.getpid()))\n"
                 "while True: time.sleep(1)\n")
        command = self.root / 'command.py'
        item = dict(self.item, pending=True, complete=False, exit_code=None)
        command.write_text(
            'import json,os,signal,subprocess,sys,time\nfrom pathlib import Path\n'
            'def term(signum, frame):\n'
            f"    Path({str(terminated)!r}).touch()\n"
            "    print('during grace',flush=True)\n"
            + ('signal.signal(signal.SIGTERM,term)\n' if ignore else '')
            + f"child=subprocess.Popen([sys.executable,'-I','-c',{child!r}],"
            + ('start_new_session=True' if escape else f'process_group={0 if ignore else None!r}')
            + ')\n'
            f"while not Path({str(child_pid)!r}).exists(): time.sleep(0.001)\n"
            f"Path({str(command_pid)!r}).write_text(str(os.getpid()))\n"
            "print('before cancellation',flush=True)\n"
            f"item={item!r}\nitem['start_s']=time.monotonic()\n"
            f"record=Path({str(self.directory / 'records/cpu-one')!r})\n"
            "temporary=record.with_suffix('.tmp')\n"
            + ("temporary.write_text('not json')\n" if fault else "temporary.write_text(json.dumps(item)+'\\n')\n")
            + 'temporary.replace(record)\n'
            'while True: time.sleep(1)\n')
        def cleanup():
            for path in (command_pid, child_pid):
                if path.exists():
                    try:
                        os.kill(int(path.read_text()), signal.SIGKILL)
                    except ProcessLookupError:
                        pass
        self.addCleanup(cleanup)
        return [sys.executable, '-I', '-B', str(command)]

    def assert_tree_stopped(self):
        for name in ('command-pid', 'child-pid'):
            pid = int((self.root / name).read_text())
            try:
                stat = Path(f'/proc/{pid}/stat').read_bytes().rsplit(b')', 1)[1].split()
            except FileNotFoundError:
                continue
            self.assertEqual(stat[0], b'Z', f'fixture process {pid} still alive')

    def run_driver(self, command, **fields):
        return subprocess.run(self.execute_driver(command, **fields), env=clean_env(),
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=5)

    def test_hard_wall_terminates_the_group_and_stays_green(self):
        result = self.run_driver(self.command_tree(), limits={'qa-jig': {'wall_hard_s': 0.05}})
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assert_tree_stopped()
        run = json.loads((self.directory / 'run.json').read_text())
        self.assertTrue(run['starved'])
        self.assertEqual(run['returncode'], -signal.SIGTERM)
        self.assertIn('cancel_code', run)
        self.assertIsNone(run['cancel_code'])
        self.assertIn(b'before cancellation', (self.directory / 'command-output.txt').read_bytes())
        summary = CPU['summary'](self.directory)
        self.assertEqual(summary['suite']['incomplete'], 1)
        self.assertEqual(summary['suite']['starved'], 1)
        self.assertTrue(summary['suite']['starved_run'])

    def test_hard_wall_kills_a_command_and_descendants_after_the_grace(self):
        result = self.run_driver(self.command_tree(ignore=True),
                                 limits={'qa-jig': {'wall_hard_s': 0.05}})
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assert_tree_stopped()
        run = json.loads((self.directory / 'run.json').read_text())
        self.assertEqual(run['returncode'], -signal.SIGKILL)
        self.assertIsNone(run['cancel_code'])
        output = (self.directory / 'command-output.txt').read_text()
        self.assertIn('before cancellation', output)
        self.assertIn('during grace', output)

    def test_hard_wall_ends_though_a_descendant_holds_stdout(self):
        result = self.run_driver(self.command_tree(ignore=True, escape=True),
                                 limits={'qa-jig': {'wall_hard_s': 0.05}})
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        child = int((self.root / 'child-pid').read_text())
        self.assertEqual(os.getsid(child), child)
        self.assertIn('during grace', (self.directory / 'command-output.txt').read_text())

    def test_interruption_stops_the_command_and_descendants(self):
        for second in (False, True):
            with self.subTest(second=second):
                for name in ('command-pid', 'child-pid', 'terminated', 'interrupted'):
                    (self.root / name).unlink(missing_ok=True)
                process = subprocess.Popen(
                    self.execute_driver(self.command_tree(ignore=True), grace=2 if second else 0.15),
                    env=clean_env(), stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                self.addCleanup(lambda p=process: p.poll() is None and p.kill())
                self.wait_until(lambda: (self.root / 'command-pid').exists())
                process.send_signal(signal.SIGINT)
                self.wait_until(lambda: (self.root / 'terminated').exists())
                if second:
                    process.send_signal(signal.SIGINT)
                stdout, stderr = process.communicate(timeout=1.5)
                self.assertNotEqual(process.returncode, 0, stdout + stderr)
                self.assertIn(b'KeyboardInterrupt', stderr)
                self.assertTrue((self.root / 'interrupted').exists())
                self.assert_tree_stopped()

    def test_collector_fault_stops_the_command_and_descendants(self):
        result = self.run_driver(self.command_tree(ignore=True, fault=True))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('JSONDecodeError', result.stderr)
        self.assert_tree_stopped()

    def test_timeout_is_green_and_other_failures_and_budgets_remain_red(self):
        driver = self.root / 'verdict.py'
        driver.write_text('import os,runpy,sys\n'
                          f'cpu=runpy.run_path({str(HERE / "cpu.py")!r})\n'
                          f"sys.exit(cpu['execute']([sys.executable, '-c', 'import sys; sys.exit(100)'], "
                          f"os.environ, {str(self.directory)!r}, 'qa-jig', "
                          "{'qa-jig': {'cpu_suite_s': float(sys.argv[1])}} if len(sys.argv)>1 else {}))\n")
        def invoke(*args):
            return subprocess.run([sys.executable, '-I', '-B', str(driver), *args],
                                  env=clean_env(), stdin=subprocess.DEVNULL,
                                  capture_output=True, text=True, timeout=5)
        self.record(exit_code=None, signal=15)
        self.xml('<testcase name="one"><failure type="test timeout"/></testcase>')
        result = invoke()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn('starved', result.stdout)
        result = invoke('0.5')
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.record(exit_code=None, signal=signal.SIGSEGV)
        result = invoke()
        self.assertEqual(result.returncode, 100, result.stdout + result.stderr)
        self.record(exit_code=None, signal=15)
        self.record('cpu-two', test_name='assertion', exit_code=1)
        self.xml('<testcase name="one"><failure type="test timeout"/></testcase>'
                 '<testcase name="assertion"><failure type="test failure"/></testcase>')
        result = invoke()
        self.assertEqual(result.returncode, 100, result.stdout + result.stderr)

    def starved(self, *, junit=False):
        CPU['save'](self.directory / 'run.json', dict(profile='qa-jig', finished=True,
                                                     starved=True, wall_s=3, returncode=130))
        if not junit:
            (self.directory / 'junit.xml').unlink()

    def assert_cancelled_verdict(self, expected):
        self.record('cpu-running', test_name='running', pending=True, complete=False, exit_code=None)
        command = [sys.executable, '-I', '-c', 'import time; time.sleep(60)']
        result = self.run_driver(command, limits={'qa-jig': {'wall_hard_s': 0.001}})
        self.assertEqual(result.returncode, expected, result.stdout + result.stderr)

    def test_recorded_cancellation_abort_is_starved(self):
        self.xml(f'<testcase name="one">{abort(15, "SIGTERM")}</testcase>')
        for fields in ({'exit_code': None, 'signal': 15},
                       {'exit_code': None, 'signal': 9},
                       {'exit_code': None, 'pending': True, 'complete': False}):
            with self.subTest(fields=fields):
                self.starved(junit=True)
                self.record(**fields)
                result = CPU['summary'](self.directory)
                self.assertEqual(result['failures'], [])
                self.assertEqual(result['tests'][0]['starved'], 1)
                self.assert_cancelled_verdict(0)
                (self.directory / 'records/cpu-running').unlink()
                self.finished()
                if fields.get('pending'):
                    with self.assertRaisesRegex(ValueError, 'unfinished attempt'):
                        CPU['summary'](self.directory)
                else:
                    self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])
        self.starved(junit=True)
        for fields in ({'exit_code': 7}, {'exit_code': None, 'signal': 11}):
            with self.subTest(fields=fields):
                self.record(**fields)
                self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])
                self.assert_cancelled_verdict(100)
        (self.directory / 'records/cpu-running').unlink()
        self.record(exit_code=7)
        self.record('cpu-retry', attempt=2, exit_code=None, signal=15)
        self.xml('<testcase name="one"><failure type="test failure"/>'
                 f'<rerunFailure type="test abort">process aborted with signal 15 (SIGTERM)</rerunFailure>'
                 '</testcase>')
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])
        self.assert_cancelled_verdict(100)

    def test_global_timeout_is_starvation(self):
        output = self.directory / 'command-output.txt'
        for line in (GLOBAL_TIMEOUT_LINE, '\x1b[1;33m' + GLOBAL_TIMEOUT_LINE.rstrip() + '\x1b[0m\n'):
            for case in ('pending', 'unobserved', 'recorded', 'empty'):
                with self.subTest(line=line, case=case):
                    for path in (self.directory / 'records').iterdir():
                        path.unlink()
                    self.finished()
                    if case == 'empty':
                        self.xml('')
                    elif case == 'pending':
                        self.record(pending=True, complete=False, exit_code=None)
                        self.xml('<testcase name="one"/>')
                    else:
                        if case == 'recorded':
                            self.record(exit_code=None, signal=15)
                        self.xml(f'<testcase name="one">{abort(15, "SIGTERM")}</testcase>')
                    output.write_text(line)
                    before = (self.directory / 'run.json').read_bytes()
                    result = CPU['summary'](self.directory)
                    self.assertTrue(result['suite']['starved_run'])
                    self.assertEqual(result['verdict'], 'starved')
                    self.assertEqual(result['failures'], [])
                    self.assertEqual(result['suite']['unobserved'], int(case == 'unobserved'))
                    self.assertEqual(result['suite']['starved'], int(case in ('pending', 'recorded')))
                    cli = self.cli()
                    self.assertEqual(cli.returncode, 0, cli.stderr)
                    self.assertEqual((self.directory / 'run.json').read_bytes(), before)
                    command = [sys.executable, '-I', '-c', f'import sys; print({line!r},end=""); sys.exit(100)']
                    execution = self.run_driver(command)
                    self.assertEqual(execution.returncode, 0, execution.stdout + execution.stderr)
                    self.assertFalse(json.loads((self.directory / 'run.json').read_text())['starved'])
                    self.assertIsNone(json.loads((self.directory / 'run.json').read_text())['cancel_code'])
                    if case in ('pending', 'unobserved'):
                        for other in (None, '  Cancelling due to test failure\n',
                                      'prefix Cancelling due to global timeout\n',
                                      '  Cancelling due to global timeouts\n'):
                            if other is None:
                                output.unlink(missing_ok=True)
                            else:
                                output.write_text(other)
                            invalid = self.cli()
                            self.assertEqual(invalid.returncode, 2, invalid.stdout + invalid.stderr)

    def test_cancel_with_junit_preserves_extra_failed_record(self):
        self.starved(junit=True)
        self.record()
        self.record('cpu-extra', test_name='extra', exit_code=7)
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite extra'])
        self.assert_cancelled_verdict(100)
        self.record('cpu-extra-pass', test_name='extra', attempt=2)
        self.assertEqual(CPU['summary'](self.directory)['failures'], [])
        self.assert_cancelled_verdict(0)

    def test_starved_cancellation_abort_without_record_is_unobserved(self):
        self.starved(junit=True)
        self.record()
        warning = ('qa-jig fixture::suite two: attempt 1 unobserved, '
                   'cancelled before its record')
        for element in (abort(15, 'SIGTERM'), abort(9, 'SIGKILL'),
                        abort(15, 'SIGTERM', 'test abort (leaked handles)'),
                        abort(15, 'SIGTERM', message=False),
                        '<failure type="TEST ABORT" '
                        'message="process aborted with signal 15 (SIGTERM)"/>',
                        '<failure type="test abort" message="2 errors occurred executing test">'
                        '* process aborted with signal 15 (SIGTERM)\n* leaked handles</failure>'):
            with self.subTest(element=element):
                self.xml(f'<testcase name="one"/><testcase name="two">{element}</testcase>')
                result = CPU['summary'](self.directory)
                self.assertEqual(result['unobserved'], [dict(binary_id='fixture::suite',
                                                            test_name='two', attempt=1)])
                self.assertEqual(result['suite']['unobserved'], 1)
                self.assertEqual(result['failures'], [])
                self.assertEqual([test['test_name'] for test in result['tests']], ['one'])
                self.assertEqual((result['suite']['attempts'], result['suite']['tests']), (1, 1))
                self.assertEqual(result['verdict'], 'starved')
                self.assertEqual(result['warnings'], [warning])
                command = self.cli()
                self.assertEqual(command.returncode, 0, command.stderr)
                self.assertIn('starved_run True unobserved 1 leaked', command.stdout)
                self.assertIn(f'warning: {warning}\n', command.stdout)
        result = CPU['summary'](self.directory, {'qa-jig': {'cpu_suite_s': 1}})
        self.assertEqual(result['verdict'], 'over budget')
        self.assertEqual(result['suite']['unobserved'], 1)
        element = abort(15, 'SIGTERM')
        self.xml(f'<testcase name="one"/><testcase name="zero">{element}</testcase>'
                 f'<testcase name="two">{element}</testcase>')
        result = CPU['summary'](self.directory)
        self.assertEqual(result['unobserved'], [dict(binary_id='fixture::suite',
                                                    test_name=name, attempt=1)
                                                for name in ('two', 'zero')])
        self.assertEqual(result['suite']['unobserved'], 2)
        self.assertEqual(result['warnings'], [warning, warning.replace(' two:', ' zero:')])
        self.xml(f'<testcase name="one"/><testcase name="two">{element}</testcase>')
        self.assert_cancelled_verdict(0)

    def test_cancellation_abort_without_record_fails_coverage_when_not_starved(self):
        self.record()
        result = CPU['summary'](self.directory)
        self.assertEqual(result['unobserved'], [])
        self.assertEqual(result['suite']['unobserved'], 0)
        self.xml(f'<testcase name="one"/><testcase name="two">{abort(15, "SIGTERM")}</testcase>')
        result = self.cli()
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("record coverage: missing [('qa-jig', 'fixture::suite', 'two', 1)]",
                      result.stderr)

    def test_starved_run_missing_other_records_fails_coverage(self):
        self.starved(junit=True)
        self.record()
        for case in ('<testcase name="two"/>',
                     '<testcase name="two"><failure type="test failure with exit code 101" '
                     'message="thread \'two\' panicked"/></testcase>',
                     '<testcase name="two"><failure type="test failure with exit code 7"/></testcase>',
                     f'<testcase name="two">{abort(11, "SIGSEGV")}</testcase>',
                     f'<testcase name="two">{abort(90, "OTHER")}</testcase>',
                     f'<testcase name="two">{abort(150, "OTHER")}</testcase>',
                     f'<testcase name="two">{abort(15, "SIGTERM", "test failure")}</testcase>',
                     '<testcase name="two"><failure type="test abort"/></testcase>',
                     '<testcase name="two"><failure type="test timeout"/></testcase>'):
            with self.subTest(case=case):
                self.xml('<testcase name="one"/>' + case)
                result = self.cli()
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn('record coverage: missing', result.stderr)

    def test_unobserved_retry_keeps_the_observed_failure(self):
        self.starved(junit=True)
        self.record(exit_code=7)
        self.xml('<testcase name="one"><failure type="test failure with exit code 7"/>'
                 '<rerunFailure type="test abort" '
                 'message="process aborted with signal 15 (SIGTERM)"/></testcase>')
        result = CPU['summary'](self.directory)
        self.assertEqual(result['unobserved'], [dict(binary_id='fixture::suite',
                                                    test_name='one', attempt=2)])
        self.assertEqual(result['failures'], ['fixture::suite one'])
        self.assertEqual((result['suite']['attempts'], result['suite']['tests']), (1, 1))
        self.assert_cancelled_verdict(100)
        (self.directory / 'records/cpu-one').unlink()
        self.record('cpu-pass', attempt=2)
        self.xml('<testcase name="one"><flakyFailure type="test abort" '
                 'message="process aborted with signal 9 (SIGKILL)"/></testcase>')
        result = CPU['summary'](self.directory)
        self.assertEqual(result['unobserved'], [dict(binary_id='fixture::suite',
                                                    test_name='one', attempt=1)])
        self.assertEqual(result['failures'], [])

    def test_cancel_pending_retry_preserves_completed_failure(self):
        self.starved()
        self.record(exit_code=7)
        self.record('cpu-retry', attempt=2, pending=True, complete=False, exit_code=None)
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])
        self.assert_cancelled_verdict(100)
        self.record('cpu-pass', attempt=3)
        self.assertEqual(CPU['summary'](self.directory)['failures'], [])
        self.assert_cancelled_verdict(0)

    def live_wrapper(self, code, *, wrapper=None, extra_env=None):
        if wrapper is None:
            wrapper = WRAPPER
        env = clean_env(NEXTEST_PROFILE='qa-jig', NEXTEST_BINARY_ID='fixture::suite',
                   NEXTEST_TEST_NAME='one', NEXTEST_ATTEMPT='1', **(extra_env or {}))
        process = subprocess.Popen([str(wrapper), str(self.directory / 'records'),
                                    sys.executable, '-I', '-c', code], env=env,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, start_new_session=True)
        def cleanup():
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGKILL)
            process.communicate(timeout=5)
        self.addCleanup(cleanup)
        return process

    def wait_until(self, predicate):
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            if predicate():
                return
            time.sleep(0.001)
        self.fail('fixture did not reach its expected state')

    def test_group_signal_is_delivered_once(self):
        ready, events, done = (self.root / name for name in ('ready', 'events', 'done'))
        process = self.live_wrapper(f'''import os,signal,time
from pathlib import Path
ready,events,done = map(Path, {[str(ready), str(events), str(done)]!r})
def handle(sig, frame):
    with events.open('a') as output:
        output.write(str(sig)+'\\n')
for sig in (signal.SIGTERM,signal.SIGINT,signal.SIGHUP,signal.SIGQUIT):
    signal.signal(sig,handle)
ready.touch()
while not done.exists():
    time.sleep(0.001)
''')
        self.wait_until(ready.exists)
        # Hold only the supervisor so the child handles the group signal before
        # any supervisor-side forwarding could run and coalesce with it.
        expected = []
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT):
            os.kill(process.pid, signal.SIGSTOP)
            os.killpg(process.pid, sig)
            expected.append(str(sig))
            self.wait_until(lambda: events.exists() and len(events.read_text().splitlines()) >= len(expected))
            os.kill(process.pid, signal.SIGCONT)
            time.sleep(0.03)
        done.touch()
        output, error = process.communicate(timeout=5)
        self.assertEqual(process.returncode, 0, (output, error))
        self.assertEqual(events.read_text().splitlines(), expected)

    def test_repeated_group_signals_need_no_forwarding_or_wakeup(self):
        ready, events, done = (self.root / name for name in ('ready', 'events', 'done'))
        process = self.live_wrapper(f'''import signal,time
from pathlib import Path
ready,events,done = map(Path, {[str(ready), str(events), str(done)]!r})
def handle(sig, frame):
    with events.open('a') as output:
        output.write(str(sig)+'\\n')
signal.signal(signal.SIGTERM,handle)
ready.touch()
while not done.exists():
    time.sleep(0.001)
''')
        self.wait_until(ready.exists)
        # PID-only signals must never be forwarded. They can arrive while the
        # supervisor is already blocked in wait4; group signals reach the test.
        os.kill(process.pid, signal.SIGTERM)
        time.sleep(0.03)
        self.assertFalse(events.exists(), 'supervisor forwarded a PID-only signal')
        for count in range(1, 4):
            os.killpg(process.pid, signal.SIGTERM)
            self.wait_until(lambda: events.exists() and len(events.read_text().splitlines()) >= count)
        done.touch()
        output, error = process.communicate(timeout=5)
        self.assertEqual(process.returncode, 0, (output, error))
        self.assertEqual(events.read_text().splitlines(), [str(signal.SIGTERM)] * 3)

    def test_failed_test_is_checkpointed_before_descendant_settlement(self):
        orphan = self.root / 'orphan'
        process = self.live_wrapper(f'''import os,time
from pathlib import Path
if os.fork() == 0:
    Path({str(orphan)!r}).touch()
    time.sleep(30)
    os._exit(0)
while not Path({str(orphan)!r}).exists():
    time.sleep(0.001)
os._exit(7)
''')
        self.wait_until(orphan.exists)
        def checkpointed():
            items = CPU['records'](self.directory)
            return bool(items and items[0]['exit_code'] == 7)
        self.wait_until(checkpointed)
        item = CPU['records'](self.directory)[0]
        self.assertIsNone(process.poll(), 'test status was only published after settlement')
        self.assertFalse(item['complete'])
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate(timeout=5)
        self.starved()
        self.assertEqual(CPU['summary'](self.directory)['failures'], ['fixture::suite one'])

    def test_auto_reaped_cpu_has_explicit_accounting_scope(self):
        measured = self.root / 'auto-reaped-cpu'
        result, items = self.wrapped(f'''import os,signal,time
from pathlib import Path
signal.signal(signal.SIGCHLD,signal.SIG_IGN)
if os.fork() == 0:
    start=time.process_time()
    while time.process_time()-start < 0.04:
        pass
    Path({str(measured)!r}).write_text(str(time.process_time()-start))
    os._exit(0)
while not Path({str(measured)!r}).exists():
    time.sleep(0.001)
while True:
    try:
        os.waitpid(-1,os.WNOHANG)
    except ChildProcessError:
        break
    time.sleep(0.001)
''')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertGreater(float(measured.read_text()), 0.03)
        self.assertEqual(items[0].get('complete_scope'), 'waited-and-reaped-descendants')

    def test_settlement_deadline_and_cleanup_apply_during_reap_stream(self):
        marker = self.root / 'cleanup'
        env = clean_env(NEXTEST_PROFILE='qa-jig', NEXTEST_BINARY_ID='fixture::suite',
                   NEXTEST_TEST_NAME='one', NEXTEST_ATTEMPT='1', TIERS_CLEANUP_MARKER=str(marker))
        result = subprocess.run([str(SETTLEMENT_WRAPPER), str(self.directory / 'records'), '/bin/true'],
                                env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        item = CPU['records'](self.directory)[0]
        self.assertFalse(item['complete'], 'continuous successful reaps bypassed the deadline')
        self.assertLess(item['wall_s'], 1.1)
        self.assertTrue(marker.exists(), 'continuous successful reaps bypassed cleanup')

    def wrapped(self, code, *, name='one', input_text=None):
        env = clean_env(NEXTEST_PROFILE='qa-jig', NEXTEST_BINARY_ID='fixture::suite',
                   NEXTEST_TEST_NAME=name, NEXTEST_ATTEMPT='1')
        result = subprocess.run([str(WRAPPER), str(self.directory / 'records'),
                                 sys.executable, '-I', '-c', code], env=env,
                                input=input_text, text=True, capture_output=True, timeout=5)
        return result, CPU['records'](self.directory)

    def test_wrapper_stdio_and_exit_pass_through(self):
        name = ('quoted"\\\n\t\r\b\f\x01é😺name' * 512)
        result, items = self.wrapped('import sys; print(sys.stdin.read()); print("err", file=sys.stderr); sys.exit(7)',
                                    input_text='input', name=name)
        self.assertEqual((result.returncode, result.stdout, result.stderr), (7, 'input\n', 'err\n'))
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0]['test_name'], name)
        self.assertTrue(items[0]['complete'])
        self.assertEqual(items[0]['exit_code'], 7)
        self.assertGreater(items[0]['user_s'] + items[0]['system_s'], 0)

    def test_wrapper_preserves_published_record_on_basename_collision(self):
        self.record('cpu-AAAAAA')
        original = (self.directory / 'records/cpu-AAAAAA').read_bytes()
        env = clean_env(NEXTEST_PROFILE='qa-jig', NEXTEST_BINARY_ID='fixture::suite',
                        NEXTEST_TEST_NAME='two', NEXTEST_ATTEMPT='1')
        result = subprocess.run([str(COLLISION_WRAPPER), str(self.directory / 'records'), '/bin/true'],
                                env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.directory / 'records/cpu-AAAAAA').read_bytes(), original)
        self.xml('<testcase name="one"/><testcase name="two"/>')
        summary = CPU['summary'](self.directory)
        self.assertEqual(summary['suite']['attempts'], 2)
        self.assertEqual(summary['failures'], [])
        self.assertEqual(list((self.directory / 'records').glob('*.tmp')), [])

    def test_wrapper_signal_pass_through(self):
        result, items = self.wrapped('import os,signal; os.kill(os.getpid(), signal.SIGTERM)')
        self.assertEqual(result.returncode, -signal.SIGTERM)
        self.assertEqual(items[0]['signal'], signal.SIGTERM)
        self.assertIsNone(items[0]['exit_code'])
        self.assertTrue(items[0]['complete'])

    def test_wrapper_reaps_daemon_and_counts_descendant_cpu(self):
        result, items = self.wrapped('''import os, time
child = os.fork()
if child == 0:
    os.setsid()
    child = os.fork()
    if child:
        os._exit(0)
    print(os.getpid(), flush=True)
    end = time.process_time() + 0.03
    while time.process_time() < end:
        pass
    time.sleep(30)
os.waitpid(child, 0)
''')
        self.assertEqual(result.returncode, 0, result.stderr)
        daemon = int(result.stdout.strip())
        with self.assertRaises(ProcessLookupError):
            os.kill(daemon, 0)
        self.assertEqual(items[0]['leaked'], 1)
        self.assertTrue(items[0]['complete'])
        self.assertGreater(items[0]['user_s'] + items[0]['system_s'], 0.03)
        self.assertLess(items[0]['wall_s'], 2)

    def test_wrapper_waited_descendant_is_accounted_once(self):
        result, items = self.wrapped('''import os,time
child = os.fork()
if child == 0:
    end = time.process_time() + 0.03
    while time.process_time() < end:
        pass
    os._exit(0)
os.waitpid(child, 0)
''')
        self.assertEqual(result.returncode, 0, result.stderr)
        cpu = items[0]['user_s'] + items[0]['system_s']
        self.assertGreater(cpu, 0.03)
        self.assertLess(cpu, 0.09)
        self.assertEqual(items[0]['leaked'], 0)

    def test_wrapper_overhead_on_100_trivial_attempts(self):
        overheads = []
        snapshots = []
        for attempt in range(100):
            env = clean_env(NEXTEST_PROFILE='qa-jig', NEXTEST_BINARY_ID='fixture::suite',
                       NEXTEST_TEST_NAME=f'trivial_{attempt}', NEXTEST_ATTEMPT='1')
            child = os.posix_spawn(str(WRAPPER), [str(WRAPPER), str(self.directory / 'records'), '/bin/true'], env)
            _, status, usage = os.wait4(child, 0)
            self.assertEqual(status, 0)
            item = next(r for r in CPU['records'](self.directory) if r['test_name'] == f'trivial_{attempt}')
            overheads.append(usage.ru_utime + usage.ru_stime
                             - item['user_s'] - item['system_s'])
            snapshots.append(item['wrapper_cpu_s'])
        print(f'Wrapper CPU overhead, 100 trivial tests: total {sum(overheads):.6f}s, '
              f'mean {sum(overheads) / 100 * 1000:.3f}ms, '
              f'median {statistics.median(overheads) * 1000:.3f}ms, '
              f'max {max(overheads) * 1000:.3f}ms', flush=True)
        slowest = max(range(100), key=overheads.__getitem__)
        print(f'Slowest attempt: wrapper CPU before final publication {snapshots[slowest] * 1000:.3f}ms, '
              f'whole-lifetime overhead {overheads[slowest] * 1000:.3f}ms', flush=True)
        self.assertLess(statistics.median(overheads), 0.002)
        self.assertLess(max(overheads), 0.010)


class CommandTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(dir=HERE.parents[1], prefix='tiers-cpu-command-')
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.directory = self.root / 'suite records'
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        self.env = clean_env(PATH=f"{self.bin}:{os.environ['PATH']}",
                        FIXTURE_TARGET=str(WRAPPER.parent), FIXTURE_WRAPPER=str(WRAPPER),
                        FIXTURE_COMMAND_LOG=str(self.root / 'commands'),
                        NEXTEST_PROFILE='unchanged')
        self.fake('cargo', "import json,os,sys\n"
                  "assert sys.argv[1:]==['metadata','--format-version','1','--no-deps']\n"
                  "print(json.dumps({'target_directory':os.environ['FIXTURE_TARGET']}))\n")
        for key in ('TIERS_WRAPPER', 'TIERS_DISK_BYTES'):
            self.env.pop(key, None)
        self.env.update(TIERS_WRAPPER='wrap', TIERS_DISK_BYTES='80000000000')
        build = ("import json,os,shutil,sys\nfrom pathlib import Path\n"
                  "Path(os.environ['FIXTURE_COMMAND_LOG']).write_text(json.dumps(sys.argv[1:]))\n"
                  "if os.environ.get('FIXTURE_FAIL_BUILD'): sys.exit(9)\n"
                  "shutil.copyfile(os.environ['FIXTURE_WRAPPER'],sys.argv[-1])\n"
                  "Path(sys.argv[-1]).chmod(0o700)\n")
        self.fake('wrap', build)
        self.fake('cc', build)
        self.fake('df', "import os\nfrom pathlib import Path\n"
                  "Path(os.environ['FIXTURE_COMMAND_LOG']+'.disk').touch()\n"
                  "print('Avail\\n80000000000')\n")

    def fake(self, name, source):
        path = self.bin / name
        path.write_text(f'#!{sys.executable}\n' + source)
        path.chmod(0o700)

    def invoke(self, code, *, suite='tools/fixture.py', input_text=None, wall_hard=None):
        timeout = [] if wall_hard is None else ['--wall-hard', str(wall_hard)]
        return subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-run'),
                               '--out', str(self.directory), '--suite', suite, *timeout, '--',
                               sys.executable, '-I', '-c', code], env=self.env,
                              input=input_text, text=True, capture_output=True, timeout=10)

    def summary(self, *arguments):
        return subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-summary'),
                               str(self.directory), '--pair', 'tools', *arguments],
                              stdin=subprocess.DEVNULL, text=True, capture_output=True, timeout=5)

    def record(self):
        paths = list(self.directory.glob('*.json'))
        self.assertEqual(len(paths), 1)
        return paths[0], json.loads(paths[0].read_text())

    def test_command_stdio_environment_status_and_named_atomic_record(self):
        suite = '../tools/quoted" é%_.py'
        result = self.invoke('import os,sys; print(sys.stdin.read()); '
                             'print(os.environ["NEXTEST_PROFILE"],file=sys.stderr); sys.exit(7)',
                             suite=suite, input_text='input')
        self.assertEqual((result.returncode, result.stdout, result.stderr), (7, 'input\n', 'unchanged\n'))
        path, item = self.record()
        self.assertEqual(path.name, '..%2Ftools%2Fquoted%22%20%C3%A9%25_.py.json')
        self.assertEqual((item['profile'], item['binary_id'], item['test_name'], item['attempt']),
                         ('tools', suite, 'suite', 1))
        self.assertEqual(item['exit_code'], 7)
        self.assertTrue(item['complete'])
        self.assertFalse(item['pending'])
        self.assertFalse(item['settling'])
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(list(self.directory.glob('*.tmp')), [])
        self.assertEqual(self.summary('--expect', suite).returncode, 0)
        self.assertEqual(self.invoke('raise Exception("must not run")', suite=suite).returncode, 2)
        self.assertEqual(json.loads(path.read_text()), item)
        # The native mode also refuses concurrent attempts to publish one suite.
        duplicate = subprocess.run([str(WRAPPER), '--suite', str(path), suite, '--', '/bin/false'],
                                   stdin=subprocess.DEVNULL, capture_output=True, timeout=5)
        self.assertEqual(duplicate.returncode, 125)
        self.assertEqual(json.loads(path.read_text()), item)

    def test_command_signal_passes_through(self):
        result = self.invoke('import os,signal; os.kill(os.getpid(),signal.SIGTERM)')
        self.assertEqual(result.returncode, -signal.SIGTERM, result.stderr)
        _, item = self.record()
        self.assertEqual(item['signal'], signal.SIGTERM)
        self.assertIsNone(item['exit_code'])
        self.assertTrue(item['complete'])

    def test_collector_write_failure_cleans_payload_and_escaped_child(self):
        ready = self.root / 'owned-pids'
        errors = self.root / 'collector-errors'
        self.directory.mkdir()
        output = errors.open('wb')
        self.addCleanup(output.close)
        process = subprocess.Popen([sys.executable, '-I', '-B', str(HERE / 'cpu-run'),
                                    '--out', str(self.directory), '--suite', 'write-failed',
                                    '--wall-hard', '0.25', '--', sys.executable, '-I', '-c',
                                    f'''import os,signal,time
from pathlib import Path
signal.signal(signal.SIGTERM,signal.SIG_IGN)
parent=os.getpid()
child=os.fork()
if child==0:
    os.setsid()
    Path({str(ready)!r}).write_text(str(parent)+' '+str(os.getpid()))
    Path({str(self.directory)!r}).chmod(0o500)
time.sleep(30)
'''], env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=output, start_new_session=True)
        def cleanup():
            self.directory.chmod(0o700)
            if ready.exists():
                for pid in map(int, ready.read_text().split()):
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)
        self.addCleanup(cleanup)
        self.assertEqual(process.wait(timeout=5), 125)
        self.assertIn('write record', errors.read_text())
        pids = [int(value) for value in ready.read_text().split()]
        self.assertEqual(len(pids), 2)
        for pid in pids:
            with self.assertRaises(ProcessLookupError, msg=f'owned process {pid} survived collector failure'):
                os.kill(pid, 0)
        _, item = self.record()
        self.assertFalse(item['complete'])
        self.assertEqual(self.summary('--expect', 'write-failed').returncode, 2)

    def test_native_writer_retains_default_sigpipe(self):
        reader, writer = os.pipe()
        os.close(reader)
        try:
            result = subprocess.run([sys.executable, '-I', '-B', str(HERE / 'cpu-run'),
                                     '--out', str(self.directory), '--suite', 'pipe', '--', 'yes'],
                                    env=self.env, stdin=subprocess.DEVNULL, stdout=writer,
                                    stderr=subprocess.PIPE, timeout=5)
        finally:
            os.close(writer)
        self.assertEqual(result.returncode, -signal.SIGPIPE, result.stderr)
        _, item = self.record()
        self.assertEqual(item['signal'], signal.SIGPIPE)
        self.assertIsNone(item['exit_code'])
        self.assertTrue(item['complete'])

    def test_descriptor_exhaustion_cleanup_reaps_escaped_child(self):
        ready = self.root / 'exhausted-pids'
        errors = self.root / 'exhausted-errors'
        output = errors.open('wb')
        self.addCleanup(output.close)
        process = subprocess.Popen([sys.executable, '-I', '-B', str(HERE / 'cpu-run'),
                                    '--out', str(self.directory), '--suite', 'exhausted',
                                    '--wall-hard', '1', '--', sys.executable, '-I', '-c',
                                    f'''import os,signal,time
from pathlib import Path
signal.signal(signal.SIGTERM,signal.SIG_IGN)
parent=os.getpid()
if os.fork()==0:
    os.setsid()
    Path({str(ready)!r}).write_text(str(parent)+' '+str(os.getpid()))
time.sleep(30)
'''], env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=output, start_new_session=True)
        def cleanup():
            if ready.exists():
                for pid in map(int, ready.read_text().split()):
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)
        self.addCleanup(cleanup)
        deadline = time.monotonic() + 5
        while not ready.exists():
            if time.monotonic() > deadline or process.poll() is not None:
                self.fail('owned payload did not become ready')
            time.sleep(0.001)
        _, hard = resource.prlimit(process.pid, resource.RLIMIT_NOFILE)
        resource.prlimit(process.pid, resource.RLIMIT_NOFILE, (0, hard))
        self.assertEqual(process.wait(timeout=8), 125)
        self.assertIn('Too many open files', errors.read_text())
        pids = [int(value) for value in ready.read_text().split()]
        self.assertEqual(len(pids), 2)
        for pid in pids:
            with self.assertRaises(ProcessLookupError, msg=f'owned process {pid} survived descriptor exhaustion'):
                os.kill(pid, 0)
        _, item = self.record()
        self.assertFalse(item['complete'])
        self.assertEqual(self.summary('--expect', 'exhausted').returncode, 2)

    def test_deadline_stays_armed_during_settlement_with_known_exit(self):
        self.directory.mkdir()
        record = self.directory / 'settlement.json'
        marker = self.root / 'cleanup'
        trace = self.root / 'records-trace'
        result = subprocess.run([str(SETTLEMENT_WRAPPER), '--suite', str(record), 'settlement',
                                 '--wall-hard', '0.5', '--', '/bin/sh', '-c', 'exit 7'],
                                env=dict(self.env, TIERS_CLEANUP_MARKER=str(marker),
                                         TIERS_RECORD_TRACE=str(trace)),
                                stdin=subprocess.DEVNULL, capture_output=True, timeout=5)
        self.assertEqual(result.returncode, 7, result.stderr)
        item = json.loads(record.read_text())
        self.assertTrue(item['starved'], 'settlement crossed the deadline without starvation')
        self.assertEqual(item['exit_code'], 7)
        self.assertIsNone(item['signal'])
        self.assertFalse(item['pending'])
        self.assertFalse(item['settling'])
        self.assertTrue(item['complete'])
        checkpoints = [json.loads(line) for line in trace.read_text().splitlines()]
        checkpoint = next(r for r in checkpoints if r['starved'] and not r['complete'])
        self.assertEqual(checkpoint['exit_code'], 7)
        self.assertIsNone(checkpoint['signal'])
        self.assertFalse(checkpoint['pending'])
        self.assertTrue(checkpoint['settling'])

    def test_unproven_cleanup_names_surviving_pid(self):
        self.directory.mkdir()
        ready = self.root / 'refused-pid'
        errors = self.root / 'refused-errors'
        output = errors.open('wb')
        self.addCleanup(output.close)
        process = subprocess.Popen([str(SETTLEMENT_WRAPPER), '--suite',
                                    str(self.directory / 'refused.json'), 'refused',
                                    '--wall-hard', '0.25', '--', sys.executable, '-I', '-c',
                                    'import os,signal,time; from pathlib import Path; '
                                    'signal.signal(signal.SIGTERM,signal.SIG_IGN); '
                                    f'Path({str(ready)!r}).write_text(str(os.getpid())); time.sleep(30)'],
                                   env=dict(self.env, TIERS_REFUSE_KILL='1'),
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=output, start_new_session=True)
        def cleanup():
            if ready.exists():
                try:
                    os.kill(int(ready.read_text()), signal.SIGKILL)
                except ProcessLookupError:
                    pass
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)
        self.addCleanup(cleanup)
        self.assertEqual(process.wait(timeout=8), 125)
        pid = int(ready.read_text())
        os.kill(pid, 0)
        self.assertIn(f'cpu-wrapper: surviving pids: {pid}\n', errors.read_text())
        _, item = self.record()
        self.assertFalse(item['complete'])
        self.assertEqual(self.summary('--expect', 'refused').returncode, 2)

    def test_wall_starvation_reaps_payload_group_and_escaped_child(self):
        for mode in ('term', 'kill', 'escaped'):
            with self.subTest(mode=mode):
                result = self.invoke(f'''import os,signal,time
mode={mode!r}
if mode=='kill': signal.signal(signal.SIGTERM,signal.SIG_IGN)
print(os.getpid(),flush=True)
if os.fork()==0:
    if mode=='escaped': os.setsid()
    print(os.getpid(),flush=True)
time.sleep(30)
''', suite=mode, wall_hard=0.25)
                self.assertEqual(result.returncode,
                                 -signal.SIGKILL if mode == 'kill' else -signal.SIGTERM,
                                 result.stderr)
                pids = [int(line) for line in result.stdout.splitlines()]
                self.assertEqual(len(pids), 2)
                for pid in pids:
                    with self.assertRaises(ProcessLookupError):
                        os.kill(pid, 0)
                item = next(r for r in CPU['records'](self.directory, tools=True)
                            if r['binary_id'] == mode)
                self.assertTrue(item['starved'])
                self.assertTrue(item['complete'])
                self.assertFalse(item['pending'])
                self.assertFalse(item['settling'])
                if mode != 'term':
                    self.assertGreaterEqual(item['wall_s'], 1.25)
                    self.assertEqual(item['leaked'], 1)
        result = self.summary('--expect', 'term', '--expect', 'kill', '--expect', 'escaped', '--json')
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report['verdict'], 'starved')
        self.assertEqual(report['suite']['starved'], 3)
        self.assertEqual(report['suite']['incomplete'], 0)
        self.assertEqual(report['failures'], [])

    def test_killed_supervisor_starved_checkpoint_is_invalid(self):
        ready = self.root / 'payload'
        process = subprocess.Popen([sys.executable, '-I', '-B', str(HERE / 'cpu-run'),
                                    '--out', str(self.directory), '--suite', 'killed',
                                    '--wall-hard', '0.25', '--', sys.executable, '-I', '-c',
                                    'import os,signal,time; from pathlib import Path; '
                                    'signal.signal(signal.SIGTERM,signal.SIG_IGN); '
                                    f'Path({str(ready)!r}).write_text(str(os.getpid())); time.sleep(30)'],
                                   env=self.env, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                   start_new_session=True)
        def cleanup():
            if ready.exists():
                try:
                    os.killpg(int(ready.read_text()), signal.SIGKILL)
                except ProcessLookupError:
                    pass
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)
        self.addCleanup(cleanup)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            paths = list(self.directory.glob('*.json'))
            if paths and json.loads(paths[0].read_text())['starved']:
                break
            time.sleep(0.001)
        else:
            self.fail('supervisor did not checkpoint starvation')
        process.kill()
        process.communicate(timeout=5)
        self.assertEqual(process.returncode, -signal.SIGKILL)
        _, item = self.record()
        self.assertTrue(item['starved'])
        self.assertTrue(item['pending'])
        self.assertFalse(item['complete'])
        result = self.summary('--expect', 'killed')
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn('incomplete', result.stderr)

    def test_wall_hard_validation_and_timely_completion(self):
        for value in ('0', '-1', 'nan', 'inf', 'bad'):
            with self.subTest(value=value):
                result = self.invoke('raise Exception("must not run")', wall_hard=value)
                self.assertEqual(result.returncode, 2, result.stderr)
        result = self.invoke('pass', wall_hard=5)
        self.assertEqual(result.returncode, 0, result.stderr)
        _, item = self.record()
        self.assertFalse(item['starved'])
        self.assertTrue(item['complete'])
        self.assertEqual(self.summary('--expect', 'tools/fixture.py').returncode, 0)

    def test_command_daemon_is_reaped_and_accounted(self):
        result = self.invoke('''import os,time
child=os.fork()
if child==0:
    os.setsid()
    if os.fork(): os._exit(0)
    print(os.getpid(),flush=True)
    end=time.process_time()+0.03
    while time.process_time()<end: pass
    time.sleep(30)
os.waitpid(child,0)
''')
        self.assertEqual(result.returncode, 0, result.stderr)
        with self.assertRaises(ProcessLookupError):
            os.kill(int(result.stdout), 0)
        _, item = self.record()
        self.assertTrue(item['complete'])
        self.assertEqual(item['leaked'], 1)
        self.assertGreater(item['user_s'] + item['system_s'], 0.03)

    def test_command_builds_missing_or_stale_wrapper_with_disk_admission(self):
        target = self.root / 'target with spaces'
        self.env['FIXTURE_TARGET'] = str(target)
        for stale in (False, True):
            with self.subTest(stale=stale):
                if stale:
                    os.utime(target / 'tiers-cpu-wrapper', (1, 1))
                result = self.invoke('print("suite output")', suite=str(stale))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, 'suite output\n')
                command = json.loads((self.root / 'commands').read_text())
                self.assertEqual(command, ['cc', '-std=c11', '-O2', '-static', '-Wall', '-Wextra',
                                          '-Werror', str(HERE / 'cpu-wrapper.c'),
                                          '-o', str(target / 'tiers-cpu-wrapper')])
                self.assertTrue((self.root / 'commands.disk').exists())
        self.env['FIXTURE_TARGET'] = str(self.root / 'failed target')
        self.env['FIXTURE_FAIL_BUILD'] = '1'
        result = self.invoke('raise Exception("must not run")', suite='failed')
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn('CPU wrapper build: exit 9', result.stderr)

    def test_command_build_settings_are_optional_and_disk_values_validated(self):
        for index, (prefix, minimum) in enumerate(((None, None), ("", ""),
                                                  ("wrap", None), (None, "0"))):
            with self.subTest(prefix=prefix, minimum=minimum):
                for key, value in (("TIERS_WRAPPER", prefix), ("TIERS_DISK_BYTES", minimum)):
                    self.env.pop(key, None)
                    if value is not None:
                        self.env[key] = value
                target = self.root / f"target {index}"
                self.env['FIXTURE_TARGET'] = str(target)
                (self.root / 'commands.disk').unlink(missing_ok=True)
                result = self.invoke('pass', suite=str(index))
                self.assertEqual(result.returncode, 0, result.stderr)
                command = json.loads((self.root / 'commands').read_text())
                self.assertEqual(command[:1], ['cc'] if prefix else ['-std=c11'])
                self.assertEqual((self.root / 'commands.disk').exists(), minimum == "0")
        for minimum in ('plenty', '-1'):
            self.env['TIERS_DISK_BYTES'] = minimum
            self.env['FIXTURE_TARGET'] = str(self.root / 'invalid disk target')
            (self.root / 'commands').unlink(missing_ok=True)
            (self.root / 'commands.disk').unlink(missing_ok=True)
            result = self.invoke('raise Exception("must not run")', suite=minimum)
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn('TIERS_DISK_BYTES', result.stderr)
            self.assertFalse((self.root / 'commands').exists())
            self.assertFalse((self.root / 'commands.disk').exists())

    def test_command_summary_requires_complete_expected_inventory(self):
        self.directory.mkdir()
        self.assertEqual(self.summary('--expect', 'missing').returncode, 2)
        self.assertIn('missing', self.summary('--expect', 'missing').stderr)
        self.assertEqual(self.summary().returncode, 2)
        result = self.invoke('pass')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.summary('--expect', 'tools/fixture.py', '--expect', 'missing').returncode, 2)
        self.assertEqual(self.summary('--expect', 'other').returncode, 2)
        path, item = self.record()
        for changes in ({'complete': False}, {'user_s': -1}, {'attempt': 2},
                        {'profile': 'default'}, {'test_name': 'other'}, {'settling': True},
                        {'starved': 1}, {'starved': None}):
            with self.subTest(changes=changes):
                CPU['save'](path, dict(item, **changes))
                self.assertEqual(self.summary('--expect', 'tools/fixture.py').returncode, 2)
        CPU['save'](path, item)
        CPU['save'](self.directory / 'duplicate.json', item)
        self.assertEqual(self.summary('--expect', 'tools/fixture.py').returncode, 2)

    def test_command_summary_tools_budgets_and_multiple_suites(self):
        self.assertEqual(self.invoke('pass').returncode, 0)
        path, item = self.record()
        CPU['save'](path, dict(item, user_s=1.0, system_s=0.5))
        self.assertEqual(self.invoke('pass', suite='tools/second.py').returncode, 0)
        budget = self.root / 'budgets.toml'
        arguments = ['--expect', 'tools/fixture.py', '--expect', 'tools/second.py',
                     '--budgets', str(budget), '--json']
        budget.write_text('[tools."tools/fixture.py"]\ncpu_suite_s=1.5\ncpu_test_s=1.5\n')
        self.assertIn('tools', CPU['budgets'](budget, {'qa-jig'}))
        result = self.summary(*arguments)
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(result.stdout)
        self.assertEqual(report['suite']['tests'], 2)
        self.assertEqual(report['unobserved'], [])
        self.assertEqual(report['suite']['unobserved'], 0)
        budget.write_text('[tools."tools/fixture.py"]\ncpu_suite_s=1.0\ncpu_test_s=1.0\n')
        result = self.summary(*arguments)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout)['over_budget'],
                         [line + '\n' + REPAIR_LINE for line in
                          ('test tools/fixture.py suite: 1.500000s > 1.0s',
                           'suite tools/fixture.py: 1.500000s > 1.0s')])
        for content in ('tools=1', '[tools]\ncpu_suite_s=1',
                        '[tools."tools/fixture.py"]\ncpu_suite_s=nan',
                        '[tools."tools/fixture.py"]\nunknown=1'):
            with self.subTest(content=content):
                budget.write_text(content)
                self.assertEqual(self.summary(*arguments).returncode, 2)


if __name__ == '__main__':
    os.umask(0o077)
    unittest.main()
