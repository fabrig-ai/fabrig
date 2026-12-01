"""Stream gate progress and publish a verdict with bounded compiler diagnostics, gaps, and rerun commands."""
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from collections import deque
from pathlib import Path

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
HEADER = re.compile(r"(error|warning)(?:\[(.*?)\])?: (.*)")
LOCATION = re.compile(r" *--> *(\S.*):([0-9]+):[0-9]+")
CARGO_FAILURE = re.compile(r"error: could not compile `([^`]+)`(?: \(([^)]+)\))?")
DIAGNOSTIC_COUNTS = re.compile(r"diagnostics: ([0-9]+) errors?, ([0-9]+) warnings?")
ALL_DIAGNOSTICS = {
    "gate.clippy": "cargo clippy --keep-going --workspace --all-targets -- -D warnings",
    "gate.clippy-wasm32": "cargo clippy --keep-going --target wasm32-unknown-unknown "
                          "$(sed -n 's/^[a-z]/-p &/p' .config/gate/wasm32.txt) -- -D warnings",
}


def short(text, limit=220):
    text = " ".join(ANSI.sub("", text).split())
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


def compile_diagnostics(key, text):
    """Read located Rust diagnostics and the case's notes in their display order."""
    text = text.replace("\r\n", "\n")
    diagnostics, packages = {}, {}
    counts = {"error": 0, "warning": 0}
    totals = None
    pending = None
    for index, line in enumerate(ANSI.sub("", text).split("\n")):
        header = HEADER.fullmatch(line)
        if header:
            pending, deadline = header, index + 3
        elif line.startswith(("error[", "warning[")) and "]: " not in line:
            raise ValueError("malformed diagnostic header")
        elif pending and index <= deadline and line.lstrip(" ").startswith("-->"):
            location = LOCATION.fullmatch(line)
            if not location:
                raise ValueError("malformed diagnostic location")
            level, code, message = pending.groups()
            file, number = location.groups()
            counts[level] += 1
            identity = (level, code, file, number)
            if identity not in diagnostics:
                label = f"{level}[{code}]" if code is not None else level
                diagnostics[identity] = f"      {label} {file}:{number}: {short(message, 120)}"
            pending = None
        cargo = CARGO_FAILURE.match(line)
        if cargo:
            package, target = cargo.groups()
            packages[f"{package} ({target})" if target else package] = None
        counted = DIAGNOSTIC_COUNTS.fullmatch(line)
        if counted:
            totals = counted.groups()

    notes = []
    if diagnostics:
        if packages:
            notes.append("      " + short("did not compile: " + ", ".join(packages), 320))
        if totals is not None:
            errors, warnings = totals
            missing = max(int(errors) - counts["error"], 0) + max(int(warnings) - counts["warning"], 0)
            if missing:
                notes.append(f"      {missing} not listed: the report keeps only the end of a case's text; "
                             f"the gate counted {errors} errors, {warnings} warnings")
        elif len(text) >= REPORT_CHARS:
            notes.append("      earlier diagnostics may be missing: "
                         f"the report keeps only a case's last {REPORT_CHARS} characters")
        if key in ALL_DIAGNOSTICS:
            notes.append(f"      all of them: {ALL_DIAGNOSTICS[key]}")
    return list(diagnostics.values()), notes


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
                diagnostics, notes = compile_diagnostics(key, text)
            except Exception:
                # A diagnostic parse failure leaves the case's excerpt and the gate's verdict intact.
                diagnostics, notes = [], []
            if not diagnostics:
                details = [short(line) for line in text.splitlines() if line.strip()]
                # Include the assertion and its values, or the first compiler error and source location.
                start = next((i for i, line in enumerate(details) if
                              re.search(r"panicked at|assertion|expected|^error(\[|:)|^fatal:", line, re.I)), None)
                excerpt = details[start:start + 4] if start is not None else details[-2:]
                if excerpt and not (key in measured_checks and reason.startswith("over budget:")):
                    notes.append("      " + short(" ".join(excerpt), 320))
            rows.append((heading, diagnostics, notes))
    return rows


def failure_lines(failures, limit):
    for heading, diagnostics, notes in failures:
        yield heading
        shown = min(len(diagnostics), limit)
        yield from diagnostics[:shown]
        limit -= shown
        if shown < len(diagnostics):
            yield f"      … {len(diagnostics) - shown} more"
        yield from notes


def bounded_summary(before, failures, after):
    limit = min(MAX_DIAGNOSTICS, sum(len(diagnostics) for _, diagnostics, _ in failures))
    while True:
        text = "\n".join([*before, *failure_lines(failures, limit), *after]) + "\n"
        # Only diagnostic lines yield to the byte bound, last first.
        if not limit or len(text.encode("utf-8")) < SUMMARY_BYTES:
            return text
        limit -= 1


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
    sys.exit(run(sys.argv[1:]))
