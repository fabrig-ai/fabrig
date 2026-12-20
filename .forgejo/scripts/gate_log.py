"""Stream gate progress and publish a verdict with bounded compiler diagnostics, gaps, and rerun commands.

The summary reads the gate's closing list when there is one and lists each
distinct diagnostic once. When the gate counted, the summary puts every gap
in one "not listed" number. The wasm32 rerun command reads package names
from the gate's list, skipping blank lines and stripping comments.
"""
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from collections import deque
from pathlib import Path
from typing import NamedTuple

DIAGNOSTICS = Path("gate-diagnostics.log")
SUMMARY = Path("gate-result.txt")
STEPS = {"metadata": "Metadata", "clippy": "Clippy", "build": "Build", "default": "Focused tests",
         "fuzzy": "Fuzzy tests", "clippy-wasm32": "Wasm clippy", "docs": "Docs"}
STEP = re.compile(r"gate: ([\w-]+): (green|RED), exit -?\d+, ([\d.]+) s")
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
MAX_CASES = 5
REPORT_CHARS = 4_000
MAX_DIAGNOSTICS = 40
SUMMARY_BYTES = 5_000
BUILD_SUMMARY_BYTES = 2_400
BUILD_LINE_BYTES = 320
BUILD_CONTEXT_LINES = 10
HEADER = re.compile(r"(error|warning)(?:\[(.*?)\])?: (.*)")
LOCATION = re.compile(r" *--> *(\S.*):([0-9]+):([0-9]+)")
CARGO_FAILURE = re.compile(r"error: could not compile `([^`]+)`(?: \(([^)]+)\))?")
CLOSING_LIST = "each diagnostic once, without its source:"
DIAGNOSTIC_COUNTS = re.compile(r"diagnostics: ([0-9]+) errors?, ([0-9]+) warnings?")
ALL_DIAGNOSTICS = {
    "gate.clippy": "cargo clippy --keep-going --workspace --all-targets -- -D warnings",
    "gate.clippy-wasm32": "cargo clippy --keep-going --target wasm32-unknown-unknown "
                          r"$(sed -e 's/#.*//' -e 's/^[[:space:]]*\([^[:space:]][^[:space:]]*\).*/-p \1/p'"
                          " -n .config/gate/wasm32.txt) -- -D warnings",
}


class Diagnostic(NamedTuple):
    level: str
    code: str | None
    message: str
    location: tuple[str, str, str]

    def summary(self):
        file, line, _ = self.location
        label = f"{self.level}[{self.code}]" if self.code is not None else self.level
        return f"      {label} {file}:{line}: {short(self.message, 120)}"


def clean(text):
    return " ".join(ANSI.sub("", text).split())


def short(text, limit=220):
    text = clean(text)
    return text if len(text) <= limit else text[:limit - 1] + "…"


def duration(seconds):
    minutes, seconds = divmod(round(seconds), 60)
    return f"{minutes}m {seconds:02d}s" if minutes else f"{seconds}s"


def instruction_measurements(path):
    """Keep each failed layer and its recorded binary counts together."""
    rows = []
    measured_checks = set()
    in_layer = False
    with path.open(encoding="utf-8", errors="replace") as log:
        for raw in log:
            line = ANSI.sub("", raw).rstrip()
            if not line.startswith(" "):
                match = re.fullmatch(r"gate: (default|fuzzy): RED, (layer .+ instructions, .+)", line)
                in_layer = match is not None
                if match:
                    measured_checks.add(f"gate.{match[1]}")
                    rows.append(f"  gate.{match[1]}: {match[2]}")
            elif in_layer and re.fullmatch(r"  \S.*: \d+ instructions, .+|  \d+ more binaries", line):
                rows.append("  " + line)
    return rows, measured_checks


def closing_diagnostics(lines):
    """Read the closing list's header/location pairs and final count."""
    entries = []
    for line in lines:
        header = HEADER.fullmatch(line)
        if not header:
            break
        location = LOCATION.fullmatch(next(lines, ""))
        if not location:
            raise ValueError("malformed closing diagnostic location")
        entries.append(Diagnostic(*header.groups(), location.groups()))
    else:
        raise ValueError("missing closing diagnostic count")
    if re.fullmatch(r"… [0-9]+ more", line):
        line = next(lines, "")
    counted = DIAGNOSTIC_COUNTS.fullmatch(line)
    if not counted or any(lines):
        raise ValueError("malformed closing diagnostic list")
    return entries, counted.groups()


def merge_diagnostics(closing, rendered):
    """Give the list's labels and order precedence, and use full messages where available."""
    matched = set()
    renderings = [(item, clean(item.message)) for item in rendered]
    for entry in closing:
        message = clean(entry.message)
        prefix = message.removesuffix("…") if len(entry.message) >= 160 else None
        exact = abbreviated = None
        for item, full in renderings:
            if item.location != entry.location:
                continue
            if full == message:
                exact = exact or item
            elif prefix is not None and full.startswith(prefix):
                abbreviated = abbreviated or item
            else:
                continue
            matched.add(item)
        best = exact or abbreviated
        yield entry._replace(message=best.message) if best is not None else entry
    yield from (item for item in rendered if item not in matched)


