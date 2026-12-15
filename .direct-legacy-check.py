import os
import subprocess
from pathlib import Path

changes = subprocess.check_output(['git', 'diff', '--binary'])
args = ['./tools/tiers/test', '-p', 'temper-engine-domain-world', '--test', 'suite', '--ignore-default-filter', '-E']
names = [
    'forge_routes::hints::both_fresh_base_facts_remain_dependencies_when_the_pull_and_branch_disagree',
    'forge_routes::landing::landing_failed::jigs_failed_landing_releases_its_branch_and_the_next_lands',
    'forge_routes::resolution_release::a_released_goal_landing_uses_fresh_facts_once_including_after_restart',
    'forge_routes::reviews::releasing_the_same_rejection_twice_keeps_its_account',
]
env = dict(os.environ, TEMPER_BUNDLE='none', TEMPER_INTERNAL_BUNDLE='none')
for which in ['change', 'started-from']:
    if which == 'started-from':
        # Undo only this run's tracked edits, not a commit or another branch.
        subprocess.run(['git', 'apply', '--reverse', '--whitespace=nowarn', '-'], input=changes, check=True)
    try:
        for number, name in enumerate(names):
            test = subprocess.run(args + [f'test(={name})'], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            Path(f'.direct-legacy-{which}-{number}.log').write_text(test.stdout)
            print(f'{which}: {name} (exit {test.returncode})', flush=True)
            lines = test.stdout.splitlines()
            for i, line in enumerate(lines):
                if 'panicked at' in line:
                    print(line[:200], lines[i + 1][:175], sep='\n', flush=True)
                    break
    finally:
        if which == 'started-from':
            subprocess.run(['git', 'apply', '--whitespace=nowarn', '-'], input=changes, check=True)
assert changes == subprocess.check_output(['git', 'diff', '--binary']), 'tested snapshot restored exactly'
