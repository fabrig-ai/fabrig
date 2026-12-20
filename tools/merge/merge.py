"""Settle known conflicts."""
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time


BASELINES = {f'{tree}/scripts/old-forms.txt'
             for tree in ('skein', 'smith', 'jig', 'temper', 'hearth')}
ROW = re.compile(rb'(\S+)([ \t]+)([0-9]+)([ \t]*(?:\r?\n)?)')
RECORDINGS = {
    'temper/crates/temper-playground/stories/whiteboard/arrival.log': (
        'temper/tests/playground/tests/suite/walk.rs',
        ['cargo', 'nextest', 'run', '-p', 'temper-playground-world', '--test', 'suite',
         '-E', 'test(=walk::whiteboard_walks_from_the_welcome_to_arrival)']),
}
IMAGE = 'temper/tests/one-process/golden/settled-current'
IMAGE_TEST = 'upgrade::the_settled_image_matches_the_story'
IMAGE_COMMAND = ['cargo', 'nextest', 'run', '--locked', '--profile', 'worlds-temper',
                 '-p', 'temper-one-process-world', '--test', 'suite', '-E', f'test(={IMAGE_TEST})']
HOOK_CONFIG = '.temper/hooks/config.toml'
RESTORE_SECONDS = 60
SESSION_STOP_SECONDS = 5
GENERATOR_ENV = {'SKEIN_CODEGEN_WRITE': '1', 'TEMPER_INTERNAL_BUNDLE': 'none'}
CODECS = 'tools/merge/codecs.txt'
CODEC_GENERATORS = ('skein/testing/skein-codegen/', 'skein/crates/skein-codec/')
MARKER = re.compile(rb'^(?:<{7}|={7}|>{7}|\|{7})(?:[ \r\n]|$)', re.MULTILINE)
JOURNEY_WRITTEN = re.compile(
    r'temper/docs/design/client/(?:web|tui)/journeys/'
    r'(?:[^/]+/(?:recording|[0-9]{2,}\.(?:html|txt))'
    r'|skein-ui\.css|journey\.js|theme\.css|tui-journey\.js|looks\.html)')


class GitError(subprocess.CalledProcessError):
    def __str__(self):
        args = self.cmd[1:]
        if args[0] == '--literal-pathspecs':
            args = args[1:]
        invocation = ['git', args[0]]
        after_options = False
        for arg in args[1:]:
            operand = os.fsdecode(arg)
            if not after_options and operand == '--':
                after_options = True
                continue
            if not after_options and operand.startswith('-'):
                continue
            if not after_options:
                # Keep revision syntax while abbreviating SHA-1 and SHA-256 ids.
                revision = re.fullmatch(r'(\^?)([0-9a-f]{40}|[0-9a-f]{64})(\^1)?', operand)
                if revision:
                    prefix, commit, suffix = revision.groups()
                    operand = prefix + commit[:12] + (suffix or '')
            if not operand.isascii() or not operand.isprintable() or ' ' in operand:
                operand = ascii(operand)
            if len(operand) > 32:
                operand = operand[:29] + '...'
            invocation.append(operand)
        lines = [line for line in self.stderr.splitlines() if line]
        diagnostic = next((line for line in reversed(lines) if line.startswith((b'fatal: ', b'error: '))),
                          lines[-1] if lines else f'exit {self.returncode}'.encode('ascii'))
        return ' '.join(invocation) + ': ' + diagnostic.decode('utf-8', errors='replace')


def git(repository, *args):
    execution = subprocess.run(['git', *args], cwd=repository, capture_output=True)
    if execution.stderr:
        sys.stderr.buffer.write(execution.stderr)
        if not execution.stderr.endswith(b'\n'):
            sys.stderr.buffer.write(b'\n')
        sys.stderr.buffer.flush()
    if execution.returncode:
        raise GitError(execution.returncode, execution.args, execution.stdout, execution.stderr)
    return execution.stdout


def unmerged(repository):
    paths = {}
    for entry in git(repository, 'ls-files', '--unmerged', '-z').split(b'\0'):
        if entry:
            metadata, path = entry.split(b'\t', 1)
            mode, blob, stage = metadata.split()
            paths.setdefault(os.fsdecode(path), {})[int(stage)] = (mode, blob)
    return paths


