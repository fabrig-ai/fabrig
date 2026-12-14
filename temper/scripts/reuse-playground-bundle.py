"""Reuse a tier's assembled playground when its inputs and outputs match (playground.md, 7)."""

import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


RECEIPT = ".playground-bundle.json"
FILE_OPTIONS = {"--module", "--page", "--placeholder", "--placeholder-stylesheet", "--stylesheet"}
NAMED_PATH_OPTIONS = {"--worker", "--pictures"}
VALUE_OPTIONS = {"--gzip", "--name", "--prefix", "--noscript", "--title"}


def file_hash(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def raise_walk_error(error):
    raise error


def tree_hashes(root, *, skip=()):
    hashes = {}
    for parent, directories, files in os.walk(root, onerror=raise_walk_error):
        for entry in directories:
            path = Path(parent) / entry
            if path.is_symlink():
                raise ValueError(f"unexpected symlink in {root}: {path.relative_to(root)}")
        for entry in files:
            path = Path(parent) / entry
            name = path.relative_to(root).as_posix()
            if name in skip:
                continue
            if path.is_symlink() or not path.is_file():
                raise ValueError(f"unexpected file in {root}: {name}")
            hashes[name] = file_hash(path)
    return hashes


def inputs_for(headers, command):
    executable, *arguments = command
    inputs = [file_hash(Path(__file__)), file_hash(Path(executable)), file_hash(headers), arguments]
    for option, value in zip(arguments[::2], arguments[1::2], strict=True):
        path = Path(value.partition("=")[2] if option in NAMED_PATH_OPTIONS else value)
        if option in FILE_OPTIONS or option == "--worker":
            inputs.append(file_hash(path))
        elif option in ("--files", "--pictures"):
            inputs.append(tree_hashes(path))
        elif option not in VALUE_OPTIONS:
            raise ValueError(f"unknown playground bundle input {option}")
    return hashlib.sha256(json.dumps(inputs, sort_keys=True).encode()).hexdigest()


def reusable(out, key):
    try:
        receipt = json.loads((out / RECEIPT).read_text())
        name = receipt["directory"]
        if (receipt["input"] == key and re.fullmatch(r"[0-9a-f]{16}", name)
                and (out / name).is_dir() and (out / "index.html").is_file()
                and (out / "headers").is_file() and receipt["files"] == tree_hashes(out, skip=(RECEIPT,))):
            return out / name
    except (OSError, KeyError, TypeError, ValueError):
        pass
    return None


def assemble(out, headers, command, key):
    with tempfile.TemporaryDirectory(prefix=f".{out.name}-", dir=out.parent) as scratch:
        scratch = Path(scratch)
        staged = scratch / "bundle"
        output = subprocess.check_output([*command, "--out", str(staged)], text=True)
        directory = Path(output.strip())
        if (directory.parent != staged or not re.fullmatch(r"[0-9a-f]{16}", directory.name)
                or not directory.is_dir() or not (staged / "index.html").is_file()):
            raise ValueError("bundler did not produce its index and fingerprint directory")
        prefix = command[command.index("--prefix") + 1]
        header_bytes = headers.read_bytes().replace(b"{bundle}", (prefix + directory.name).encode())
        (staged / "headers").write_bytes(header_bytes)
        if inputs_for(headers, command) != key:
            raise ValueError("playground bundle inputs changed during assembly")
        receipt = {"input": key, "directory": directory.name, "files": tree_hashes(staged)}
        (staged / RECEIPT).write_text(json.dumps(receipt))
        previous = scratch / "previous"
        if out.exists():
            out.rename(previous)
        try:
            staged.rename(out)
        except OSError:
            if previous.exists():
                previous.rename(out)
            raise
    return out / directory.name


def bundle(out, headers, command):
    out = out.absolute()
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.with_name(f".{out.name}.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        key = inputs_for(headers, command)
        cached = reusable(out, key)
        if cached is not None:
            print("Reusing assembled playground bundle", file=sys.stderr)
            return cached
        return assemble(out, headers, command, key)


if __name__ == "__main__":
    out, headers, *command = sys.argv[1:]
    try:
        print(bundle(Path(out), Path(headers), command))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"playground bundle: {error}")
