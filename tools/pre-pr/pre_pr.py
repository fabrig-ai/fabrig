"""Check a snapshot of the current working tree (tools/pre-pr/design.md, 1)."""
from collections import defaultdict
from contextlib import nullcontext
from difflib import SequenceMatcher
import fnmatch
from functools import cache
import glob
import json
import os
from pathlib import Path
import pwd
import re
import runpy
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib


TIERS = Path(__file__).resolve().parents[1] / 'tiers'
READ_BY_TESTS = '.config/gate/read-by-tests.txt'
# Close and the gate count some binaries differently (cargo-spawning boundary tests about 7% lower,
# client worlds up to 22% higher, 11-23), so a layer's sum can swing about 2% between them: close
# refuses only growth past the allowance by more than this share of the layer's base (section 4.1).
CLOSE_MARGIN = 0.03
# Budgets warn at close for now (the user, 12-01, as at the landing gate): a layer close would refuse is printed
# as a warning and refuses nothing. False refuses again (section 4.1).
CLOSE_BUDGETS_WARN = True
# None is a decision: the checkout holds no counts.
UNSELECTED_COUNTS = object()


def planner():
    return runpy.run_path(str(Path(__file__).with_name('workspace.py')))


class Tail:
    """Keep a bounded byte tail, including how much preceded it (section 6)."""

    def __init__(self):
        self.data = b''
        self.total = 0

    def add(self, data):
        self.total += len(data)
        self.data = (self.data + data)[-1536:]

    def text(self):
        data = self.data
        text = data.decode('utf-8', errors='replace').rstrip('\r\n') + '\n'
        if self.total == len(data) and len(text.encode()) <= 1536:
            return text
        # The marker and final newline count too. Discard only whole lines;
        # malformed tool bytes may expand when rendered as valid UTF-8.
        data = data[-1480:]
        while True:
            newline = data.find(b'\n')
            data = data[newline + 1:] if newline >= 0 else b''
            text = data.decode('utf-8', errors='replace').rstrip('\r\n') + '\n'
            marker = f'[… {self.total - len(data)} bytes cut]\n'
            if len((marker + text).encode()) <= 1536:
                return marker + text


def tail(text):
    result = Tail()
    result.add(text.encode('utf-8', errors='backslashreplace'))
    return result.text()


def first_line(error):
    return str(error).split('\n', 1)[0].split('\r', 1)[0]


def error_line(error):
    """The first error line within section 4 and 6's 512-byte bound."""
    return first_line(error).encode('utf-8', errors='backslashreplace')[:512].decode('utf-8', errors='ignore')


def stderr_line(text):
    """Bound the last line by the worker's stderr tail, including the newline."""
    return error_line(text).encode()[:127].decode('utf-8', errors='ignore') + '\n'


def print_broke(detail):
    sys.stderr.write('smith-check: not judged\n' + stderr_line(f'pre-pr: broke: {detail}'))
    sys.stderr.flush()


def run(arguments, cwd, env, output=None, stdout=False):
    """Stream tools and keep only a tail; a JSON consumer prints rendered text."""
    log = Tail()
    try:
        process = subprocess.Popen(arguments, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    except OSError as error:
        message = str(error) + '\n'
        print(message, end='', file=sys.stderr, flush=True)
        return 127, first_line(error) + '\n'
    with process:
        if output is not None:
            for line in process.stdout:
                output(line, log)
        else:
            while data := process.stdout.read1(4096):
                log.add(data)
                stream = sys.stdout if stdout else sys.stderr
                stream.buffer.write(data)
                stream.flush()
        code = process.wait()
    return code, log.text()


class RustcDiagnostic:
    """Keep located errors in stream order and track packages that failed to build (section 6)."""

    def __init__(self):
        self.errors = {}  # Ordered set of (code, message, place).
        self.first_coded = self.first_error = ''
        self.header = None
        self.place_lines = 0
        self.failed_packages = set()

    def consume(self, line, log):
        log.add(line)
        sys.stdout.buffer.write(line)
        sys.stdout.flush()
        if line.startswith((b'error[', b'error:', b'warning[', b'warning:')):
            self.place_lines = 0
            if not self.first_error and line.startswith(b'error: '):
                self.first_error = stderr_line(line[:512].decode(errors='replace'))
            if failed := re.match(rb'^error: could not compile `([^`]+)`', line):
                self.failed_packages.add(failed[1].decode(errors='replace'))
            elif error := re.match(rb'^error(?:\[(E[0-9]{4})\])?: (.*)', line[:512]):
                code = (error[1] or b'').decode()
                message = error[2].decode(errors='replace').strip()
                if code and not self.first_coded:
                    self.first_coded = stderr_line(f'rustc {code}: {message}')
                self.header = code, message
                self.place_lines = 3
        elif self.place_lines:
            self.place_lines -= 1
            arrow = line.lstrip()
            if not arrow:
                self.place_lines = 0
            elif arrow.startswith(b'--> '):
                self.place_lines = 0
                place = arrow[4:516].strip().decode(errors='replace')
                if place:
                    self.errors.setdefault((*self.header, place), None)


class FirstFailure:
    """Stream a Python suite, keeping unittest's first failed case for the failure's name (section 6)."""

    def __init__(self):
        self.case = ''

    def consume(self, line, log):
        log.add(line)
        sys.stdout.buffer.write(line)
        sys.stdout.flush()
        if not self.case and line.startswith((b'FAIL: ', b'ERROR: ')):
            self.case = line[:512].decode(errors='replace').strip()

    def reason(self, log):
        """The first failed case, else the log's last line: an import's error, the suite's own summary."""
        if self.case:
            return self.case
        lines = [text.strip() for text in log.splitlines() if text.strip() and not text.startswith('[… ')]
        return lines[-1] if lines else ''


def named(label, reason):
    """A command's failure named with what failed, within 200 bytes, so a typed refusal can carry it."""
    if not reason:
        return label
    return f'{label}: {reason}'.encode('utf-8', errors='backslashreplace')[:200].decode('utf-8', errors='ignore')


def test_diagnostic(case, output):
    """Keep a failed case and its panic for the close hold (section 4.1)."""
    lines = iter(output.splitlines())
    for line in lines:
        panic = re.fullmatch(r"thread '.+' (?:\(\d+\) )?panicked at (.+:\d+:\d+):", line[:1024].strip())
        if not panic:
            continue
        site = panic[1]
        detail = next(lines, '')[:1024].strip()
        assertion = re.fullmatch(r'assertion `left (==|!=) right` failed(?:: (.*))?', detail)
        if assertion:
            detail = assertion[2] or ''
            left, right = (next(lines, '')[:1024].strip() for _ in range(2))
            if left.startswith('left: ') and right.startswith('right: '):
                op = '!=' if assertion[1] == '==' else '=='
                values = f'{left[6:].strip()} {op} {right[7:].strip()}'
                detail = f'{detail}: {values}' if detail else values
        name = case.rsplit('::', 1)[-1]
        text = f'{name} {site}' + (f': {detail}' if detail else '')
        if len(text.encode('utf-8', errors='backslashreplace')) > 127:
            text = text.replace(site, site.rsplit('/', 1)[-1], 1)
        return stderr_line(text)
    return stderr_line('failed test ' + case)


def git(arguments, cwd, env):
    return subprocess.run(['git'] + arguments, cwd=cwd, env=env,
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, check=False)


def checked_git(args, root, env, data=None):
    result = subprocess.run(['git', *args], cwd=root, env=env, input=data,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors='replace').strip())
    return result.stdout


# Delivery selection starts from the worker's landing pin (section 1).
DELIVERY_REFS = ('refs/temper/landing', 'refs/remotes/origin/main')


UNCHECKED_SAVE = 'Unchecked: work in progress, saved before a question'


def change_base(root, env):
    """The merge base of HEAD, any pending MERGE_HEAD and the first usable delivery reference.

    The worker's unchecked saves are stepped past along first parents, so their edits are checked.
    """
    heads = ['HEAD']
    if git(['rev-parse', '--verify', '--quiet', 'MERGE_HEAD^{commit}'], root, env).returncode == 0:
        heads.append('MERGE_HEAD')
    for name in DELIVERY_REFS:
        result = git(['merge-base', name, *heads], root, env)
        if result.returncode or not result.stdout.strip():
            continue
        commit = result.stdout.decode().split()[0]
        name = f'merge base of {name} and HEAD'
        while git(['log', '-1', '--format=%s', commit], root, env).stdout.decode().rstrip('\n') == UNCHECKED_SAVE:
            parent = git(['rev-parse', '--verify', '--quiet', commit + '^1'], root, env)
            if parent.returncode:
                break
            commit = parent.stdout.decode().strip()
        return commit, name
    return None, None


def close_request_goal(data):
    """The goal of a version 1 close request, or None for any other bytes."""
    try:
        request = json.loads(data)
    except ValueError:
        return None
    if (not isinstance(request, dict) or set(request) != {'version', 'goal', 'changes'}
            or type(request['version']) is not int or request['version'] != 1):
        return None
    goal, changes = request['goal'], request['changes']
    if type(goal) is not int or goal <= 0 or not isinstance(changes, list):
        return None
    tasks = set()
    for change in changes:
        if (not isinstance(change, dict) or set(change) != {'task', 'landed'} or type(change['task']) is not int
                or change['task'] <= 0 or change['task'] in tasks or type(change['landed']) is not bool):
            return None
        tasks.add(change['task'])
    return goal


def close_job_goal(env):
    """Read the task number only from a valid close request."""
    if job := env.get('TEMPER_JOB'):
        try:
            goal = close_request_goal((Path(job) / 'request.json').read_bytes())
        except OSError:
            goal = None
        if goal is not None:
            return str(goal).encode('ascii')
    return None


def main_goal_landing(root, env):
    """Find the newest other goal's landing that HEAD holds (section 4.1)."""
    if git(['rev-parse', '--verify', '--quiet', 'HEAD^{commit}'], root, env).returncode:
        return None
    own_goal = close_job_goal(env)
    # Descendants come before ancestors even when their commit dates disagree.
    history = checked_git(['log', '--merges', '--topo-order', '--no-notes', '--no-show-signature', '-z',
                           '--format=%H%n%(trailers:key=Goal,valueonly,unfold)', 'HEAD'], root, env)
    for record in history.split(b'\0'):
        commit, _, goals = record.partition(b'\n')
        if any(goal != own_goal and re.fullmatch(rb'[1-9][0-9]*', goal) for goal in goals.split(b'\n')):
            return commit.decode('ascii')
    return None


