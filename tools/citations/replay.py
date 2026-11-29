#!/usr/bin/env python3
"""Replay new citation maps before a merge (temper/docs/design/protocol/tooling.md, 4.3)."""
import datetime
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

MAPS = b'tools/citations/maps/'
RESULT_BYTES = 512


class NoReplay(Exception):
    """A reason to make the ordinary merge instead."""


def git_run(repository, *args, check=True, env=None):
    return subprocess.run(('git', '-c', 'core.hooksPath=/dev/null', '-c', 'maintenance.auto=false', *args),
                          cwd=repository, env=env, check=check, capture_output=True)


def git(repository, *args, env=None):
    return git_run(repository, *args, env=env).stdout


def map_files(repository, commit):
    files = {}
    for record in git(repository, 'ls-tree', '-rz', commit, '--', MAPS).split(b'\0'):
        meta, _, path = record.partition(b'\t')
        if path.endswith(b'.map') and b'/' not in path[len(MAPS):]:
            mode, _, oid = meta.split()
            files[path] = mode, oid
    return files


def ordered_maps(repository, ancestor, tip, files):
    """Read the tip's map texts; use history only for their addition order and dates."""
    contents = {}
    for path, (mode, oid) in sorted(files.items()):
        if mode not in (b'100644', b'100755'):
            raise ValueError(f'{os.fsdecode(path)} is not a regular map file')
        data = git(repository, 'cat-file', 'blob', oid)
        lines = data.decode('utf-8', errors='surrogateescape').splitlines()
        if any(line.strip() and not line.lstrip().startswith('#') for line in lines):
            contents[path] = data
    if not contents:
        return []

    history = git(repository, 'log', '--reverse', '--topo-order', '--full-history',
                  '--diff-merges=first-parent', '--diff-filter=A', '--no-renames',
                  '--no-color', '--no-notes', '--no-show-signature', '--format=%x00%ct',
                  '--name-only', '-z', f'{ancestor}..{tip}', '--', b':(glob)' + MAPS + b'*.map')
    maps = []
    # The format gives a second NUL between commits; git prefixes the first path with LF.
    for addition in history.strip(b'\0').split(b'\0\0'):
        timestamp, _, paths = addition.partition(b'\0\n')
        for path in paths.split(b'\0'):
            if path in contents:
                maps.append((os.fsdecode(path), contents.pop(path), int(timestamp)))
    if contents:
        raise ValueError(f'no addition found for {os.fsdecode(min(contents))}')
    return maps


def move_error(result):
    lines = result.stderr.decode('utf-8', errors='replace').splitlines()
    if lines:
        return lines[0]
    if result.returncode == 1:
        _, _, wrong = result.stdout.decode('utf-8', errors='replace').partition('\nWrong:\n')
        if wrong:
            return 'Wrong: ' + wrong.splitlines()[0].strip()
    return f'move.py exited {result.returncode}'


def replay_tree(repository, scratch, label, start, maps, messages):
    if not maps:
        return git(repository, 'rev-parse', f'{start}^{{tree}}').decode('ascii').strip()
    worktree = scratch / label
    map_file = scratch / 'move.map'
    mover = Path(__file__).with_name('move.py').resolve()
    git(repository, 'worktree', 'add', '--detach', '--quiet', '--no-checkout', worktree, start)
    try:
        git(worktree, 'reset', '--quiet', '--hard', start)
        for path, data, timestamp in maps:
            map_file.write_bytes(data)
            date = datetime.datetime.fromtimestamp(timestamp, datetime.timezone.utc).date().isoformat()
            result = subprocess.run((sys.executable, '-I', '-B', mover, '--date', date, map_file),
                                    cwd=worktree, capture_output=True)
            if result.returncode:
                raise NoReplay(f"{path} doesn't apply to the {label}: {move_error(result)}")
            messages.append(f'replayed {path} on the {label}')
            # The mover requires a clean index before the next map.
            identity = dict(os.environ, GIT_AUTHOR_NAME='Citation replay', GIT_COMMITTER_NAME='Citation replay',
                            GIT_AUTHOR_EMAIL='replay@example.invalid', GIT_COMMITTER_EMAIL='replay@example.invalid',
                            GIT_AUTHOR_DATE=f'@{timestamp} +0000', GIT_COMMITTER_DATE=f'@{timestamp} +0000')
            git(worktree, 'commit', '--quiet', '--allow-empty', '--no-gpg-sign', '-m', 'Replay citation map',
                env=identity)
        return git(worktree, 'write-tree').decode('ascii').strip()
    finally:
        git(repository, 'worktree', 'remove', '--force', worktree)