def compile_diagnostics(text):
    """Read located Rust diagnostics and the case's notes in their display order."""
    text = text.replace("\r\n", "\n")
    rendered, packages = {}, {}
    closing = []
    totals = pending = None
    lines = iter(ANSI.sub("", text).split("\n"))
    for index, line in enumerate(lines):
        if line == CLOSING_LIST:
            closing, totals = closing_diagnostics(lines)
            break
        header = HEADER.fullmatch(line)
        if header:
            pending, deadline = header, index + 3
        elif line.startswith(("error[", "warning[")) and "]: " not in line:
            raise ValueError("malformed diagnostic header")
        elif pending and index <= deadline and line.lstrip(" ").startswith("-->"):
            location = LOCATION.fullmatch(line)
            if not location:
                raise ValueError("malformed diagnostic location")
            rendered[Diagnostic(*pending.groups(), location.groups())] = None
            pending = None
        cargo = CARGO_FAILURE.match(line)
        if cargo:
            package, target = cargo.groups()
            packages[f"{package} ({target})" if target else package] = None
        counted = DIAGNOSTIC_COUNTS.fullmatch(line)
        if counted:
            totals = counted.groups()

    distinct = dict.fromkeys(merge_diagnostics(closing, rendered))
    diagnostics = [item.summary() for item in distinct]
    notes = []
    if diagnostics and packages:
        notes.append("      " + short("did not compile: " + ", ".join(packages), 320))
    if diagnostics and totals is None and len(text) >= REPORT_CHARS:
        notes.append("      earlier diagnostics may be missing: "
                     f"the report keeps only a case's last {REPORT_CHARS} characters")
    counts = tuple(map(int, totals)) if totals is not None else None
    return diagnostics, notes, counts


def junit_failures(path, measured_checks):
    """Read each case's heading, compiler diagnostics and notes or its ordinary excerpt."""
    try:
        report = ET.parse(path)
    except (OSError, ET.ParseError):
        return []
    rows = []
    for case in report.iter("testcase"):
        for tag in ("failure", "error"):
            issue = case.find(tag)
            if issue is None:
                continue
            key = ".".join(filter(None, (case.get("classname"), case.get("name"))))
            reason = short(issue.get("message") or tag)
            label = "FAIL" if tag == "failure" else "ERROR"
            heading = f"{label}  {key} — {reason}"
            text = issue.text or ""
            try:
                diagnostics, notes, totals = compile_diagnostics(text)
            except Exception:
                # A diagnostic parse failure leaves the case's excerpt and the gate's verdict intact.
                diagnostics, notes, totals = [], [], None
            if not diagnostics:
                details = [short(line) for line in text.splitlines() if line.strip()]
                # Include the assertion and its values, or the first compiler error and source location.
                start = next((i for i, line in enumerate(details) if
                              re.search(r"panicked at|assertion|expected|^error(\[|:)|^fatal:", line, re.I)), None)
                excerpt = details[start:start + 4] if start is not None else details[-2:]
                if excerpt and not (key in measured_checks and reason.startswith("over budget:")):
                    notes.append("      " + short(" ".join(excerpt), 320))
            rerun = ALL_DIAGNOSTICS.get(key) if diagnostics else None
            rows.append((heading, diagnostics, notes, totals, rerun))
    return rows


def failure_lines(failures, limit):
    for heading, diagnostics, notes, totals, rerun in failures:
        yield heading
        shown = min(len(diagnostics), limit)
        yield from diagnostics[:shown]
        limit -= shown
        if totals is None and shown < len(diagnostics):
            yield f"      … {len(diagnostics) - shown} more"
        yield from notes
        if totals is not None:
            errors, warnings = totals
            missing = errors + warnings - shown
            if missing > 0:
                yield f"      {missing} not listed: the gate counted {errors} errors, {warnings} warnings"
        if rerun:
            yield f"      all of them: {rerun}"


def bounded_summary(before, failures, after):
    limit = min(MAX_DIAGNOSTICS, sum(len(diagnostics) for _, diagnostics, _, _, _ in failures))
    while True:
        text = "\n".join([*before, *failure_lines(failures, limit), *after]) + "\n"
        # Only diagnostic lines yield to the byte bound, last first.
        if not limit or len(text.encode("utf-8")) < SUMMARY_BYTES:
            return text
        limit -= 1


def build_error_lines(log):
    """Find Cargo and rustc errors before the log tail, or use the tail if none are rendered."""
    tail = deque(maxlen=5)
    found_error = False
    context = 0
    for raw in log:
        line = ANSI.sub("", raw).rstrip()
        if not line:
            continue
        header = HEADER.fullmatch(line)
        if header and header[1] == "error":
            context = BUILD_CONTEXT_LINES + 1
            found_error = True
        elif line != "Caused by:" and not line[0].isspace():
            context = 0
        if context:
            yield line
            context -= 1
        if not found_error:
            tail.append(line)
    if not found_error:
        yield from tail


