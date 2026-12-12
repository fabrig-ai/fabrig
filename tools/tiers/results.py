#!/usr/bin/env python3
"""Merge per-suite JUnit outcomes into a tier's results (tools/tiers/results.md, 2–3)."""

import argparse
import os
from pathlib import Path
import stat
import sys
import tempfile
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape


# Higher outcomes win when a case id is listed more than once.
SKIPPED, PASSED, FAILED = range(3)
ATTRIBUTE_ESCAPES = {'"': '&quot;', '\t': '&#9;', '\n': '&#10;', '\r': '&#13;'}


def merge(root, results):
    for case in root.iter('testcase'):
        classname, name = case.get('classname'), case.get('name')
        if classname is None or name is None:
            continue
        children = {child.tag for child in case}
        if children & {'failure', 'error'}:
            outcome = FAILED
        elif 'skipped' in children:
            outcome = SKIPPED
        else:
            outcome = PASSED
        case_id = f'{classname}.{name}'.encode('utf-8')
        # If dots give equal ids different splits, break ties independently of input order.
        entry = (outcome, classname, name)
        if case_id not in results or entry > results[case_id]:
            results[case_id] = entry


def write_xml(out, results):
    out.write('<?xml version="1.0" encoding="UTF-8"?>\n'
              '<testsuites name="results">\n<testsuite name="results">\n')
    for case_id in sorted(results):
        outcome, classname, name = results[case_id]
        start = (f'<testcase classname="{escape(classname, ATTRIBUTE_ESCAPES)}" '
                 f'name="{escape(name, ATTRIBUTE_ESCAPES)}"')
        if outcome == FAILED:
            out.write(f'{start}><failure/></testcase>\n')
        elif outcome == SKIPPED:
            out.write(f'{start}><skipped/></testcase>\n')
        else:
            out.write(f'{start}/>\n')
    out.write('</testsuite>\n</testsuites>\n')


def publish(path, results):
    # Clear a stale report so a failed write cannot leave one to be uploaded.
    try:
        mode = path.lstat().st_mode
    except FileNotFoundError:
        pass
    else:
        if not (stat.S_ISREG(mode) or stat.S_ISLNK(mode)):
            raise OSError('not a regular file')
        path.unlink()

    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode='w', encoding='utf-8', newline='\n',
                                         dir=path.parent, delete=False) as out:
            temporary = Path(out.name)
            write_xml(out, results)
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', required=True, type=Path, metavar='FILE')
    parser.add_argument('inputs', nargs='+', type=Path, metavar='JUNIT')
    args = parser.parse_args(argv)

    results = {}
    status = 0
    for path in args.inputs:
        try:
            root = ET.parse(path).getroot()
        except (OSError, ET.ParseError, LookupError, ValueError) as error:
            print(f'{parser.prog}: {path}: {error}', file=sys.stderr)
            status = 1
        else:
            merge(root, results)
    try:
        publish(args.out, results)
    except OSError as error:
        print(f'{parser.prog}: {args.out}: {error}', file=sys.stderr)
        return 2
    return status


if __name__ == '__main__':
    sys.exit(main())