def replay(repository, job, head, base, messages):
    result = git_run(repository, 'merge-base', '--all', head, base, check=False)
    if result.returncode == 1:
        raise NoReplay('no merge base')
    result.check_returncode()
    ancestors = result.stdout.decode('ascii').splitlines()
    if len(ancestors) != 1:
        raise NoReplay('more than one merge base')
    ancestor, = ancestors
    old, ours, theirs = (map_files(repository, rev) for rev in (ancestor, head, base))
    excluded = old.keys() | (ours.keys() & theirs.keys())
    head_maps = ordered_maps(repository, ancestor, head, {p: ours[p] for p in ours.keys() - excluded})
    base_maps = ordered_maps(repository, ancestor, base, {p: theirs[p] for p in theirs.keys() - excluded})
    if not head_maps and not base_maps:
        raise NoReplay('no new maps')

    with tempfile.TemporaryDirectory(prefix='citations-replay-', dir=job) as directory:
        scratch = Path(directory)
        return {
            'head': replay_tree(repository, scratch, 'head', head, base_maps, messages),
            'base': replay_tree(repository, scratch, 'base', base, head_maps, messages),
            'merge_base': replay_tree(repository, scratch, 'merge base', ancestor, base_maps + head_maps, messages),
        }


def encode(trees, said):
    return (json.dumps({**trees, 'said': said}, ensure_ascii=True, separators=(',', ':')) + '\n').encode('ascii')


def success_bytes(trees, messages):
    complete = encode(trees, '; '.join(messages))
    if len(complete) <= RESULT_BYTES:
        return complete
    def bounded(count):
        omitted = len(messages) - count
        note = f'{omitted} more map application' + ('s' if omitted != 1 else '')
        return encode(trees, '; '.join([*messages[:count], note]))

    kept = bounded(0)
    for count in range(1, len(messages)):
        candidate = bounded(count)
        if len(candidate) > RESULT_BYTES:
            break
        kept = candidate
    return kept


def refusal_bytes(said):
    complete = encode({}, said)
    if len(complete) <= RESULT_BYTES:
        return complete
    # Each character costs at least one byte, and JSON escapes can cost more.
    end = RESULT_BYTES - len(encode({}, '...'))
    while len(encode({}, said[:end] + '...')) > RESULT_BYTES:
        end -= 1
    return encode({}, said[:end] + '...')


def main(argv):
    if len(argv) != 2 or argv[0] != 'pre-merge':
        raise ValueError('usage: .temper/hooks/pre-merge pre-merge <request.json>')
    request = json.loads(Path(argv[1]).read_bytes())
    if not isinstance(request, dict) or type(request.get('version')) is not int or request['version'] != 1:
        raise ValueError('expected a version 1 merge request')
    for member in ('head', 'base'):
        commit = request.get(member)
        if not isinstance(commit, str) or re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', commit) is None:
            raise ValueError(f'invalid {member} commit')
    job = Path(os.environ['TEMPER_JOB'])
    repository = Path(__file__).resolve().parents[2]
    os.environ.update(GIT_NO_LAZY_FETCH='1', GIT_ALLOW_PROTOCOL='')
    messages = []
    try:
        trees = replay(repository, job, request['head'], request['base'], messages)
    except NoReplay as reason:
        (job / 'result.json').write_bytes(refusal_bytes(str(reason)))
        return 3
    (job / 'result.json').write_bytes(success_bytes(trees, messages))
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except subprocess.CalledProcessError as error:
        print(f"pre-merge: {error.stderr.decode('utf-8', errors='replace').strip() or error}", file=sys.stderr)
        sys.exit(1)
    except (OSError, ValueError, KeyError) as error:
        print(f'pre-merge: {error}', file=sys.stderr)
        sys.exit(1)
