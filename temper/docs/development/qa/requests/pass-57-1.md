# QA pass 57, request 1: 1 findings at 446820343926

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 25. A chat that writes its documents can't deliver: the documents save fails on a git usage error, and nothing is saved

Severity: high

Surface: ctl

Page: documents

Area: documents

Landings:
- goal 24003: A piece of work keeps its documents in a ref of its own

Setup: temper/crates/temper-qa-tool/setups/chat-documents/

Reproduction:

```text
ctl task show 1
ctl task activity 1
ctl documents show 1
ctl documents versions 1
```

Expected: The chat writes its plan file, copy-plan (Markdown, named in the setup's scripts.json), in its documents directory (/documents, as its brief names) and notes/copy.txt in its copy, then delivers. The delivery saves its documents as a commit on refs/temper/.../d1 before its pushes, and offer 1 for land stands, naming that documents commit. task show gives the documents ref, settled head and last save; documents show 1 gives the commit, kept, and that plan file with its bytes and link; documents versions 1 lists the save (domain/documents/README.md, 3, 4 and 6; ctl-documents.md).

Seen: The writes succeed (Created file), but the deliver call fails: 'delivery-failed directory=1 reason=broken cut=0 tail="usage: git [--version] [--help] [-C <path>] [-c <name>=<value>] <command> [<args>]\x0a"'. directory=1 is the documents directory, so the documents save runs git with arguments git doesn't take. No offer stands, task show 1 prints 'documents: none' and nothing about the failed save, and documents show/versions answer 'task 1 has no documents' (exit 2). The copy's work is lost too: task show 1 prints 'copy: temper/1/p1 at 63033b0 on 63033b0', the base, without notes/copy.txt. During an earlier walk of the same script, the copy stood at bd64a5d after run 1. The chat then wakes by itself (runs 2 and 3, 'A new activation starts...'); this pass's strict script runs out of turns there, which is the pass's own and why the task ends Held. The box's chat scripts (copy chat, 'Add a copy note to hello.') write no documents and deliver fine, so documents show, versions and change can't be reached on the box at all.

Evidence (kept beside the QA ledger):
- evidence/25/activity-newest.txt
- evidence/25/activity-older.txt
- evidence/25/task-show.txt
- evidence/25/documents-show.txt
- evidence/25/documents-versions.txt
- evidence/25/recipe-chat-documents.json

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/chat-documents/: its files are beside this request, in pass-57-1/setups/chat-documents/, to move there
- temper/crates/temper-qa-tool/setups/copy-chat-offered/: its files are beside this request, in pass-57-1/setups/copy-chat-offered/, to move there
- temper/crates/temper-qa-tool/setups/chat-offered/ (made by pass 56): its files are beside this request, in pass-57-1/setups/chat-offered/, to move there