def settle_journey(repository, path, base):
    # Read the commit, not stage 3: a rename can put that stage at another path.
    entry = git(repository, '--literal-pathspecs', 'ls-tree', '-z', base, '--', path)
    if entry:
        git(repository, '--literal-pathspecs', 'checkout', base, '--', path)
    else:
        git(repository, '--literal-pathspecs', 'rm', '-f', '--', path)
    return True


def baseline(data):
    counts = {}
    raised = set()
    lines = data.splitlines(keepends=True)
    for line in lines:
        if line.startswith(b'# Raised:'):
            raised.add(line.rstrip(b'\r\n'))
        if not line.strip() or line.startswith(b'#'):
            continue
        row = ROW.fullmatch(line)
        if row is None or row[1] in counts:
            raise ValueError('invalid baseline row')
        counts[row[1]] = int(row[3])
    return lines, counts, raised


def settle(repository, path, stages):
    if any(stage not in stages or stages[stage][0] not in (b'100644', b'100755')
           for stage in (2, 3)):
        return False
    head, head_counts, head_raised = baseline(git(repository, 'cat-file', 'blob', stages[2][1]))
    _, base_counts, base_raised = baseline(git(repository, 'cat-file', 'blob', stages[3][1]))
    if base_raised - head_raised:
        return False
    for index, line in enumerate(head):
        if line.startswith(b'#'):
            continue
        row = ROW.fullmatch(line)
        if row is not None:
            count = max(head_counts[row[1]], base_counts.get(row[1], 0))
            head[index] = row[1] + row[2] + str(count).encode('ascii') + row[4]
    target = repository / path
    if target.is_symlink() or not target.is_file():
        return False
    previous = target.read_bytes()
    try:
        target.write_bytes(b''.join(head))
        subprocess.run(['python3', '-I', '-B', 'scripts/old_forms.py', '--write'],
                       cwd=target.parent.parent, check=True)
        git(repository, 'add', '--', path)
    except (OSError, subprocess.CalledProcessError):
        target.write_bytes(previous)
        return False
    return True


def regenerate(repository, path, stages, conflicts):
    source, command = RECORDINGS[path]
    if source in conflicts or not (repository / source).is_file():
        print(f'{path}: generator source is missing or unmerged: {source}', file=sys.stderr)
        return False
    if any(stage not in stages or stages[stage][0] not in (b'100644', b'100755')
           for stage in (2, 3)):
        return False
    target = repository / path
    if target.is_symlink() or not target.is_file():
        return False
    previous = target.read_bytes()
    mode = target.stat().st_mode
    try:
        # The walk's build embeds this file. Leave it empty so the build can run
        # but success without a write still cannot settle the conflict.
        target.write_bytes(b'')
        subprocess.run(command, cwd=repository, check=True, stdin=subprocess.DEVNULL,
                       env={**os.environ, **GENERATOR_ENV})
        if target.is_symlink() or not target.is_file():
            raise ValueError('generator did not produce a regular file')
        generated = target.read_bytes()
        if not generated or MARKER.search(generated):
            raise ValueError('generator left an empty file or conflict markers')
        target.chmod(mode)
        git(repository, 'add', '--', path)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f'{path}: {error}', file=sys.stderr)
        if target.is_symlink():
            target.unlink()
        target.write_bytes(previous)
        target.chmod(mode)
        return False
    return True


def codec_list(repository, conflicts):
    if CODECS in conflicts:
        return {}
    modules = {}
    try:
        for line in (repository / CODECS).read_text(encoding='utf-8').splitlines():
            paths = line.split('#', 1)[0].split()
            if not paths:
                continue
            if len(paths) < 2 or paths[0] in modules or any(
                    Path(path).is_absolute() or '..' in Path(path).parts for path in paths):
                raise ValueError('invalid codec list row')
            modules[paths[0]] = paths[1:]
    except (OSError, ValueError) as error:
        print(f'{CODECS}: {error}', file=sys.stderr)
        return {}
    return modules