def scope_base(root, env, scope, has_git, published=None):
    """The base a delivery or close check compares with, or why there is none."""
    if not has_git:
        return None, None, 'no base: this is no git checkout, so nothing says what changed'
    if scope == 'close':
        if published is None:
            try:
                base = main_goal_landing(root, env)
            except ValueError as error:
                return None, None, f'no base: {error_line(error)}'
            if base is None:
                return None, None, ("no base: main's counts are not in this checkout, "
                                    "and HEAD holds no other goal's landing into main")
            name = "main's newest goal landing in HEAD"
        else:
            # Main as last merged by the goal, also the base of its budget comparison (section 4.1).
            if problem := budget_problem(published):
                return None, None, f'no base: {problem}'
            base, name = published['base'], "main's newest published commit in HEAD"
    else:
        try:
            base, name = change_base(root, env)
        except ValueError as error:
            return None, None, f'no base: {error_line(error)}'
    lacks = "; the worker's checkout lacks what pre-PR compares with"
    if base is None:
        return None, None, f"no base: this checkout has no {' or '.join(DELIVERY_REFS)} sharing history with HEAD" + lacks
    if scope == 'close' and base == git(['rev-parse', 'HEAD'], root, env).stdout.decode().strip():
        # The goal's commits are already on main as this checkout has it, or there are none.
        return None, None, f'no base: the base found, {name}, is HEAD itself, so nothing says what the goal changed' + lacks
    return base, name, None


def changed_paths(root, env, base):
    """Paths whose present files differ from base: committed, staged, unstaged or new.

    A merge of main brings main's paths in too, which only widens the checks. A file is compared by
    its content: one whose stat data alone moved since the index saw it (a touch, a copy that kept
    the bytes, a filesystem retagging every inode) is no change. So the diff reads a copy of the
    checkout's index, refreshed, and the checkout's own index stays as it is.
    """
    names = set()
    with tempfile.TemporaryDirectory() as scratch:
        try:
            source = git_path(root, env, 'index')
        except ValueError:
            source = None
        private = env
        if source is not None and source.is_file():
            index = Path(scratch) / 'index'
            shutil.copy2(source, index)
            private = dict(env, GIT_INDEX_FILE=str(index))
            # Exit 1 names the files whose contents did change: they stay changed.
            git(['update-index', '-q', '--refresh'], root, private)
        # diff-index reads no diff configuration.
        for args in (['diff-index', '--name-only', '--no-renames', '-z', base, '--'],
                     ['ls-files', '--others', '--exclude-standard', '-z']):
            names.update(os.fsdecode(p) for p in checked_git(args, root, private).split(b'\0') if p)
    return sorted(names)


def git_path(root, env, name):
    return Path(os.fsdecode(checked_git(['rev-parse', '--path-format=absolute', '--git-path', name],
                                        root, env)).strip())


def seed(root, source_env, index):
    """Start from the checkout's own index, so that only changed files are hashed.

    copy2 keeps the index's time, so git still sees a same-size edit made in its second.
    """
    try:
        source = git_path(root, source_env, 'index')
    except ValueError:
        return False
    if not source.is_file():
        return False
    # Assume-unchanged and skip-worktree entries would keep their indexed blob, not the file.
    tags = checked_git(['ls-files', '-v', '-z'], root, source_env).split(b'\0')
    if any(tag[:1].islower() or tag[:1] == b'S' for tag in tags if tag):
        return False
    shutil.copy2(source, index)
    return True


def borrow_objects(work, objects):
    alternates = work / '.git/objects/info/alternates'
    alternates.parent.mkdir(parents=True, exist_ok=True)
    alternates.write_text(str(objects) + '\n')


def snapshot(root, work, env, source_env, index):
    """Index present file contents, including ignored files tracked by the caller."""
    private = dict(env, GIT_DIR=str(work / '.git'), GIT_WORK_TREE=str(root), GIT_INDEX_FILE=str(index))
    has_git = (root / '.git').exists()
    if has_git:
        # The base must be readable even when the private index starts empty.
        borrow_objects(work, git_path(root, source_env, 'objects'))
    seeded = has_git and not index.exists() and seed(root, source_env, index)
    try:
        checked_git(['add', '-A', '--', '.'], root, private)
    except ValueError:
        if not seeded:
            raise
        # An index git can't extend here (a split index, say) is replaced by a fresh one.
        index.unlink()
        checked_git(['add', '-A', '--', '.'], root, private)
    if has_git:
        if checked_git(['ls-files', '--unmerged', '-z'], root, source_env):
            raise ValueError('resolve and stage the remaining merge conflicts before delivery')
        tracked = checked_git(['ls-files', '-ci', '--exclude-standard', '-z'], root, source_env)
        ignored = [p for p in tracked.split(b'\0') if p and os.path.lexists(root / os.fsdecode(p))]
        if ignored:
            checked_git(['--literal-pathspecs', 'add', '-f', '--pathspec-from-file=-', '--pathspec-file-nul'],
                        root, private, b'\0'.join(ignored) + b'\0')
    return checked_git(['write-tree'], root, private).decode().strip()


class CheckFindings(Exception):
    """A check prevented selection, with its own findings rather than a checker exception."""

    def __init__(self, errors):
        super().__init__()
        self.errors = errors


