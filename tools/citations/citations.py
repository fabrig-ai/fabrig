#!/usr/bin/env python3
"""Citation checker: the paths that maps, contracts, unbuilt.md files and skein's foundation cite.

Usage, from the repository root:

    python3 -I -B tools/citations/citations.py --all [--head REV]

It reads, in the committed tree at REV (default HEAD): each tracked Markdown file whose first
line starts `Contract:`, each tracked `unbuilt.md`, the Markdown under skein/docs/foundation/,
and each README.md under the docs/design/ of a tree tools/citations/converted.txt lists. In
those it fails each linked or cited path that isn't tracked (in an unbuilt.md, links alone),
less what tools/citations/allow.txt excuses, and in the listed trees each map over its budget,
contracts skipped.
Exit 0 clean, 1 findings, 2 usage, a malformed list file or a git failure.
"""
import bisect
import collections
import fnmatch
import os
import re
import subprocess
import sys
import tempfile

TREES = ("temper", "smith", "skein", "jig", "hearth")
ALLOW = "tools/citations/allow.txt"
CONVERTED = "tools/citations/converted.txt"
FOUNDATION = "skein/docs/foundation/"
CONTRACT = "Contract:"
AREA_BUDGET = 8 * 1024  # an area's map (DESIGN.md)
TREE_BUDGET = 16 * 1024  # a tree's map
SKIPPED_DIRS = {".git", "target", "node_modules", ".claude"}

MD_TOKEN = re.compile(r"(?<![\w/.<>-])((?:(?:\.\./)+|\./|/)?[\w][\w.+-]*(?:/[\w.+-]+)*\.md)(?![\w/-])")
LINK = re.compile(r"\[([^\]]*)\]\(([^)\s]+)\)")
OWNER = re.compile(r"(?i)\b(temper|smith|skein|jig|hearth)['’]s(?:\s*\(*|(?:\s+[\w-]+){1,2}\s*)[`\[]*$")
# A citation of any other repository's document is refused: never resolved, since resolve()
# would find a same-named file here by suffix.
OUTSIDE = re.compile(
    r"(?i)\b(?!(?:the|a|an|this|that|its|their|each|every|no|one|our|whose|which|any|same)\b)"
    r"[\w-]+\s+repository['’]s\s*[`\[(]*$")
ITS = re.compile(r"\bits\s*[`\[]*$", re.IGNORECASE)


class Tree:
    """One commit's tracked paths, with its Markdown indexed by file name."""

    def __init__(self, tracked):
        self.tracked = tracked
        docs = sorted((rel for rel in tracked if rel.endswith(".md")
                       and not SKIPPED_DIRS.intersection(rel.split("/")[:-1])), key=document_order)
        self.named = collections.defaultdict(list)
        for rel in docs:
            self.named[os.path.basename(rel)].append(rel)

    def exists(self, rel):
        rel = os.path.normpath(rel)
        if rel.startswith(".."):
            return None
        return rel if rel in self.tracked else None


def document_order(path):
    """Git archives' file-first directory walk, independent of filesystem insertion order."""
    parts = path.split("/")
    return tuple((1, part) for part in parts[:-1]) + ((0, parts[-1]),)


def tree_of(rel):
    first = rel.split("/", 1)[0]
    return first if first in TREES else None


def resolve(tree, src, token, owner):
    """(resolved relative path or None, how it resolved)."""
    tok = re.split(r"[?#]", token, maxsplit=1)[0]
    src_dir = os.path.dirname(src)
    home = tree_of(src)
    if tok.startswith("/"):
        return tree.exists(tok.lstrip("/")), "root"
    first = tok.split("/", 1)[0]
    if first in TREES or first in ("tools", "tests", ".config"):
        return tree.exists(tok) or tree.exists(os.path.join(src_dir, tok)), "root"
    if owner and owner != home:
        design = os.path.join(owner, "docs", "design")
        if tok.startswith(".."):
            sub = ""
            if home and src.startswith(f"{home}/docs/design/"):
                sub = os.path.dirname(src[len(f"{home}/docs/design/"):])
            cands = [os.path.join(design, sub, tok)]
        else:
            cands = [os.path.join(design, tok.lstrip("./"))]
        cands += [os.path.join(owner, "docs", tok), os.path.join(owner, tok)]
        for cand in cands:
            found = tree.exists(cand)
            if found:
                return found, "cross"
        return suffix(tree, tok, owner, "cross")
    found = tree.exists(os.path.join(src_dir, tok))
    if found:
        return found, "rel"
    if tok == "AGENTS.md":
        return "AGENTS.md", "root-agents"
    for base in ([f"{home}/docs/design", f"{home}/docs", home] if home else []) + [""]:
        found = tree.exists(os.path.join(base, tok))
        if found:
            return found, "loose"
    return suffix(tree, tok, home, "rel")