def regenerate_codec(repository, path, schemas, stages, conflicts):
    if any(source in conflicts or not (repository / source).is_file() for source in schemas):
        print(f'{path}: schema source is missing or unmerged', file=sys.stderr)
        return False
    if any(source.startswith(CODEC_GENERATORS) for source in conflicts):
        print(f'{path}: codec generator is unmerged', file=sys.stderr)
        return False
    if any(stage not in stages or stages[stage][0] not in (b'100644', b'100755')
           for stage in (2, 3)):
        return False
    target = repository / path
    if target.is_symlink() or not target.is_file():
        return False
    previous = target.read_bytes()
    mode = target.stat().st_mode
    replaced = False
    try:
        with tempfile.TemporaryDirectory(prefix='.merge-codec-', dir=target.parent) as temporary:
            subprocess.run(['cargo', 'run', '-p', 'skein-codegen', '--bin', 'skein-codegen', '--',
                            *schemas, temporary], cwd=repository, check=True, stdin=subprocess.DEVNULL,
                           env={**os.environ, **GENERATOR_ENV})
            output = Path(temporary) / target.name
            if output.is_symlink() or not output.is_file():
                raise ValueError('generator did not produce a regular file')
            generated = output.read_bytes()
            if not generated or MARKER.search(generated):
                raise ValueError('generator left an empty file or conflict markers')
            output.chmod(mode)
            output.replace(target)
            replaced = True
        git(repository, 'add', '--', path)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f'{path}: {error}', file=sys.stderr)
        if replaced:
            target.write_bytes(previous)
            target.chmod(mode)
        return False
    return True


def history_change(repository, side, other, path, removed):
    commit = git(repository, '--literal-pathspecs', 'log', '-1', '-z', '--format=%H',
                 '--diff-filter=D' if removed else '--diff-filter=A', '--no-renames',
                 side, '^' + other, '--', path).split(b'\0', 1)[0].strip()
    if not commit:
        return None
    commit = commit.decode('ascii')
    changes = iter(git(repository, 'diff-tree', '-r', '-z', '-M', '--name-status',
                       commit + '^1', commit).split(b'\0'))
    for status in changes:
        if not status:
            continue
        source = os.fsdecode(next(changes))
        if status.startswith(b'R'):
            target = os.fsdecode(next(changes))
            if removed and source == path:
                return {'kind': 'renamed', 'to': target, 'commit': commit[:12]}
            if not removed and target == path:
                return {'kind': 'renamed', 'from': source, 'commit': commit[:12]}
        elif removed and status == b'D' and source == path:
            return {'kind': 'deleted', 'commit': commit[:12]}
    return None


def left_record(repository, path, stages, head, base):
    changes = {}
    for name, stage, side, other in (('head', 2, head, base), ('base', 3, base, head)):
        if (1 in stages) != (stage in stages):
            changes[name] = history_change(repository, side, other, path, stage not in stages)
        else:
            changes[name] = None
    record = {'path': path, 'kind': 'unknown'}
    renamed = [name for name, change in changes.items()
               if change is not None and change['kind'] == 'renamed']
    if len(renamed) == 2:
        return {'path': path, 'kind': 'renamed', 'by': 'both'}
    for name, other_stage, other in (('head', 3, 'base'), ('base', 2, 'head')):
        change = changes[name]
        if change is not None and other_stage in stages and changes[other] is None:
            record['kind'] = change['kind']
            record['by'] = name
            for member in ('from', 'to', 'commit'):
                if member in change:
                    record[member] = change[member]
            return record
    if not any(changes.values()):
        if set(stages) == {1, 2, 3}:
            record['kind'] = 'modified'
        elif set(stages) == {2, 3}:
            record['kind'] = 'added'
    return record


def merge_timeout(repository):
    # The worker validates the file first. The standalone hook uses the old ten minutes on unreadable input.
    try:
        fd = os.open(repository / HOOK_CONFIG, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, 'rb') as config:
            if not stat.S_ISREG(os.fstat(config.fileno()).st_mode):
                raise ValueError('not a regular file')
            data = config.read(4097)
        if len(data) > 4096:
            raise ValueError('more than 4096 bytes')
        times = {}
        moment = None
        format_seen = False
        for number, line in enumerate(data.decode('utf-8').replace('\r\n', '\n').split('\n'), 1):
            body = line.partition('#')[0].strip(' \t')
            if not body:
                continue
            header = re.fullmatch(r'\[[ \t]*(deliver|finish|pre-merge|merge|close)[ \t]*\]', body)
            if header and header[1] not in times:
                moment = header[1]
                times[moment] = None
                continue
            assignment = re.fullmatch(r'(format|timeout_seconds)[ \t]*=[ \t]*([0-9]+)', body)
            if assignment:
                key, digits = assignment.groups()
                value = int(digits)
                if key == 'format' and moment is None and not format_seen and value == 1:
                    format_seen = True
                    continue
                if (key == 'timeout_seconds' and moment is not None and times[moment] is None
                        and 0 < value <= 4294967295):
                    times[moment] = value
                    continue
            raise ValueError(f'unreadable line {number}')
        seconds = times.get('merge')
        if seconds is not None:
            return seconds
        reason = 'no [merge] timeout_seconds'
    except (OSError, ValueError) as error:
        reason = str(error)
    print(f'{IMAGE}: {HOOK_CONFIG}: {reason}; using 600 s', file=sys.stderr)
    return 600