def metadata(root, env):
    try:
        result = subprocess.run(['cargo', 'metadata', '--offline', '--no-deps', '--format-version', '1'],
                                cwd=root, env=env, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
    except OSError as error:
        raise CheckFindings([broken('cargo metadata', error)]) from error
    sys.stderr.buffer.write(result.stderr)
    sys.stderr.flush()
    if result.returncode:
        log = result.stderr.decode(errors='replace')
        raise CheckFindings(command_errors('cargo metadata', result.returncode, log))
    return json.loads(result.stdout)


def members(data):
    return {p['name']: p for p in data['packages'] if p['id'] in data['workspace_members']}


def package_directories(packages):
    return {Path(p['manifest_path']).parent.parts: name for name, p in packages.items()}


def owner(path, directories):
    """The longest leading run of whole path components (section 3), lexically."""
    parts = path.parts
    for length in range(len(parts), -1, -1):
        name = directories.get(parts[:length])
        if name is not None:
            return name
    return None


def read_by_tests(root):
    """The numbered glob and reader declarations (tools/pre-pr/design.md, 3)."""
    path = root / READ_BY_TESTS
    try:
        text = path.read_text()
    except FileNotFoundError:
        return []
    declarations = []
    for number, line in enumerate(text.splitlines(), 1):
        fields = line.partition('#')[0].split()
        if fields:
            glob, *readers = fields
            declarations.append((number, glob, readers))
    return declarations


def documentation(path):
    return path.endswith('.md') or 'docs' in Path(path).parts[:-1]


def test_input_globs(root, declarations=None):
    """The gate's declared test inputs: read-by-tests globs and the fixture readers' paths."""
    if declarations is None:
        declarations = read_by_tests(root)
    globs = [glob for _, glob, _ in declarations]
    registry = root / '.config/fixture-readers.toml'
    if registry.exists():
        for fixture in tomllib.loads(registry.read_text()).get('fixture', []):
            if fixture.get('reader'):
                globs.extend(fixture['paths'])
            globs.extend(fixture.get('regenerate', []))
    return globs


def workspace_wide(path):
    """An input that can change how every package builds or tests."""
    return (path in ('Cargo.lock', 'Cargo.toml', 'rust-toolchain', 'rust-toolchain.toml', '.config/nextest.toml')
            or path.startswith('.cargo/'))


def table(document, key):
    """Read an optional TOML table, refusing a value of another shape."""
    if not isinstance(document, dict):
        raise ValueError(f'expected a table containing {key}')
    value = document.get(key, {})
    if not isinstance(value, dict):
        raise ValueError(f'{key} is not a table')
    return value


def same_toml(before, after):
    """Compare TOML values without treating a boolean as an integer."""
    if type(before) is not type(after):
        return False
    if isinstance(before, dict):
        return before.keys() == after.keys() and all(same_toml(before[key], after[key]) for key in before)
    if isinstance(before, list):
        return len(before) == len(after) and all(same_toml(old, new) for old, new in zip(before, after))
    return before == after


def changed_keys(before, after):
    """The keys added, removed or changed in two TOML tables."""
    return {key for key in before.keys() | after.keys() if not same_toml(before.get(key), after.get(key))}


def changed_tables(before, after):
    """Find changed keys and require a table wherever one is present."""
    keys = changed_keys(before, after)
    for key in sorted(keys):
        if not isinstance(before.get(key, {}), dict) or not isinstance(after.get(key, {}), dict):
            raise ValueError(f'{key} is not a table')
    return keys


def lock_dependency(reference, by_name):
    """Resolve Cargo's name, name and version, or name, version and source."""
    name, *qualifiers = reference.split(' ', 2)
    matches = by_name[name]
    if qualifiers:
        matches = [key for key in matches if key[1] == qualifiers[0]]
    if len(qualifiers) == 2:
        matches = [key for key in matches if qualifiers[1] == f'({key[2]})']
    if len(matches) != 1:
        raise ValueError(f'lock dependency {name!r} has no unique entry')
    return matches[0]


def lock_graph(document):
    """Read lock entries and resolve their edges within this version of the lock."""
    version = document.get('version')
    if set(document) - {'version', 'package'} or type(version) is not int or version not in (3, 4):
        raise ValueError('unsupported lock format')
    entries, by_name = {}, defaultdict(list)
    rows = document.get('package', [])
    if not isinstance(rows, list):
        raise ValueError('lock packages must be an array')
    for row in rows:
        if not isinstance(row, dict) or set(row) - {'name', 'version', 'source', 'checksum', 'dependencies'}:
            raise ValueError('unsupported lock entry')
        key = (row.get('name'), row.get('version'), row.get('source'))
        if (not all(isinstance(part, str) and part for part in key[:2])
                or not all(isinstance(row[field], str) and row[field]
                           for field in ('source', 'checksum') if field in row) or key in entries):
            raise ValueError('invalid or duplicate lock entry')
        references = row.get('dependencies', [])
        if not isinstance(references, list) or not all(isinstance(ref, str) for ref in references):
            raise ValueError('invalid lock dependencies')
        entries[key] = (references, row.get('checksum'))
        by_name[key[0]].append(key)
    return {key: (frozenset(lock_dependency(ref, by_name) for ref in references), checksum)
            for key, (references, checksum) in entries.items()}


def lock_users(graph, moved, packages):
    """Walk reverse lock edges up to the workspace members that use them."""
    consumers = defaultdict(set)
    local_names = set()
    for key, (dependencies, _) in graph.items():
        name, _, source = key
        if source is None and name in packages:
            if name in local_names:
                raise ValueError(f'lock has multiple local entries for {name}')
            local_names.add(name)
        for dependency in dependencies:
            consumers[dependency].add(key)
    seen, pending, selected = set(moved), list(moved), set()
    while pending:
        key = pending.pop()
        name, _, source = key
        if source is None and name in packages:
            selected.add(name)
        else:
            new = consumers[key] - seen
            seen.update(new)
            pending.extend(new)
    return selected


def lock_effect(before, after, packages):
    """Select workspace lock entries and users of changed external entries."""
    if before.get('version') != after.get('version'):
        raise ValueError('lock format version changed')
    old, new = lock_graph(before), lock_graph(after)
    removed = old.keys() - new.keys()
    bumped = {key for key, entry in new.items() if old.get(key) != entry}
    if not (removed or bumped):
        return set(), 'lock entries unchanged'
    selected = lock_users(new, bumped, packages) | lock_users(old, removed, packages)
    moved = removed | bumped
    external = {key for key in moved if key[2] is not None}
    removed_external = [key for key in removed if key[2] is not None]
    added_external = [key for key in new.keys() - old.keys() if key[2] is not None]
    if len(removed_external) == len(added_external) == 1:
        name, version, source = removed_external[0]
        new_name, new_version, new_source = added_external[0]
        if (name, source) == (new_name, new_source):
            return selected, f'{name} {version} to {new_version}'
    if len(external) == 1:
        key = next(iter(external))
        name, version, _ = key
        verb = 'removed' if key in removed else 'added' if key not in old else 'changed'
        return selected, f'{name} {version} lock entry {verb}'
    if len(moved) == 1:
        name, version, _ = next(iter(moved))
        return selected, f'{name} {version} lock entry changed'
    return selected, f'{len(moved)} lock entries changed'


def profile_package_changes(before, after):
    """Find changed package overrides and check the remaining profile settings."""
    names = set()
    old_profiles, new_profiles = table(before, 'profile'), table(after, 'profile')
    for profile in sorted(old_profiles.keys() | new_profiles.keys()):
        old, new = table(old_profiles, profile), table(new_profiles, profile)
        if changed_keys(old, new) - {'package'}:
            raise ValueError(f'profile.{profile} settings outside package overrides changed')
        names.update(changed_tables(table(old, 'package'), table(new, 'package')))
    return names


def profiled_packages(names, packages, read_lock):
    """Select the named members and workspace users of named lock entries."""
    external = names - packages.keys()
    selected = names - external
    if any(not re.fullmatch(r'[A-Za-z0-9_-]+', name) for name in external):
        raise ValueError('package profile override uses a selector other than a name')
    for base in (False, True):
        if not external:
            break
        graph = read_lock(base)
        moved = {key for key in graph if key[0] in external}
        selected.update(lock_users(graph, moved, packages))
        external -= {key[0] for key in moved}
    if external:
        raise ValueError(f'cannot resolve package profile overrides for {", ".join(sorted(external))}')
    return selected


def workspace_dependency_users(keys, manifests):
    """Find inherited dependencies by their manifest keys, including aliases and targets."""
    selected = set()
    sections = ('dependencies', 'dev-dependencies', 'build-dependencies', 'dev_dependencies', 'build_dependencies')
    for name, manifest in manifests.items():
        scopes = [manifest, *table(manifest, 'target').values()]
        dependencies = (value for scope in scopes for section in sections
                        for key, value in table(scope, section).items() if key in keys)
        if any(isinstance(value, dict) and value.get('workspace') is True for value in dependencies):
            selected.add(name)
    return selected


def dependency_spec(dependencies, key):
    """Read an inherited dependency's options, including shorthand versions."""
    value = dependencies.get(key, {})
    if isinstance(value, str):
        return {}
    if not isinstance(value, dict):
        raise ValueError(f'workspace dependency {key} is not a version or a table')
    return value


def workspace_dependency_effect(before, after, keys, packages, read_lock):
    """Select path members and lock users affected by unified features."""
    selected, feature_packages = set(), set()
    for key in sorted(keys):
        old, new = dependency_spec(before, key), dependency_spec(after, key)
        old_name, new_name = old.get('package', key), new.get('package', key)
        for value, name in ((old, old_name), (new, new_name)):
            if not isinstance(name, str) or not name:
                raise ValueError(f'workspace dependency {key} has no package name')
            if 'path' in value and name in packages:
                selected.add(name)
        features = ('features', 'default-features')
        old_features = {field: old[field] for field in features if field in old}
        new_features = {field: new[field] for field in features if field in new}
        if not same_toml(old_features, new_features) or (old_name != new_name and old_features):
            if key in before:
                feature_packages.add(old_name)
            if key in after:
                feature_packages.add(new_name)
    if feature_packages:
        for at_base in (False, True):
            graph = read_lock(at_base)
            moved = {entry for entry in graph if entry[0] in feature_packages}
            selected.update(lock_users(graph, moved, packages))
    return selected


def workspace_lint_users(manifests):
    """Find members that inherit workspace lint levels."""
    selected = set()
    for name, manifest in manifests.items():
        inherits = table(manifest, 'lints').get('workspace', False)
        if not isinstance(inherits, bool):
            raise ValueError(f'{name} has an invalid lints.workspace setting')
        if inherits:
            selected.add(name)
    return selected


def workspace_manifest_effect(before, after, packages, read_lock):
    """Select members affected by workspace dependency and lint settings."""
    old, new = table(before, 'workspace'), table(after, 'workspace')
    changes = changed_keys(old, new)
    if changes - {'members', 'dependencies', 'lints'} or ('workspace' in before) != ('workspace' in after):
        raise ValueError('workspace settings changed')
    old_lints, new_lints = table(old, 'lints'), table(new, 'lints')
    lint_changes = changed_keys(old_lints, new_lints)
    if lint_changes - {'rust', 'clippy', 'rustdoc'}:
        raise ValueError('unknown workspace lint settings changed')
    old_deps, new_deps = table(old, 'dependencies'), table(new, 'dependencies')
    keys = changed_keys(old_deps, new_deps)
    selected, reasons = set(), []
    listings = changes & {'members', 'lints'}
    if listings:
        reasons.append('change to workspace ' + ' and '.join(sorted(listings)))
    if keys or 'rust' in lint_changes:
        manifests = {name: tomllib.loads(Path(package['manifest_path']).read_text())
                     for name, package in packages.items()}
    if 'rust' in lint_changes:
        selected.update(workspace_lint_users(manifests))
    if keys:
        reasons.append('workspace dependencies ' + ', '.join(sorted(keys)))
        selected.update(workspace_dependency_users(keys, manifests))
        selected.update(workspace_dependency_effect(old_deps, new_deps, keys, packages, read_lock))
    return selected, reasons


def cargo_config_effect(before, after, packages, read_lock, *, manifest):
    """Select the build packages affected by the root manifest or Cargo configuration."""
    profiles = profile_package_changes(before, after)
    reasons = ['package profile overrides for ' + ', '.join(sorted(profiles))] if profiles else []
    remaining = changed_keys(before, after) - {'profile', 'workspace' if manifest else 'alias'}
    if remaining:
        raise ValueError(f'{", ".join(sorted(remaining))} settings changed')
    selected = profiled_packages(profiles, packages, read_lock)
    if manifest:
        workspace_packages, workspace_reasons = workspace_manifest_effect(before, after, packages, read_lock)
        selected.update(workspace_packages)
        reasons.extend(workspace_reasons)
    elif not same_toml(before.get('alias'), after.get('alias')):
        reasons.append('alias table')
    return selected, ' and '.join(reasons) or 'settings unchanged'


@cache
def one_process():
    """Use the runner's filter grammar and nextest binary names."""
    return runpy.run_path(str(TIERS / 'one_process.py'))


def close_nextest_config(document):
    """Keep the top-level settings and the default and fuzzy profiles."""
    profiles = {key: value for key, value in table(document, 'profile').items() if key in ('default', 'fuzzy')}
    return {key: value for key, value in document.items() if key != 'profile'}, profiles


def nextest_binaries(packages, runner):
    """Read each workspace test binary's filter fields from Cargo targets."""
    for name, package in packages.items():
        for target in package['targets']:
            binary_id = runner['target_binary_id'](package, target)
            if binary_id is not None:
                kind = target['kind'][0]
                if binary_id == name and kind != 'proc-macro':
                    kind = 'lib'
                yield dict(package=name, binary=target['name'], binary_id=binary_id, kind=kind)


def nextest_overrides(profile):
    """Read the overrides the runner uses, in file order."""
    overrides = profile.get('overrides', [])
    if not isinstance(overrides, list) or not all(isinstance(item, dict) for item in overrides):
        raise ValueError('overrides must be an array of tables')
    return [override for override in overrides if 'platform' not in override]


def toml_key(value):
    """Make TOML values hashable for alignment, ignoring table key order."""
    if isinstance(value, dict):
        return frozenset((key, toml_key(item)) for key, item in value.items())
    if isinstance(value, list):
        return tuple(toml_key(item) for item in value)
    return type(value), value


def match_overrides(previous, current, groups, binaries, compile_filter):
    """Select filter matches of changed overrides and overrides using changed groups."""
    old, new = nextest_overrides(previous), nextest_overrides(current)
    alignment = SequenceMatcher(None, list(map(toml_key, old)), list(map(toml_key, new)), autojunk=False)
    changed = [override for tag, start_old, end_old, start_new, end_new in alignment.get_opcodes()
               if tag != 'equal' for override in old[start_old:end_old] + new[start_new:end_new]]
    group_users = [override for override in old + new if override.get('test-group') in groups]
    selected = set()
    for override in changed + group_users:
        match = compile_filter(override.get('filter', 'all()'))
        selected.update((binary['package'], binary['binary_id']) for binary in binaries if match(binary))
    return selected, bool(changed)


def nextest_effect(before, after, packages):
    """Select the binaries whose filter, override or test group can change."""
    old, old_profiles = close_nextest_config(before)
    new, new_profiles = close_nextest_config(after)
    if same_toml(old, new) and same_toml(old_profiles, new_profiles):
        return set(), 'close settings unchanged'
    if old_profiles.keys() != new_profiles.keys():
        raise ValueError('a close profile was added or removed')
    old_groups, new_groups = table(old, 'test-groups'), table(new, 'test-groups')
    groups = changed_tables(old_groups, new_groups)
    top = changed_keys(old, new) - {'test-groups'}
    if top:
        raise ValueError(f'top-level {", ".join(sorted(top))} settings changed')

    runner = one_process()
    binaries = list(nextest_binaries(packages, runner))
    selected, reasons = set(), []
    old_default = table(old_profiles, 'default').get('default-filter', 'all()')
    new_default = table(new_profiles, 'default').get('default-filter', 'all()')

    @cache
    def compile_filter(expression, specialize=False):
        if not isinstance(expression, str):
            raise ValueError('nextest filter must be a string')
        return runner['filterset'](expression, specialize=specialize)

    for name in sorted(old_profiles):
        previous, current = table(old_profiles, name), table(new_profiles, name)
        if changed_keys(previous, current) - {'default-filter', 'overrides'}:
            raise ValueError(f'{name} profile settings changed')
        old_filter = previous.get('default-filter', old_default)
        new_filter = current.get('default-filter', new_default)
        match_old, match_new = compile_filter(old_filter, True), compile_filter(new_filter, True)
        if previous.get('default-filter') != current.get('default-filter') and old_filter != new_filter:
            reasons.append(f'{name} filter')
            selected.update((binary['package'], binary['binary_id']) for binary in binaries
                            if match_old(binary) != match_new(binary))
        matches, moved = match_overrides(previous, current, groups, binaries, compile_filter)
        selected.update(matches)
        if moved:
            reasons.append(f'{name} overrides')
    if groups:
        reasons.append('test groups ' + ', '.join(sorted(groups)))
    return selected, ' and '.join(reasons) or 'close settings unchanged'


def workspace_effects(root, inputs, packages, repository, env, base):
    """Map shared inputs to the planner's build packages and test-only targets."""
    builds, tests, wide = set(), set(), False
    shared = {path for path in inputs if workspace_wide(path)}

    @cache
    def base_text(path):
        if not base:
            raise ValueError('no base for comparison')
        offline = dict(env, GIT_ALLOW_PROTOCOL='', GIT_NO_LAZY_FETCH='1')
        blob = git(['show', f'{base}:{path}'], repository, offline)
        if blob.returncode:
            raise ValueError('base blob unavailable')
        return blob.stdout.decode()

    @cache
    def read_lock(at_base):
        source = base_text('Cargo.lock') if at_base else (root / 'Cargo.lock').read_text()
        return lock_graph(tomllib.loads(source))

    for path in sorted(shared):
        try:
            if path not in ('Cargo.lock', 'Cargo.toml', '.config/nextest.toml', '.cargo/config.toml', '.cargo/config'):
                raise ValueError('shared build input changed')
            before = tomllib.loads(base_text(path))
            after = tomllib.loads((root / path).read_text())
            if path == '.config/nextest.toml':
                selected, detail = nextest_effect(before, after, packages)
                if selected:
                    flags = one_process()['target_flags']
                    tests.update((name, tuple(flags(binary_id))) for name, binary_id in selected)
                count = "1 test program's package" if len(selected) == 1 else f"{len(selected)} test programs' packages"
            else:
                if path == 'Cargo.lock':
                    selected, detail = lock_effect(before, after, packages)
                else:
                    selected, detail = cargo_config_effect(before, after, packages, read_lock,
                                                          manifest=path == 'Cargo.toml')
                builds.update(selected)
                count = '1 package' if len(selected) == 1 else f'{len(selected)} packages'
            print(f'pre-pr: {path}: {first_line(detail)} selects {count}', flush=True)
        except tomllib.TOMLDecodeError:
            wide = True
            print(f'pre-pr: every package: {path} (unparsable TOML)', flush=True)
        except (ValueError, OSError, RecursionError, TypeError) as error:
            wide = True
            print(f'pre-pr: every package: {path} ({first_line(error)})', flush=True)
    return dict(wide=wide, build_packages=builds, test_targets=tests, shared_inputs=shared)


def code_inputs(paths, data, root, *, local_manifests=False, globs=None):
    """Use package ownership and the gate's declared readers (section 3)."""
    directories = package_directories(members(data))
    if local_manifests:
        # Light checks need only know whether any changed file can belong to a package.
        parents = {parent for path in paths if not documentation(path) for parent in Path(path).parents}
        for parent in parents:
            manifest = root / parent / 'Cargo.toml'
            if manifest.is_file() and (parent != Path('.') or 'package' in tomllib.loads(manifest.read_text())):
                directories[(root / parent).parts] = True
    if globs is None:
        globs = test_input_globs(root)
    selected = []
    for path in paths:
        name = Path(path).name
        registered = any(fnmatch.fnmatchcase(path, pattern) for pattern in globs)
        source = path.endswith('.rs') or name in (
            'Cargo.toml', 'Cargo.lock', 'clippy.toml', 'rustfmt.toml', '.rustfmt.toml',
            'rust-toolchain', 'rust-toolchain.toml')
        # Prose is code only when a reader is declared; directory ownership
        # alone must not turn a package README into a build.
        if source or registered or (not documentation(path) and (
                '.cargo' in Path(path).parts[:-1] or path.startswith(('.config/', 'tools/'))
                or path in ('.temper/hooks/deliver', '.temper/hooks/finish', HOOK_CONFIG)
                or (path.startswith('skein/scripts/') and path.endswith('.sh'))
                or owner(root / path, directories) is not None
                or any(path in (f'{tree}/scripts/old_forms.py', f'{tree}/scripts/old-forms.txt')
                       for tree in ('skein', 'smith', 'jig', 'temper', 'hearth')))):
            selected.append(path)
    return selected


def baselines(name, root, env):
    """Keep each exceeded count, without a bounded-log parsing limit (section 5)."""
    errors = []

    def consume(line, log):
        log.add(line)
        sys.stderr.buffer.write(line)
        sys.stderr.flush()
        match = re.fullmatch(r'([^\n]+): count (\d+), baseline (\d+)\r?\n?',
                             line.decode(errors='replace'))
        if match:
            form, count, limit = match.groups()
            if int(count) > int(limit):
                errors.append(failure(f'old-forms {name} {form}', line.decode(errors='replace'),
                                      (name, form, int(count), int(limit))))

    code, log = run(['python3', '-I', '-B', 'scripts/old_forms.py'], root / name, env, consume)
    if code < 0:
        errors += [command_break('old-forms ' + name, code, log)]
    elif code != 1 or not errors:
        errors = command_errors('old-forms ' + name, code, log)
    return code, errors


def citations(tree_id, root, env):
    """Check the paths the snapshot's maps and contracts cite, and the maps' budgets."""
    args = ['python3', '-I', '-B', 'tools/citations/citations.py', '--all', '--head', tree_id]
    code, log = run(args, root, dict(env, GIT_ALLOW_PROTOCOL=''), stdout=True)
    return code, command_errors('citations', code, log)


def budget_table(root):
    """Validate this tree's figures using the budget runner's own reader."""
    cpu = runpy.run_path(str(root / 'tools/tiers/cpu.py'))
    repair = cpu.get('REPAIR_LINE')
    try:
        cpu['budgets'](root / 'tools/tiers/budgets.toml', layers=root / 'tools/tiers/layers.toml')
    except (ValueError, KeyError, TypeError, OverflowError, RuntimeError) as error:
        detail = f'tools/tiers/budgets.toml: {error}'
        if repair:
            detail += '\n' + repair
        return [failure('budgets', detail)]
    return []


def close_measurements(runs, cpu):
    """Read the counts of whole binaries from the focused steps (section 4.1)."""
    measured = {}
    landed = {f'fabrig-boundary::{name}' for name in planner()['LANDED_CASES']}
    for directory in runs:
        results = json.loads((directory / 'results.json').read_bytes())
        counting = results['counting']
        if counting is None and results['selected'] == 0:
            continue
        counting = counting or {}
        if not counting.get('counted'):
            # A run of only the step supplies no figures for the close to judge.
            if results['processes'] and all(record['binary_id'] == cpu['REPOSITORY_STEP']
                    for field in ('processes', 'tests', 'unobserved') for record in results[field]):
                continue
            raise ValueError(counting.get('why') or 'counting did not start')
        # The gate measures these binaries with their landed cases included.
        partial = cpu['partial_binaries'](results) | landed
        for process in results['processes']:
            if not cpu['budget_process'](process):
                continue
            binary = process['binary_id']
            key = process['tree'], process['layer']
            if binary in partial or None in key:
                continue
            count = process['instructions']
            if type(count) is not int or count < 0:
                raise ValueError(f'{binary} has no instruction count')
            _, total = measured.get(binary, (key, 0))
            measured[binary] = key, total + count
    return measured


def budget_input(counts, repository, env, data):
    """Select the applicable published counts while the real checkout is available."""
    if data is None:
        return None
    # Only selection in this checkout can make an outdated finding.
    data = {key: value for key, value in data.items() if key != 'outdated'}
    if 'unavailable' in data:
        return data
    if not (repository / '.git').exists() or git(['rev-parse', '--verify', '--quiet', 'HEAD^{commit}'],
                                                repository, env).returncode:
        return {'unavailable': 'the source checkout has no commit for budget selection'}
    window = data.get('commits')
    if not isinstance(window, list) or any(not isinstance(commit, str) or
            not re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', commit) for commit in window):
        return {'unavailable': 'invalid published commit window'}
    base = counts['base'](data, repository, env)
    selected = {**data, 'base': base}
    if base is None:
        shallow = git(['rev-parse', '--is-shallow-repository'], repository, env)
        incomplete = shallow.stdout.strip() != b'false' or git(['rev-list', '--count', 'HEAD'], repository, env).returncode
        if incomplete:
            selected = {'unavailable': 'source ancestry is incomplete; update from main and close again'}
        if isinstance(data.get('profiles'), dict):
            selected['outdated'] = 'ancestry' if incomplete else 'window'
    return selected


def budget_problem(data):
    """Why close cannot compare the goal with the published window (section 4.1)."""
    prefix = "main's published counts unavailable"
    if 'unavailable' in data:
        return f"{prefix}: {data['unavailable']}"
    if 'base' not in data or not isinstance(data.get('profiles'), dict):
        return f'{prefix}: invalid published counts'
    if data['base'] is None:
        return "the goal is older than main's last twenty landings; update from main and close again"
    return None


def close_counts(repository, env):
    """Select main's counts once for both close checks, also retaining the local source (section 4.1)."""
    if not (repository / '.git').exists():
        return None, None
    env = dict(env, GIT_ALLOW_PROTOCOL='', GIT_NO_LAZY_FETCH='1')
    tip = git(['rev-parse', '--verify', '--quiet', 'refs/temper/counts^{commit}'], repository, env)
    if tip.returncode == 0:
        counts = runpy.run_path(str(TIERS / 'counts.py'))
        ref = tip.stdout.decode().strip()
        data = counts['read'](repository, env, ref=ref)
        if data is not None:
            return budget_input(counts, repository, env, data), ref
    return None, None


def close_budgets(root, repository, env, runs, published=UNSELECTED_COUNTS):
    """Judge whole binaries against the selected published budget input, profile by profile (section 4.1).

    runs maps each profile to its run directories; a bare list is the focused profile's.
    Standalone callers can omit published; an explicit None needs no lookup or judgement.
    """
    data = published
    if data is UNSELECTED_COUNTS:
        try:
            data, _ = close_counts(repository, env)
        except (ValueError, OSError) as error:
            data = {'unavailable': error_line(error)}
    if data is None:
        return []
    if problem := budget_problem(data):
        return [broken('budgets', problem)]
    by_profile = runs if isinstance(runs, dict) else {'default': runs}
    base = data['base']

    counts = runpy.run_path(str(TIERS / 'counts.py'))
    cpu = runpy.run_path(str(TIERS / 'cpu.py'))
    with (root / 'tools/tiers/budgets.toml').open('rb') as file:
        gate = tomllib.load(file).get('gate', {})
    findings, warnings, figures, judged = [], [], [], 0
    for name, profile_runs in by_profile.items():
        which = '' if name == 'default' else name + ' '
        try:
            profile_counts = data['profiles'][name]
            old = counts['binaries'](data, name, base)
            base_layers, base_cpu = defaultdict(int), defaultdict(float)
            for binary, entry in old.items():
                key = entry['tree'], entry['layer']
                base_layers[key] += entry['instructions']
                base_cpu[key] += profile_counts['binaries'][binary]['cpu_s']
        except (KeyError, TypeError, ValueError):
            print(f"budgets: no {which}counts in main's published counts; no {which}verdict at close", flush=True)
            continue
        try:
            measured = close_measurements(profile_runs, cpu)
        except (OSError, ValueError, KeyError, TypeError) as error:
            print(f'budgets: no {which}verdict at close, instruction counts unavailable: {error_line(error)}',
                  flush=True)
            continue
        if not measured:
            continue
        judged += 1
        profile = gate.get(name, {})
        ceilings = cpu['gate_ceilings'](profile, 'instructions')
        credits = cpu['instruction_move_credits'](profile, profile_counts, base_layers, base_cpu)
        head = base_layers.copy()
        grew = defaultdict(list)
        for binary, (key, count) in measured.items():
            before = 0
            if binary in old:
                entry = old[binary]
                old_key = entry['tree'], entry['layer']
                head[old_key] -= entry['instructions']
                if old_key == key:
                    before = entry['instructions']
            head[key] += count
            if count > before:
                grew[key].append((count - before, binary))

        for key in sorted({key for key, _ in measured.values()}):
            before, after = base_layers[key], head[key]
            accepted = profile.get(key[0], {}).get(key[1], {}).get('accepted_instructions')
            allowance = counts['allowance'](before, credits.get(key, 0), accepted)
            ceiling = ceilings.get(key)
            limit = max(ceiling, accepted) if ceiling is not None and accepted is not None else ceiling
            over = limit is not None and before <= limit < after
            increase = after - before
            if not over and increase <= allowance:
                continue
            margin = int(before * CLOSE_MARGIN)
            sure = after > limit + margin if over else increase > allowance + margin
            found = findings if sure else warnings
            growth = f'{100 * increase / before:.2f}%' if before else 'n/a (zero at base)'
            reason = 'instruction growth over allowance'
            if over:
                bound = 'accepted instruction level' if limit != ceiling else 'instruction ceiling'
                reason = f'over {bound} {limit}'
            found.append(f'{key[0]} {name} {key[1]}: {reason}, {before} at base, {after} at head, '
                         f'growth {growth}, allowance {allowance} instructions')
            causes = sorted(grew[key], key=lambda cause: (-cause[0], cause[1]))
            if sure:
                figures.append(dict(tree=key[0], profile=name, layer=key[1], base=before, head=after,
                                    allowance=allowance, limit=limit if over else None, margin=margin,
                                    base_commit=base,
                                    binaries=[dict(binary=binary, growth=grown) for grown, binary in causes[:10]]))
            found.extend(f'  {binary}: +{increase} instructions' for increase, binary in causes[:10])
            if len(causes) > 10:
                found.append(f'  {len(causes) - 10} more binaries')
    if warnings:
        print(f'budgets: past the allowance at close by less than its {CLOSE_MARGIN:.0%} margin, a warning; '
              'the landing gate judges:\n' + '\n'.join(warnings), flush=True)
    if not findings:
        if judged and not warnings:
            print(f'budgets: within instruction budgets at close (base {base[:10]})', flush=True)
        return []
    if CLOSE_BUDGETS_WARN:
        print('budgets: past the allowance at close, a warning while budgets warn:\n' + '\n'.join(findings), flush=True)
        return []
    report = '\n'.join([*findings, cpu['REPAIR_LINE']])
    if len(report.encode()) >= 1536:
        print(report, flush=True)
    error = failure('budgets', report)
    error['figures'] = figures
    error['diagnostic'] = budget_line(figures[0]) + '\n'
    return [error]


def budget_line(figure):
    """One refusing layer in the hold's 128 bytes: what grew, by how much, against what."""
    head = f"budgets {figure['tree']} {figure.get('profile', 'default')} {figure['layer']}: "
    if figure['limit'] is not None:
        text = f"over {figure['limit'] / 1e9:.1f}e9 at {figure['head'] / 1e9:.1f}e9"
    else:
        base = figure['base'] or 1
        text = (f"+{100 * (figure['head'] - figure['base']) / base:.2f}%, allowance "
                f"{100 * figure['allowance'] / base:.2f}%")
    text += f", {figure['base'] / 1e9:.1f}e9 to {figure['head'] / 1e9:.1f}e9"
    if figure['binaries']:
        text += f", most {figure['binaries'][0]['binary']}"
    return (head + text).encode()[:127].decode(errors='ignore')


JOURNEY_ROOTS = tuple(f'temper/docs/design/client/{kind}/journeys' for kind in ('web', 'tui'))
JOURNEY_ASSETS = {'skein-ui.css', 'journey.js', 'theme.css', 'tui-journey.js', 'looks.html'}


def written_journey_file(path):
    for prefix in JOURNEY_ROOTS:
        if path.startswith(prefix + '/'):
            parts = path[len(prefix) + 1:].split('/')
            if len(parts) == 1:
                return parts[0] in JOURNEY_ASSETS
            return len(parts) == 2 and bool(parts[0]) and (
                parts[1] == 'recording' or re.fullmatch(r'[0-9]{2,}\.(?:html|txt)', parts[1]) is not None)
    return False


def journey_paths(root, source_env, work, env, tree_id, paths, base_id, head):
    """For check 8 only, leave out entries a merged tip holds as they stand in the snapshot."""
    if not paths or not head:
        return paths

    pending = git(['rev-parse', '--verify', '--quiet', 'MERGE_HEAD^{commit}'], root, source_env)
    tips = pending.stdout.decode().split() if pending.returncode == 0 else []
    merges = checked_git(['rev-list', '--first-parent', '--merges', '--parents', f'{base_id}..HEAD'], root, source_env)
    for line in merges.decode().splitlines():
        tips.extend(line.split()[2:])
    if not tips:
        return paths

    own = set(paths)
    for tip in dict.fromkeys(tips):
        differences = checked_git(['diff-tree', '-r', '--no-renames', '--name-only', '-z',
                                   '--ignore-submodules=none', tip, tree_id], work, env)
        # Intersecting with the differences also removes entries absent from both trees.
        own.intersection_update(os.fsdecode(p) for p in differences.split(b'\0') if p)
        if not own:
            break
    return sorted(own)


def journeys(root, paths, base):
    """Check writer/source mixtures, overlays and retirements (tools/pre-pr/design.md, 4, check 8)."""
    paths = sorted(paths)
    retired, walks_deleted = [], []
    for path in paths:
        parent, _, name = path.rpartition('/')
        prefix, _, directory = parent.rpartition('/')
        if name != 'walk' or not directory or prefix not in JOURNEY_ROOTS:
            continue
        journey = root / parent
        entries = list(journey.iterdir()) if not journey.is_symlink() and journey.is_dir() else []
        if not entries:
            retired.append(parent + '/')
            continue
        files = {f'{parent}/{entry.name}' for entry in entries if entry.is_symlink() or not entry.is_dir()}
        if path not in files and any(map(written_journey_file, files)):
            walks_deleted.append(path if path.isprintable() else ascii(path))

    retired = tuple(retired)
    written, others = [], []
    for path in paths:
        names = written if path.startswith(retired) or written_journey_file(path) else others
        names.append(path if path.isprintable() else ascii(path))
    log = []
    if written and others:
        log = ['written files:', *written[:20]]
        if len(written) > 20:
            log.append(f'… and {len(written) - 20} more written files')
        log.append(f'other path: {others[0]}')
    for prefix in JOURNEY_ROOTS:
        overlay = root / prefix / 'overlay.css'
        if overlay.is_symlink() or (overlay.exists() and overlay.stat().st_size):
            log.append(f'{prefix}/overlay.css must be empty')
    for walk in walks_deleted:
        log.append(f"{walk} deleted while its pages stay: delete the journey's directory whole, or keep its walk")
    if not log:
        return []
    log.append("a journey's recording, pages and the files beside them are written on main by "
               f"the journeys' writer alone (AGENTS.md, 3): restore them with git checkout {base} -- PATH..., "
               'and compare pages by cargo run -p temper-client-walk -- print --out DIR in your own tree')
    return [failure('journeys', '\n'.join(log))]


OUTWARD_KEY = ('fabrig-boundary::repository', 'outward::no_file_names_the_lab')


def outward(root, env, paths=None):
    """A policy change or a known outward failure requires the repository-wide scan."""
    args = ['python3', '-I', '-B', 'tools/outward/outward.py']
    if paths is None:
        code, log = run(args, root, env)
    else:
        files = [os.fsencode(p) for p in paths if os.path.lexists(root / p)]
        try:
            result = subprocess.run([*args, '--paths0'], cwd=root, env=env, input=b'\0'.join(files),
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except OSError as error:
            return 127, [broken('outward', error)]
        log = result.stdout.decode(errors='replace')
        if log:
            print(log, end='', flush=True)
        code = result.returncode
    if code == 1:
        errors = [failure('test ' + ' '.join(OUTWARD_KEY), log, OUTWARD_KEY)]
    else:
        errors = command_errors('outward', code, log, name='check outward')
    return code, errors


LIBRARY_KINDS = {'lib', 'rlib', 'dylib', 'cdylib', 'staticlib', 'proc-macro'}
UNIT_TEST_MARKER = (r'^[[:blank:]]*#!?[[:blank:]]*\[[[:blank:]]*'
                    r'(test[[:blank:]]*\]|tokio[[:blank:]]*::[[:blank:]]*test[[:blank:]]*(\(|\])|'
                    r'cfg[[:blank:]]*\([[:blank:]]*test[[:blank:]]*\)[[:blank:]]*\])')

# A library whose unit tests can't have their own program yet, each with why (tools/pre-pr/design.md, 4.2).
HARNESS_KEPT_OFF = {
    'skein-playground-world': 'its suite compiles src/site/server.rs too (tests/suite/replay/site.rs), and the repository '
                              'step refuses a source shared by two test programs',
}


def harness(root, env, packages, paths=None):
    """Check library test programs with one Git search of their source (tools/pre-pr/design.md, 4.2)."""
    directories = package_directories(packages)
    selected = set(packages) if paths is None else set()
    if paths is not None:
        for path in paths:
            file = root / path
            name = owner(file, directories)
            if name is None:
                continue
            manifest = Path(packages[name]['manifest_path'])
            if file == manifest or file.is_relative_to(manifest.parent / 'src'):
                selected.add(name)

    libraries, separate_sources = {}, set()
    specs = [':(top,glob)**/src/**/*.rs'] if paths is None else []
    for name in sorted(selected):
        package = packages[name]
        library = next((target for target in package['targets'] if LIBRARY_KINDS.intersection(target['kind'])), None)
        if library is None:
            continue
        libraries[name] = library['test']
        src = Path(package['manifest_path']).parent / 'src'
        lib_root = Path(library['src_path'])
        if paths is not None:
            specs.append(f':(top,glob){glob.escape(src.relative_to(root).as_posix())}/**/*.rs')
        if not lib_root.is_relative_to(src):
            specs.append(f':(top,literal){lib_root.relative_to(root)}')
        separate_sources.update(Path(target['src_path']) for target in package['targets'] if target is not library)
    if not libraries:
        return 0, []

    # Rust's marker tokens are ASCII, so Git can match them byte by byte.
    try:
        result = git(['grep', '-l', '-z', '-I', '-E', '-e', UNIT_TEST_MARKER, '--', *specs],
                     root, dict(env, LC_ALL='C'))
    except OSError as error:
        return 2, [broken('harness', error)]
    if result.returncode not in (0, 1):
        detail = result.stderr.decode(errors='replace').strip() or f'git grep: exit {result.returncode}'
        return 2, [broken('harness', detail)]
    with_tests = set()
    for path in result.stdout.split(b'\0'):
        if not path:
            continue
        file = root / os.fsdecode(path)
        name = owner(file, directories)
        if name in libraries and file not in separate_sources:
            directory = Path(packages[name]['manifest_path']).parent
            if not file.is_relative_to(directory / 'src/bin'):
                with_tests.add(name)

    errors = []
    for name, enabled in libraries.items():
        if enabled and name not in with_tests:
            detail = f'{name} builds a unit-test program with no tests: add test = false to its [lib]'
        elif not enabled and name in with_tests and name not in HARNESS_KEPT_OFF:
            detail = f"{name}'s unit tests never run: its [lib] says test = false"
        else:
            continue
        print(f'pre-pr: harness: {detail}', flush=True)
        errors.append(failure(detail, detail))
    return int(bool(errors)), errors


def format_check(args, root, env, label):
    """Stream the formatter diff and keep its first source location in the verdict."""
    location = ''
    def consume(line, log):
        nonlocal location
        line = line.replace(os.fsencode(root) + b'/', b'')
        log.add(line)
        sys.stdout.buffer.write(line)
        if not location and line.startswith(b'Diff in '):
            location = line[len(b'Diff in '):].decode(errors='replace').rstrip('\r\n:')
    code, log = run(args, root, env, output=consume)
    errors = command_errors('format', code, log, detail=f'{label}: {log}')
    if location and code:
        red = failure('format', f'{location}: run cargo fmt --all')
        return [red, *errors] if code < 0 else [red]
    return errors


def format_workspace(root, env):
    return format_check(['cargo', 'fmt', '--all', '--', '--check'], root, env, 'cargo fmt --all -- --check')


# A change to one of these, or to the root manifest, can move any file's formatting.
FORMAT_WIDE = {'rustfmt.toml', '.rustfmt.toml', 'rust-toolchain', 'rust-toolchain.toml'}


def format_wide(paths):
    return 'Cargo.toml' in paths or any(Path(p).name in FORMAT_WIDE for p in paths)


def format_changes(root, paths, env, workspace):
    """Check the formatting of the packages owning the changed Rust files, as the gate's format does."""
    if format_wide(paths):
        return format_workspace(root, env)
    rust = [p for p in paths if p.endswith('.rs') or Path(p).name == 'Cargo.toml']
    if not rust:
        return []
    directories = package_directories(members(workspace()))
    owners = sorted({name for p in rust if (name := owner(root / p, directories)) is not None})
    if not owners:
        return []
    print(f'pre-pr: formatting {len(owners)} changed packages', flush=True)
    return format_check(['cargo', 'fmt', *package_args(owners), '--', '--check'], root, env,
                        'cargo fmt -- --check')


def failure(name, log=None, key=None):
    return {'name': name, 'log': tail(log) if log is not None else '', 'key': key, 'inherited': False}


def compiler_failures(label, errors, log):
    """Each located error gives a name; only the first carries the build log and hold line (section 6)."""
    found = []
    for code, message, place in errors:
        prefix = f'rustc {code}' if code else 'rustc'
        reason = f'{prefix} {place}: {message}'
        name = named(label, reason)
        if found:
            found.append(failure(name))
        else:
            found.append(dict(failure(name, log), diagnostic=stderr_line(reason)))
    return found


def broken(what, error, log=None):
    return dict(failure(f'check {what}', str(error) if log is None else log), broke=first_line(error))


def command_break(what, code, log):
    first = first_line(log)
    if code < 0:
        detail = f'{what}: killed by signal {-code}'
    elif code == 127 and first:
        return broken(what, first, log)
    else:
        detail = f'{what}: exit {code}'
    return broken(what, detail + (f': {first}' if first else ''), f'{detail}\n{log}')


def command_errors(what, code, log, *, name=None, detail=None):
    if not code:
        return []
    if code < 0 or code == 127:
        return [command_break(what, code, log)]
    return [failure(name or what, log if detail is None else detail)]


def package_args(packages):
    return [arg for name in packages for arg in ('-p', name)]


def test_binaries(data, root):
    """Validate focused-test prerequisites before the checks (tools/tiers/design.md, 2.1)."""
    path = 'tools/tiers/packages.toml'
    def refusal(detail):
        return CheckFindings([failure('test-binaries inventory', f'{path}: {detail}')])

    with (root / path).open('rb') as source:
        try:
            inventory = tomllib.load(source).get('test-binaries', {})
        except ValueError as error:
            raise refusal(error) from error
    if not isinstance(inventory, dict):
        raise refusal('test-binaries needs a table')
    workspace = members(data)
    for name, binaries in inventory.items():
        if name not in workspace:
            raise refusal(f'test-binaries key {name} is not a workspace package')
        valid = isinstance(binaries, list)
        if valid:
            valid = all(isinstance(binary, dict) and set(binary) == {'package', 'bin'}
                        and all(isinstance(value, str) and re.fullmatch(r'[A-Za-z0-9_-]+', value)
                                for value in binary.values()) for binary in binaries)
        if valid:
            keys = [(binary['package'], binary['bin']) for binary in binaries]
            valid = (keys == sorted(set(keys))
                     and len({binary['bin'] for binary in binaries}) == len(binaries))
        if not valid:
            raise refusal(f'invalid list for {name} (need sorted, unique package/bin records and distinct binary names)')
    return inventory


def listing_failed_to_build(code, log):
    return code == 2 and log.rstrip('\r\n').rsplit('\n', 1)[-1] == 'one-process: nextest listing exited with 101'


def close_test_errors(directory, what, code, log):
    """Take only one-process's test verdicts as candidate failures (section 6)."""
    if code not in (0, 100):
        return [command_break(what, code, log)]
    errors = []
    try:
        tests = json.loads((directory / 'results.json').read_bytes())['tests']
        if not isinstance(tests, list):
            raise ValueError('tests must be a list')
        for test in tests:
            if test['outcome'] not in ('failed', 'crashed'):
                continue
            binary, case, output = test['binary_id'], test['test_name'], test.get('output') or ''
            if not all(isinstance(value, str) for value in (binary, case, output)) or not binary or not case:
                raise ValueError('failed test must have a binary id and a case name, with text output if present')
            errors.append(dict(failure(f'test {binary} {case}', output or log, (binary, case)),
                               diagnostic=test_diagnostic(case, output)))
    except (OSError, ValueError, KeyError, TypeError) as error:
        errors.append(broken(what, f'results.json: {error}'))
    if code == 100 and not errors:
        errors.append(broken(what, 'one-process: exit 100 without a failed or crashed test'))
    return errors


def wait_for_reds(reds, marker):
    """The worker publishes watch before reds, which signals the pair is ready."""
    if reds.is_file():
        return
    with marker.open('rb') as source:
        match = re.fullmatch(rb'temper-reds-wait 1 ([0-9]{1,6})\n', source.read(32))
    if not match or not 1 <= (ms := int(match[1])) <= 600000:
        return
    deadline = time.monotonic() + ms / 1000
    while not reds.is_file():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        time.sleep(min(0.05, remaining))


def check_keys(path, name, bound):
    """Read reporting keys whole, without selecting additional tests."""
    try:
        with path.open('rb') as source:
            content = source.read(bound + 1)
            if len(content) > bound:
                size = os.fstat(source.fileno()).st_size
                print(f'pre-pr: {name}: none (temper/{name} oversized: {size} bytes)', flush=True)
                return set()
    except FileNotFoundError:
        return set()
    lines = content.split(b'\n')
    if lines[-1] == b'':
        lines.pop()
    entries = set()
    malformed = 1 if not lines or lines[0] != f'temper-{name} 1'.encode('ascii') else None
    if malformed is None:
        for number, raw in enumerate(lines[1:], 2):
            try:
                line = raw.decode('utf-8')
            except UnicodeDecodeError:
                malformed = number
                break
            test = re.fullmatch(r'- test (\S+) (.+)', line)
            lint = re.fullmatch(r'- lint (\S+) (\S+) (.+)', line)
            if not (test or lint) or line[-1].isspace():
                malformed = number
                break
            entries.add(('test', *test.groups()) if test else ('lint', *lint.groups()))
    if malformed is not None:
        print(f'pre-pr: {name}: none (temper/{name} malformed at line {malformed})', flush=True)
        return set()
    print(f'pre-pr: {name}: {len(entries)} entries (temper/{name})', flush=True)
    return entries


def check_results(path, tree_id, base_id, verdict, keys, outcomes, errors):
    """Report observed reds and watched keys atomically (section 6; forge/reds.md, 5.5)."""
    lines = ['temper-check 1', f'check {tree_id} {base_id or "-"} {verdict}']
    failed_tests = {e['key'] for e in errors if e['name'].startswith('test ')}
    for entry in sorted(keys, key=' '.join):
        if entry[0] != 'test':
            continue
        key = entry[1:]
        outcome = outcomes.get(key, {}).get('outcome')
        if outcome == 'passed':
            lines.append('passed ' + ' '.join(entry))
        elif outcome in ('failed', 'crashed') and key in failed_tests:
            lines.append('failed ' + ' '.join(entry))
    replace_file(path, ('\n'.join(lines) + '\n').encode('utf-8'))


def settled(error):
    return error['inherited']


def failure_class(error):
    return 'broke' if 'broke' in error else 'inherited' if error['inherited'] else 'new'


def failure_groups(errors):
    """The summary's class order; the receipts retain an empty flake class."""
    groups = {kind: [] for kind in ('new', 'flake', 'inherited', 'broke')}
    for error in errors:
        groups[failure_class(error)].append(error)
    return groups


def outcome(groups):
    if groups['new']:
        return 'refused'
    return 'broke' if groups['broke'] else 'passed'


def counts_by_class(groups):
    return {kind: len(group) for kind, group in groups.items()}


def replace_file(path, data):
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
            temporary = Path(out.name)
            out.write(data)
        os.replace(temporary, path)
    except BaseException:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
        raise


def failure_file(tree_id, base_id, verdict, cached, groups, root, scope, commits, head, *, errors):
    """Keep every structured failure atomically, before the summary (sections 6–7)."""
    close = scope == 'close'
    relative = ('target/temper/goal-close-pre-pr.json' if close else
                'target/temper/pre-pr-light-failures.json')
    path = root / relative
    try:
        entries = []
        ordered = ((failure_class(error), error) for error in errors) if close else (
            (kind, error) for kind, group in groups.items() for error in group)
        for kind, error in ordered:
            key = error['key']
            structured = None
            if key and error['name'].startswith('test '):
                structured = dict(zip(('kind', 'binary', 'test'), ('test', *key)))
            elif key and len(key) == 4 and error['name'].startswith('old-forms '):
                structured = dict(zip(('kind', 'tree', 'form', 'count', 'baseline'), ('old-forms', *key)))
            entry = {'class': kind, 'name': error['name'], 'key': structured}
            if kind == 'broke':
                entry['detail'] = error['broke']
            elif error['name'] in ('format', 'budgets'):
                entry['detail'] = error['log'].strip()
            if error.get('figures'):
                entry['figures'] = error['figures']
            entries.append(entry)
        header = {'form': 'goal-close-pre-pr 1' if close else 'pre-pr-light-failures 1',
                  'tree': tree_id, 'base': base_id,
                  'cached': cached, 'verdict': verdict,
                  'counts': counts_by_class(groups)}
        header['comparison'] = 'tree-only' if base_id is None else 'changes'
        if close:
            header.update(scope='close', goal_head=head, destination=None,
                          requested_destination=commits[0] if commits else None)
        else:
            header['scope'] = 'light'
        text = json.dumps(header, ensure_ascii=False)[:-1] + ', "failures": [\n'
        text += ',\n'.join(json.dumps(entry, ensure_ascii=False) for entry in entries) + '\n]}\n'
        path.parent.mkdir(parents=True, exist_ok=True)
        replace_file(path, text.encode('utf-8', errors='backslashreplace'))
        return f'every key in {relative}'
    except (OSError, ValueError) as error:
        return f'not written to {relative}: {error_line(error)}'


def timed(name, action, pending=None):
    print(f'pre-pr: {name} …', flush=True)
    start = time.monotonic()
    result = action()
    if isinstance(result, tuple):
        failed = result[0] != 0
    else:
        failed = bool(result)
    seconds = time.monotonic() - start
    if failed and pending is not None:
        pending[name] = (seconds, result[1] if isinstance(result, tuple) else result)
    else:
        status = 'failed' if failed else 'passed'
        if isinstance(result, tuple) and result[1] and isinstance(result[1], list):
            if all(settled(error) for error in result[1]):
                status = 'inherited'
        print(f'pre-pr: {name}: {status}, {seconds:.3f} s', flush=True)
    return result


def summary(base_id, tests, groups, verdict, failures_tail, scope, base_name):
    """Keep the first failure whole and count what the host's tail cannot hold."""
    # The whole base id: a red's base is read from this line (forge/reds.md).
    compared = 'current tree' if base_id is None else f'base {base_id}, {base_name}'
    header = f'pre-pr: {verdict} ({scope}, {compared})\n'
    counts = counts_by_class(groups)
    header += (f'failures: {counts["new"]} new, {counts["flake"]} flakes, '
               f'{counts["inherited"]} inherited, {counts["broke"]} broke; {failures_tail}\n')
    sets = f'lints: \ntests: {" ".join(tests)}\n'
    new, _, inherited_errors, broke = groups.values()
    entries = [e['name'] + '\n' + e['log'] for e in new]
    entries += ['inherited: ' + e['name'] +
                (' (red, temper/reds)' if e['name'].startswith('test ') else '') + '\n'
                for e in inherited_errors]
    entries += ['broke: ' + e['name'] + '\n' + e['log'] for e in broke]
    # Keep the verdict and file pointer whole, cutting only the sets.
    room = max(0, 4096 - len(header.encode()) - 1)
    header += sets.encode()[:room].decode('utf-8', errors='ignore') + '\n'
    diagnostic = next((e['diagnostic'] for e in new if e.get('diagnostic')), '') if scope == 'close' else ''
    output = header
    for index, entry in enumerate(entries):
        entry = entry.encode('utf-8', errors='backslashreplace').decode('utf-8')
        remaining = len(entries) - index
        marker = f'[… {remaining} more failures]\n'
        if len((output + entry).encode()) + len((marker + diagnostic).encode()) > 8192:
            output += marker
            break
        output += entry
    print(output + diagnostic, end='', flush=True)
    if verdict == 'broke':
        print_broke(broke[0]['broke'])
    elif verdict == 'refused' and scope == 'close':
        # The close job's hold keeps only the last 128 bytes of the check's stderr: name the first failure there.
        first = new[0]
        # A failed case, a compiler error or a panic says most; else the log's first line, not its cut marker.
        texts = [text.strip() for text in first['log'].splitlines() if text.strip() and not text.startswith('[… ')]
        telling = [text for text in texts if text.startswith(('FAIL', 'error', 'thread ')) or 'panicked' in text]
        line = diagnostic.strip() or first['name'] + ': ' + (telling or texts or [''])[0]
        print(stderr_line(line), end='', file=sys.stderr, flush=True)


def typed_close(scope, env):
    return scope == 'close' and env.get('TEMPER_CLOSE_REFUSAL') == '3'


def close_result_bound(env):
    value = env.get('TEMPER_CLOSE_RESULT_BYTES', '')
    if not (value.isascii() and value.isdecimal()):
        return 512
    digits = value.lstrip('0')
    if len(digits) > len(str(sys.maxsize)):
        # No result that fits in memory can reach this bound.
        return sys.maxsize
    return max(512, int(digits or '0'))


def refusal_bytes(head, tree, base, counts, failures, bound):
    """Bound the close result in whole names (temper/docs/design/protocol/tooling.md, 4.2)."""
    refused = dict(head=head, tree=tree, base=base, counts=counts, failures=failures)

    def encode():
        return (json.dumps({'refused': refused}, ensure_ascii=True, separators=(',', ':')) + '\n').encode('ascii')

    full = encode()
    if len(full) <= bound:
        return full
    refused['failures'] = []
    for index, name in enumerate(failures):
        refused['failures'].append(name)
        remaining = len(failures) - index - 1
        if remaining:
            refused['more'] = remaining
        else:
            refused.pop('more', None)
        if len(encode()) > bound:
            refused['failures'].pop()
            refused['more'] = remaining + 1
            break
    return encode()


def finish(tree_id, base_id, errors, root, env, scope, commits, heads, tests=(), base_name=None,
           *, counts_ref=None, outdated=None):
    groups = failure_groups(errors)
    verdict = outcome(groups)
    head = heads[0] if heads else None
    location = failure_file(tree_id, base_id, verdict, False, groups, root, scope, commits, head, errors=errors)
    summary(base_id, tests, groups, verdict, location, scope, base_name)
    if verdict == 'passed':
        return 0
    finding = outdated if scope == 'close' and env.get('TEMPER_CLOSE_OUTDATED') == '3' and verdict == 'broke' else None
    if finding is None:
        if not typed_close(scope, env):
            return 1
        if verdict == 'broke':
            return 2
    try:
        job = env.get('TEMPER_JOB')
        if not job:
            raise ValueError('TEMPER_JOB is missing')
        if finding is not None:
            if not head or not re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', head):
                raise ValueError('the close did not identify its head')
            data = json.dumps({'outdated': {'head': head, 'why': finding}}, ensure_ascii=True, separators=(',', ':'))
            data = (data + '\n').encode('ascii')
        else:
            if not head or not tree_id:
                raise ValueError('the close did not identify its head and tree')
            names = [error['name'] for error in groups['new']]
            data = refusal_bytes(head, tree_id, base_id, counts_ref, names, close_result_bound(env))
        replace_file(Path(job) / 'result.json', data)
    except (OSError, ValueError) as error:
        kind = 'outdated finding' if finding is not None else 'refusal'
        print_broke(f'cannot write close {kind}: {error}')
        return 2
    return 3


def close_test_profile(root, env, plan, packages, groups, omitted, args):
    """After a listing fails, retry only if removing packages shrinks the selection (section 4.1)."""
    runner, _, directory, profile = args[:4]
    directory = Path(directory)
    label = 'focused tests' if profile == 'default' else 'fuzzy tests'
    selected = {name for targets, names in groups.items() if targets for name in names} - omitted
    left_out, findings = set(), []
    build_log, build_errors, first_diagnostic = Tail(), {}, None
    attempt = 0
    while args:
        print(f"pre-pr: {label}: {shlex.join(args)}", flush=True)
        start = time.monotonic()
        diagnostic = RustcDiagnostic()
        rc, log = run(args, root, env, output=diagnostic.consume, stdout=True)
        build_failed = listing_failed_to_build(rc, log)
        if not build_failed:
            findings = close_test_errors(Path(args[2]), label, rc, log)
        status = 'broke' if rc == 0 and findings else f'exit {rc}'
        print(f'pre-pr: {label}: {status}, {time.monotonic() - start:.3f} s', flush=True)
        if not build_failed:
            break

        build_log.add(log.encode())
        build_errors.update(diagnostic.errors)
        if first_diagnostic is None:
            first_diagnostic = diagnostic.first_coded or diagnostic.first_error or stderr_line(log)
        failed = diagnostic.failed_packages
        if not failed or failed - packages.keys():
            break
        dropped = selected & plan['dependent_packages'](packages, failed)
        if not dropped:
            break
        left_out.update(dropped)
        selected.difference_update(dropped)
        attempt += 1
        args = plan['rust_test_command'](groups, directory.with_name(f'{directory.name}-{attempt}'), profile,
                                         runner, omitted | left_out)

    if first_diagnostic is not None:
        if left_out:
            line = f"left out, unbuilt: {', '.join(sorted(left_out))}\n"
            print(line, end='', flush=True)
            build_log.add(line.encode())
        name = 'build' if profile == 'default' else 'build fuzzy'
        log = build_log.text()
        failures = compiler_failures(name, build_errors, log)
        findings[:0] = failures or [dict(failure(name, log), diagnostic=first_diagnostic)]
    return findings, left_out


def workspace_checks(root, paths, tree_id, env, errors, outcomes, reds=(), *, completed_goal=False, counts_source=None,
                     base_id=None, published=UNSELECTED_COUNTS):
    @cache
    def workspace():
        return metadata(root, env)

    start = time.monotonic()
    errors += format_changes(root, paths, env, workspace)
    if errors and not completed_goal:
        return []
    suites, groups, prerequisites = [], {}, {}
    plan = planner() if completed_goal else None
    if completed_goal:
        # Prose reaches tests only where the gate declares a reader of it.
        declarations = read_by_tests(root)
        globs = test_input_globs(root, declarations)
        package_paths = [p for p in paths if not documentation(p)
                         or any(fnmatch.fnmatchcase(p, pattern) for pattern in globs)]
        if package_paths:
            data = workspace()
            packages = members(data)
            layers = {}
            if packages:
                with (root / 'tools/tiers/layers.toml').open('rb') as file:
                    layers = tomllib.load(file)
            inputs = code_inputs(package_paths, data, root, globs=globs)
            repository, git_env = counts_source if counts_source is not None else (root, env)
            effects = workspace_effects(root, inputs, packages, repository, git_env, base_id)
            try:
                groups = plan['package_plan'](root, inputs, packages, layers, declarations, **effects)
            except plan['InvalidPathReader'] as error:
                line, binary = error.args
                detail = f'pre-pr: {READ_BY_TESTS}:{line}: {binary} names no test binary'
                raise CheckFindings([failure('path readers', detail)]) from error
            suites = sorted(name for targets, names in groups.items() if targets for name in names)
            if packages:
                prerequisites = test_binaries(data, root)
    print(f'pre-pr: selection: {len(paths)} paths, {len(suites)} test packages, '
          f'{time.monotonic() - start:.3f} s', flush=True)

    def command(label, args, *, build=False, what=None):
        print(f"pre-pr: {label}: {shlex.join(args)}", flush=True)
        start = time.monotonic()
        diagnostic = RustcDiagnostic() if build else FirstFailure()
        rc, log = run(args, root, env, output=diagnostic.consume, stdout=True)
        # A failure's name says what failed, since a typed refusal carries names alone (section 6).
        found = command_errors(label, rc, log, name=named(what or label, diagnostic.reason(log)) if rc and not build else None)
        if rc and not build and 'broke' not in found[0]:
            found[0]['diagnostic'] = stderr_line(found[0]['name'])  # the close hold's line: the name, not again its log
        if rc and build:
            reports = compiler_failures(label, diagnostic.errors, log)
            if not reports and (reason := diagnostic.first_coded):
                reports = [dict(failure(named(label, reason.strip()), log), diagnostic=reason)]
            if reports:
                found = reports + (found if 'broke' in found[0] else [])
        errors.extend(found)
        print(f'pre-pr: {label}: exit {rc}, {time.monotonic() - start:.3f} s', flush=True)
        return bool(found)

    for name in ('skein', 'smith', 'jig', 'temper', 'hearth'):
        if any((p.startswith(name + '/') and not documentation(p)) or p.startswith('tools/old_forms/') for p in paths):
            errors += timed('old-forms ' + name, lambda: baselines(name, root, env))[1]
    python_suites = set()
    for path in paths:
        file = Path(path)
        if path in HOOK_INPUTS or (path.startswith('tools/pre-pr/') and file.suffix == '.py'):
            python_suites.add('tools/pre-pr/test_pre_pr.py')
        elif completed_goal and file.suffix == '.py':
            suite = file if file.name.startswith('test_') else file.with_name('test_' + file.name)
            if (root / suite).is_file():
                python_suites.add(str(suite))
    for suite in sorted(python_suites):
        command('Python tests', ['python3', '-I', '-B', suite], what=f'Python tests {suite}')
    # Any change may delete or rename a file that a map or a contract cites (tools/citations/README.md).
    if paths:
        errors += timed('citations', lambda: citations(tree_id, root, env))[1]
    if paths:
        key = OUTWARD_KEY
        full_scan = ('test', *key) in reds or any(p.startswith('tools/outward/') for p in paths)
        rc, found = timed('outward', lambda: outward(root, env, None if full_scan else paths))
        errors += found
        if full_scan and rc in (0, 1):
            outcomes[key] = {'outcome': 'passed' if rc == 0 else 'failed'}
        harness_full = full_scan or format_wide(paths)
        if harness_full or any(Path(p).name == 'Cargo.toml' or 'src' in Path(p).parts[:-1] for p in paths):
            harness_packages = members(workspace())
            errors += timed('harness', lambda: harness(root, env, harness_packages, None if harness_full else paths))[1]
    if any(p in paths for p in ('tools/tiers/cpu.py', 'tools/tiers/budgets.toml', 'tools/tiers/layers.toml')):
        errors += timed('budgets', lambda: budget_table(root))
    if groups:
        scratch = nullcontext()
        if suites:
            target = Path(data['target_directory'])
            target.mkdir(parents=True, exist_ok=True)
            scratch = tempfile.TemporaryDirectory(prefix='pre-pr-close-', dir=target)
        with scratch as directory:
            runs, omitted = {}, set()
            runner = str(TIERS / 'one-process')
            for args in plan['rust_commands'](groups, prerequisites, Path(directory) if suites else None, runner):
                if args[0] != runner:
                    if command('build check', args, build=True) and args[1] == 'build':
                        helper = {'package': args[args.index('-p') + 1], 'bin': args[args.index('--bin') + 1]}
                        omitted.update(name for name in suites if helper in prerequisites.get(name, []))
                    continue
                out, profile = Path(args[2]), args[3]
                if omitted:
                    args = plan['rust_test_command'](groups, out, profile, runner, omitted)
                if args:
                    found, left_out = close_test_profile(root, env, plan, packages, groups, omitted, args)
                    errors.extend(found)
                    omitted.update(left_out)
                    runs[profile] = [out]
            if runs and not errors and not omitted:
                repository, git_env = counts_source if counts_source is not None else (root, env)
                errors += close_budgets(root, repository, git_env, runs, published)
    return suites


HOOKS = {'.temper/hooks/deliver', '.temper/hooks/finish', '.temper/hooks/close', '.temper/hooks/warm'}
HOOK_CONFIG = '.temper/hooks/config.toml'
HOOK_INPUTS = HOOKS | {HOOK_CONFIG}


def with_rust_tools(env):
    """Find the worker's Rust tools where the caller's PATH lacks them, as a close job's does."""
    if shutil.which('cargo', path=env.get('PATH', os.defpath)):
        return
    home = Path(pwd.getpwuid(os.getuid()).pw_dir)
    tools = home / '.cargo' / 'bin'
    if (tools / 'cargo').exists():
        env['PATH'] = str(tools) + os.pathsep + env.get('PATH', os.defpath)
        # rustup and Cargo's configuration, registry and build cache live in that home too.
        env.setdefault('CARGO_HOME', str(home / '.cargo'))
        env.setdefault('RUSTUP_HOME', str(home / '.rustup'))


def check(scope, commits):
    root = Path.cwd()
    source_env = dict(os.environ, GIT_ALLOW_PROTOCOL='', GIT_NO_LAZY_FETCH='1', GIT_NO_REPLACE_OBJECTS='1')
    env = {k: v for k, v in source_env.items() if not k.startswith('GIT_')}
    env.update(CARGO_NET_OFFLINE='true', GIT_NO_LAZY_FETCH='1', GIT_NO_REPLACE_OBJECTS='1')
    env.setdefault('TEMPER_INTERNAL_BUNDLE', 'none')
    env.setdefault('CARGO_TARGET_DIR', str(root / 'target'))
    if scope == 'close':
        env.setdefault('CARGO_INCREMENTAL', '0')
    env.pop('TIERS_LEDGER', None)
    errors, outcomes, tests = [], {}, []
    tree_id = base_id = base_name = head = counts_ref = outdated = None
    has_git = False

    def current_head():
        if not has_git:
            return None
        result = git(['rev-parse', '--verify', '--quiet', 'HEAD'], root, source_env)
        return result.stdout.decode().strip() if result.returncode == 0 else None

    try:
        if any(not re.fullmatch(r'(?:[0-9a-f]{40}|[0-9a-f]{64})', commit) for commit in commits):
            raise ValueError('expected full hexadecimal commit IDs')
        with_rust_tools(env)
        has_git = (root / '.git').exists()
        head = current_head()
        with tempfile.TemporaryDirectory(prefix='pre-pr-tree-') as directory:
            work = Path(directory) / 'current'
            fmt = checked_git(['rev-parse', '--show-object-format'], root, source_env).decode().strip() if has_git else 'sha1'
            checked_git(['init', '-q', '--object-format=' + fmt, str(work)], root, env)
            tree_id = snapshot(root, work, env, source_env, work / '.git/index')
            checked_git(['checkout-index', '-a'], work, env)
            published = None
            if scope == 'close' and has_git:
                published, counts_ref = close_counts(root, source_env)
            base_id, base_name, no_base = scope_base(root, source_env, scope, has_git, published)
            if no_base:
                errors.append(broken('base', no_base))
                if published is not None:
                    outdated = published.get('outdated')
            else:
                paths = changed_paths(root, source_env, base_id)
                print(f'pre-pr: base {base_id}, {base_name}: {len(paths)} changed paths', flush=True)
                if scope == 'close' and published is None:
                    print("pre-pr: WARNING: budgets not judged at close: main's counts (refs/temper/counts) "
                          'are not in this checkout; the landing gate judges them', flush=True)

                # Close builds in the goal's checkout, warm with the worker's build cache.
                close = scope == 'close' and has_git
                checks_root = root if close else work
                if close and checked_git(['write-tree', '--missing-ok'], root, source_env).decode().strip() != tree_id:
                    raise ValueError('working tree differs from the staged close tree')
                try:
                    tests = workspace_checks(checks_root, paths, tree_id, env, errors, outcomes,
                                             completed_goal=scope == 'close', counts_source=(root, source_env),
                                             base_id=base_id, published=published)
                except CheckFindings as found:
                    errors.extend(found.errors)
                except Exception as error:
                    errors.append(broken('workspace checks', error))

                def check_journeys():
                    # At close only the whole-tree overlay rule applies.
                    own = ()
                    if scope == 'delivery':
                        own = journey_paths(root, source_env, work, env, tree_id, paths, base_id, head)
                    return journeys(checks_root, own, base_id)

                errors += timed('journeys', check_journeys)
                if close and checked_git(['write-tree', '--missing-ok'], root, source_env).decode().strip() != tree_id:
                    raise ValueError('staged close tree changed during checks')
                if tree_id != snapshot(root, work, env, source_env, Path(directory) / 'final-index') or head != current_head():
                    raise ValueError('the checkout changed during checks')
    except Exception as error:
        errors.append(broken('workspace checks', error))

    def report():
        if tree_id is None:
            # No snapshot to name in a receipt; leave the last completed check's file alone.
            print_broke(errors[0]['broke'])
            return 2 if typed_close(scope, env) else 1
        return finish(tree_id, base_id, errors, root, env, scope, commits, [head], tests,
                      base_name, counts_ref=counts_ref, outdated=outdated)

    if has_git and scope == 'delivery':
        results = None
        try:
            marker = git_path(root, source_env, 'temper/reds-wait')
            if marker.is_file():
                results = marker.with_name('check-results')
                verdict = outcome(failure_groups(errors))
                if verdict == 'broke':
                    results.unlink(missing_ok=True)
                else:
                    reds_path = marker.with_name('reds')
                    wait_for_reds(reds_path, marker)
                    reds = check_keys(reds_path, 'reds', 2097152)
                    watch = check_keys(marker.with_name('watch'), 'watch', 15 + 64 * (512 + 3))
                    status = report()
                    check_results(results, tree_id, base_id, verdict, reds | watch, outcomes, errors)
                    return status
        except Exception as error:
            errors.append(broken('check-results', error))
            if results is not None:
                try:
                    results.unlink(missing_ok=True)
                except OSError as error:
                    errors.append(broken('check-results cleanup', error))
    return report()


def main(args):
    if not args:
        return check('delivery', ())
    if args[0] == '--close' and len(args) in (1, 2):
        return check('close', args[1:])
    raise ValueError('expected no arguments or --close [DESTINATION]')


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except Exception as error:
        print_broke(error)
        scope = 'close' if sys.argv[1:2] == ['--close'] else None
        sys.exit(2 if typed_close(scope, os.environ) else 1)