def suffix(tree, tok, home, how):
    """Match by path suffix among Markdown: docs/ in the same tree, then skein's foundation, then any."""
    t = tok
    while t.startswith(("../", "./")):
        t = t[3:] if t.startswith("../") else t[2:]
    # Either test implies d's last component is t's, so only those paths can match.
    hits = [d for d in tree.named.get(os.path.basename(t), []) if d == t or d.endswith("/" + t)]
    docs = [d for d in hits if "/docs/" in d or d.startswith("docs/")]
    same = [d for d in docs if home and d.startswith(home + "/")]
    for group in (same, [d for d in docs if d.startswith(FOUNDATION)], docs, hits):
        if group:
            return group[0], "suffix"
    return None, how + "-dead"


def logical_lines(lines):
    """(text, [(offset, line)]) for each run of wrapped prose, outside fenced code.

    Lines are one-based. A blank line, a list item, a heading or a table row ends a run.
    """
    buf, marks, fence = [], [], False

    def flush():
        if not buf:
            return None
        text, at = "", []
        for part, ln in zip(buf, marks):
            at.append((len(text), ln))
            text += part + " "
        return text, at

    for ln, line in enumerate(lines, 1):
        if line.lstrip().startswith("```"):
            fence = not fence
            out = flush()
            if out:
                yield out
            buf, marks = [], []
            continue
        if fence:
            continue
        if not line.strip() or re.match(r"^\s*(?:[-*+]|\d+\.)\s|^#|^\|", line):
            out = flush()
            if out:
                yield out
            buf, marks = [], []
            if not line.strip():
                continue
        buf.append(line.strip())
        marks.append(ln)
        if line.startswith(("|", "#")):
            out = flush()
            if out:
                yield out
            buf, marks = [], []
    out = flush()
    if out:
        yield out


def ends_with_its(text, end):
    """Whether ITS.search(text[:end]) matches, read over the end alone that a match can span."""
    run = end
    while run and (text[run - 1].isspace() or text[run - 1] in "`["):
        run -= 1
    return ITS.search(text[max(0, run - 4):end]) is not None


def broken_paths(tree, rel, text_all, links_only=False):
    """Each cited path in one file that resolves to no tracked file: (file, line, token, how, context).

    With links_only, as for an unbuilt.md, only Markdown links' targets are read, never a bare path.
    """
    out = []
    for text, marks in logical_lines(text_all.split("\n")):
        starts = [at for at, _ in marks]

        def line_of(offset):
            return marks[max(bisect.bisect_right(starts, offset) - 1, 0)][1]

        spans, blanked = [], []
        for m in LINK.finditer(text):
            target = m.group(2)
            if re.match(r"^[a-z]+:", target) or target.startswith("#"):
                continue  # a URL, or an anchor in this file
            tok = re.split(r"[?#]", target, maxsplit=1)[0]
            if tok:
                spans.append((m.start(), m.end(), tok))
            blanked.append(m.span())
        masked, kept = [], 0
        for a, b in blanked:
            masked += [text[kept:a], " " * (b - a)]
            kept = b
        masked = "".join(masked) + text[kept:]
        for m in () if links_only else MD_TOKEN.finditer(masked):
            if "://" not in text[max(0, m.start() - 10): m.start() + 1]:
                spans.append((m.start(), m.end(), m.group(1)))
        spans.sort(key=lambda span: span[0])
        explicit_owners = []
        for start, end, tok in spans:
            if "<" in tok or "*" in tok or tok.startswith("http"):
                continue
            if OUTSIDE.search(text[max(0, start - 50):start]):
                res, how = None, "outside"
            else:
                om = OWNER.search(text[max(0, start - 40):start])
                owner = om.group(1).lower() if om else None
                if owner:
                    explicit_owners.append((start, owner))
                elif ends_with_its(text, start):
                    sentence = text.rfind(". ", 0, start) + 2
                    owners = [o for st, o in explicit_owners if st >= sentence]
                    owner = owners[-1] if owners else None
                res, how = resolve(tree, rel, tok, owner)
            if res is None:
                out.append((rel, line_of(start), tok, how, text[max(0, start - 60): end + 60].strip()))
    return out


def converted_trees(root):
    """The trees converted.txt lists, one per line, `#` starting a comment."""
    try:
        with open(os.path.join(root, CONVERTED), encoding="utf-8") as fh:
            names = [line.split("#", 1)[0].strip() for line in fh]
    except FileNotFoundError:
        return set()
    names = [name for name in names if name]
    unknown = [name for name in names if name not in TREES]
    if unknown:
        raise ValueError(f"{CONVERTED}: not a tree: {', '.join(unknown)}")
    return set(names)