def session_processes(session):
    # Field 2 is parenthesized and can contain spaces and closing parentheses.
    for entry in Path('/proc').iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            fields = (entry / 'stat').read_bytes().rpartition(b')')[2].split()
        except (FileNotFoundError, ProcessLookupError):
            continue
        if len(fields) < 4:
            raise ValueError(f'cannot read {entry}/stat')
        if int(fields[3]) == session and fields[0] not in (b'Z', b'X'):
            yield int(entry.name)


def stop_image_session(execution):
    # nextest puts its tests in separate process groups within cargo's session.
    deadline = time.monotonic() + SESSION_STOP_SECONDS
    empty = False
    while True:
        execution.poll()
        members = list(session_processes(execution.pid))
        if not members and empty and execution.returncode is not None:
            return
        empty = not members
        for pid in members:
            try:
                if os.getsid(pid) == execution.pid:
                    os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        if time.monotonic() >= deadline:
            raise ValueError('could not stop the image generator session')
        time.sleep(0.01)


def run_image(repository, log, deadline):
    if deadline <= time.monotonic():
        print(f'{IMAGE}: no time left for the image generator', file=sys.stderr)
        return False
    try:
        execution = subprocess.Popen(IMAGE_COMMAND, cwd=repository, start_new_session=True,
                                     stdin=subprocess.DEVNULL, stdout=sys.stderr, stderr=log,
                                     env={**os.environ, **GENERATOR_ENV, 'TEMPER_TEST_UPGRADE_IMAGE': '1'})
    except OSError as error:
        print(f'{IMAGE}: {error}', file=sys.stderr)
        return False
    try:
        code = execution.wait(timeout=max(0, deadline - time.monotonic()))
    except subprocess.TimeoutExpired:
        code = None
    finally:
        stop_image_session(execution)
    summary = None
    try:
        log.seek(0)
        for line in log:
            sys.stderr.buffer.write(line)
            if re.match(rb'^[ \t]*Summary\b', line):
                summary = line
        sys.stderr.buffer.flush()
    except OSError as error:
        print(f'{IMAGE}: reading generator output: {error}', file=sys.stderr)
        return False
    if code is None:
        print(f'{IMAGE}: image generator timed out', file=sys.stderr)
    elif code != 0:
        print(f'{IMAGE}: image generator exited {code}', file=sys.stderr)
    elif summary is not None and re.match(rb'^[ \t]*Summary[ \t]+\[[^\]\n]+\][ \t]+1 test run\b', summary):
        return True
    else:
        print(f'{IMAGE}: image generator did not report exactly one test run', file=sys.stderr)
    return False


def check_image(directory):
    for path in directory.iterdir():
        mode = path.lstat().st_mode
        if stat.S_ISDIR(mode):
            check_image(path)
        elif stat.S_ISREG(mode):
            data = path.read_bytes()
            if b'\0' not in data and MARKER.search(data):
                raise ValueError(f'conflict marker in {path.name}')
        else:
            raise ValueError(f'not a regular image file: {path.name}')


def regenerate_image(repository, started):
    try:
        if os.getpid() not in list(session_processes(os.getsid(0))):
            raise ValueError('own process is not visible')
    except (OSError, ValueError, AttributeError) as error:
        print(f'{IMAGE}: cannot list session processes: {error}', file=sys.stderr)
        return False
    deadline = started + merge_timeout(repository) - RESTORE_SECONDS
    if deadline <= time.monotonic():
        print(f'{IMAGE}: no time left for the image generator', file=sys.stderr)
        return False

    directory = repository / IMAGE
    if directory.resolve() != directory:
        print(f'{IMAGE}: image directory is not at its own path', file=sys.stderr)
        return False
    with tempfile.TemporaryDirectory(prefix='.merge-image-', dir=os.environ['TEMPER_JOB']) as temporary:
        backup = Path(temporary) / 'image'
        if directory.exists():
            shutil.copytree(directory, backup, symlinks=True)
        with tempfile.TemporaryFile(dir=temporary) as log:
            passed = run_image(repository, log, deadline)
        if passed:
            try:
                if directory.resolve() != directory:
                    raise ValueError('generator did not produce an image directory')
                check_image(directory)
                git(repository, '--literal-pathspecs', 'add', '-A', '--', IMAGE)
                return True
            except (OSError, ValueError, GitError) as error:
                print(f'{IMAGE}: {error}', file=sys.stderr)
        # Do not recreate markers with git: it would lose the merge's labels
        # and the copy left by a modify/delete conflict.
        if directory.is_symlink() or (directory.exists() and not directory.is_dir()):
            directory.unlink()
        elif directory.is_dir():
            shutil.rmtree(directory)
        if backup.exists():
            shutil.move(backup, directory)
        return False