def build_summary(path):
    """Put a bounded excerpt in the repair's log tail without changing the captured log."""
    heading = b"Build failed (excerpt; full log: gate-build-log artifact).\n"
    result = bytearray(heading)
    try:
        with path.open(encoding="utf-8", errors="replace") as log:
            for line in build_error_lines(log):
                text = line.encode("utf-8")
                if len(text) > BUILD_LINE_BYTES:
                    ellipsis = "…".encode("utf-8")
                    text = text[:BUILD_LINE_BYTES - len(ellipsis)].decode("utf-8", errors="ignore").encode("utf-8")
                    text += ellipsis
                row = b"| " + text + b"\n"
                if len(result) + len(row) > BUILD_SUMMARY_BYTES:
                    break
                result.extend(row)
    except OSError:
        return b"Build failed; could not read gate-build.log.\n"
    if result == heading:
        return b"Build failed; Cargo emitted no diagnostic output.\n"
    return bytes(result)


def run(command):
    start = time.monotonic()
    steps, scopes, warnings = set(), set(), set()
    candidate, base = os.environ.get("CANDIDATE", ""), os.environ.get("BASE", "")
    if candidate:
        print(f"Gate · candidate {short(candidate[:12])} · base {short(base[:12]) if base else 'unspecified'}",
              flush=True)
    evidence, wall_runs = [], []
    budget_example = None
    skipped = set()
    tail = deque(maxlen=3)
    with DIAGNOSTICS.open("wb") as log, subprocess.Popen(
            command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as gate:
        for raw in gate.stdout:
            log.write(raw)
            line = ANSI.sub("", raw.decode(errors="replace")).strip()
            if not line:
                continue
            tail.append(short(line))
            if line.startswith(("gate: selection: ", "gate: by test: ", "quick pass:", "ok: staging passthrough",
                                "no-code:", "citations:")) and line not in scopes:
                scopes.add(line)
                print(short(line.removeprefix("gate: ")), flush=True)
            step = STEP.fullmatch(line)
            if step and step[1] not in steps:
                steps.add(step[1])
                print(f"{'PASS' if step[2] == 'green' else 'FAIL'}  "
                      f"{STEPS.get(step[1], step[1]):14} {duration(float(step[3]))}", flush=True)
            skip = re.fullmatch(r"gate: ([\w-]+): skipped, (.+)", line)
            if skip and skip[1] not in skipped:
                skipped.add(skip[1])
                print(f"SKIP  {STEPS.get(skip[1], skip[1]):14} {short(skip[2])}", flush=True)
            if re.match(r"gate: [\w-]+: (warning: |main's red, a warning)", line):
                warnings.add(line)
                if budget_example is None and "budget" in line:
                    budget_example = short(line.removeprefix("gate: "))
            if re.match(r"gate: (default|fuzzy) \((head|again)\): .*past its wall limit", line):
                if line not in wall_runs:
                    wall_runs.append(line)
            if (line.startswith(("FAULT:", "Missing ", "unchecked save:", "gate: repair evidence:"))
                    or re.match(r"[^:]+:[0-9]+: ", line)
                    or re.match(r"gate: (default|fuzzy): RED,", line)):
                bounded = short(line.removeprefix("gate: "))
                if len(evidence) < MAX_CASES and bounded not in evidence:
                    evidence.append(bounded)
        code = gate.wait()
    footer, failures, closing = [], [], []
    if warnings:
        footer.append(f"WARN  {len(warnings)} distinct warnings · details in gate-diagnostics")
        if budget_example:
            footer.append(f"      {budget_example}")
    if code:
        measurements, measured_checks = instruction_measurements(DIAGNOSTICS)
        failures = junit_failures(Path("junit.xml"), measured_checks)
        try:
            ids = Path("failed-tests.txt").read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            ids = []
        if ids:
            footer.extend(["Failed IDs:", *ids])
        if measurements:
            closing.extend(["Instruction measurements (candidate versus main):", *measurements,
                            "Individual test wall times in gate-diagnostics are timing context."])
        closing.extend(short(line.removeprefix("gate: ")) for line in wall_runs[:4])
        if not failures:
            closing.extend(f"      {line}" for line in (evidence or tail))
    verdict = "FAIL" if code else "PASS"
    count = f" · {len(steps)} {'check' if len(steps) == 1 else 'checks'}" if steps else ""
    closing.append(f"{verdict}{count} · {duration(time.monotonic() - start)}")
    # Forgejo uploads the artifacts first, then echoes this file into the tail read by Temper.
    SUMMARY.write_text(bounded_summary(footer, failures, closing), encoding="utf-8")
    return code if code >= 0 else 128 - code


if __name__ == "__main__":
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--build-summary":
        sys.stdout.buffer.write(build_summary(Path(args[1])))
    else:
        sys.exit(run(args))