def first_line(root, rel):
    try:
        with open(os.path.join(root, rel), encoding="utf-8", errors="replace") as fh:
            return fh.readline()
    except OSError:
        return ""  # a link or a path the archive left out


def map_budget(rel, trees):
    """A listed tree's map's budget in bytes, or None for any other file."""
    parts = rel.split("/")
    if parts[0] not in trees or parts[1:3] != ["docs", "design"] or parts[-1] != "README.md":
        return None
    return TREE_BUDGET if len(parts) == 4 else AREA_BUDGET


def read_set(root, tracked, trees):
    """The files the check reads, each with whether it is a contract."""
    out = []
    for rel in sorted(tracked):
        if not rel.endswith(".md"):
            continue
        contract = first_line(root, rel).startswith(CONTRACT)
        if (contract or os.path.basename(rel) == "unbuilt.md" or rel.startswith(FOUNDATION)
                or map_budget(rel, trees) is not None):
            out.append((rel, contract))
    return out


def check(root, tracked):
    """(broken paths, maps over budget) in an extracted tree."""
    tree = Tree(tracked)
    trees = converted_trees(root)
    broken, big = [], []
    for rel, contract in read_set(root, tracked, trees):
        with open(os.path.join(root, rel), encoding="utf-8", errors="replace") as fh:
            links_only = os.path.basename(rel) == "unbuilt.md"
            broken.extend(broken_paths(tree, rel, fh.read(), links_only))
        budget = None if contract else map_budget(rel, trees)
        size = os.path.getsize(os.path.join(root, rel))
        if budget is not None and size > budget:
            big.append((rel, size, budget))
    return broken, big


def allowed(root):
    """allow.txt's (file glob, target) pairs; a target of * allows every target. Each line: FILE TARGET # reason."""
    pairs = set()
    try:
        with open(os.path.join(root, ALLOW), encoding="utf-8") as fh:
            for number, line in enumerate(fh, 1):
                if not line.strip() or line.lstrip().startswith("#"):
                    continue
                entry, hash_, reason = line.partition(" # ")
                parts = entry.split(None, 1)
                if not hash_ or not reason.strip() or len(parts) != 2:
                    raise ValueError(f"{ALLOW}:{number}: want `FILE TARGET # reason`")
                pairs.add((parts[0], parts[1].strip()))
    except FileNotFoundError:
        pass
    return pairs


def git(*args, text=True):
    return subprocess.run(("git", *args), check=True, capture_output=True, text=text).stdout


def extract(rev, into):
    """Extract a commit's Markdown and list files, and return all its tracked paths."""
    names = git("ls-tree", "-r", "--name-only", rev).splitlines()
    # git archive refuses a pathspec that matches nothing
    present = [":(glob)**/*.md"] if any(n.endswith(".md") for n in names) else []
    present += [name for name in (ALLOW, CONVERTED) if name in names]
    if present:
        archive = git("archive", "--format=tar", rev, "--", *present, text=False)
        subprocess.run(("tar", "-x", "-C", into), input=archive, check=True)
    return set(names)


def main(argv):
    head = "HEAD"
    all_mode = False
    it = iter(argv)
    for arg in it:
        if arg == "--all":
            all_mode = True
        elif arg == "--head":
            head = next(it, None)
            if head is None or head.startswith("--"):
                print(__doc__, file=sys.stderr)
                return 2
        else:
            print(__doc__, file=sys.stderr)
            return 2
    if not all_mode:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        with tempfile.TemporaryDirectory(prefix="citations-") as root:
            tracked = extract(head, root)
            allow = allowed(root)
            broken, big = check(root, tracked)
    except (subprocess.CalledProcessError, ValueError) as error:
        detail = getattr(error, "stderr", None) or error
        print(f"citations: {detail}", file=sys.stderr)
        return 2
    broken = [b for b in broken
              if not any(fnmatch.fnmatchcase(b[0], glob) and want in ("*", b[2]) for glob, want in allow)]
    for rel, ln, tok, how, ctx in sorted(broken, key=lambda b: (b[0], b[1])):
        print(f"{rel}:{ln}: path {tok} ({how}): {ctx}")
    for rel, size, budget in big:
        print(f"{rel}: size {size:,} bytes, over its {budget:,}-byte map budget: "
              "split the area along its concepts (DESIGN.md)")
    print(f"citations: {len(broken)} broken in {head}", file=sys.stderr)
    if broken:
        print(f"Fix each citation, or list a non-citation in {ALLOW} (FILE TARGET # reason).", file=sys.stderr)
    if big:
        print(f"citations: {len(big)} maps over their budget", file=sys.stderr)
    return 1 if broken or big else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