def in_image(path):
    return path.startswith(IMAGE + '/')


def image_conflicts(repository, conflicts, request):
    if not conflicts or not all(in_image(path) for path in conflicts):
        return []
    for path, stages in conflicts.items():
        record = left_record(repository, path, stages, request['head'], request['base'])
        if record['kind'] == 'unknown':
            return []
        if record['kind'] == 'renamed':
            endpoints = [record[key] for key in ('from', 'to') if key in record]
            if not endpoints or not all(map(in_image, endpoints)):
                return []
    return list(conflicts)


def result_bytes(settled, left):
    def encode(result):
        return (json.dumps(result, ensure_ascii=True, separators=(',', ':')) + '\n').encode('utf-8')

    result = {'settled': settled}
    if left:
        result['left'] = left
    encoded = encode(result)
    if len(encoded) <= 512:
        return encoded
    kept = {'settled': [], 'left': []}

    def bounded():
        result = {'settled': kept['settled']}
        if kept['left']:
            result['left'] = kept['left']
        omitted = {'left': len(left) - len(kept['left']),
                   'settled': len(settled) - len(kept['settled'])}
        if any(omitted.values()):
            result['more'] = {**omitted, 'read': 'git status --short; git log --name-status '
                                               '--diff-filter=DR HEAD...MERGE_HEAD'}
        return encode(result)

    for group, entries in (('left', left), ('settled', settled)):
        for entry in entries:
            kept[group].append(entry)
            if len(bounded()) > 512:
                kept[group].pop()
                break
    return bounded()


def main():
    started = time.monotonic()
    if len(sys.argv) != 3 or sys.argv[1] != 'merge':
        raise ValueError('usage: .temper/hooks/merge merge <request.json>')
    request = json.loads(Path(sys.argv[2]).read_bytes())
    if not isinstance(request, dict) or request.get('version') != 1:
        raise ValueError('expected a version 1 merge request')
    for member in ('head', 'base'):
        commit = request.get(member)
        if not isinstance(commit, str) or re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', commit) is None:
            raise ValueError(f'invalid {member} commit')
    repository = Path(__file__).resolve().parents[2]
    settled = set()
    conflicts = unmerged(repository)
    codecs = codec_list(repository, conflicts)
    for path, stages in sorted(conflicts.items()):
        try:
            if (path not in BASELINES and path not in RECORDINGS and path not in codecs
                    and JOURNEY_WRITTEN.fullmatch(path)
                    and settle_journey(repository, path, request['base'])):
                settled.add(path)
            # The baseline recount is suspended while the old-forms checks are: a
            # conflicted baseline is left to the resolution.
            # elif path in BASELINES and settle(repository, path, stages):
            #     settled.add(path)
            elif path in RECORDINGS and regenerate(repository, path, stages, conflicts):
                settled.add(path)
            elif (path in codecs
                  and left_record(repository, path, stages, request['head'], request['base'])['kind']
                  in ('modified', 'added')
                  and regenerate_codec(repository, path, codecs[path], stages, conflicts)):
                settled.add(path)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            print(f'{path}: {error}', file=sys.stderr)
    image = image_conflicts(repository, unmerged(repository), request)
    if image and regenerate_image(repository, started):
        settled.update(image)
    left = [left_record(repository, path, stages, request['head'], request['base'])
            for path, stages in unmerged(repository).items()]
    ordered = [path for path in conflicts if path in settled]
    (Path(os.environ['TEMPER_JOB']) / 'result.json').write_bytes(result_bytes(ordered, left))
    return 3 if left else 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        print(f'merge: {error}', file=sys.stderr)
        sys.exit(1)
