# temper ctl documents

Kind: reference

Documents: read a task's files, their versions and their changes.

## documents show

```
documents show TASK [--at COMMIT]
  TASK (task): a number from 1 to 18446744073709551615; required. The work's task
  --at COMMIT: text, at most 1048576 bytes; optional. A full commit hash or at least 12 hexadecimal digits of one
Read a task's documents at one commit
Prints: The commit and whether the copy is kept, then each file's name, bytes and forge link
--json: the record documents.
Key: none.
Reads the settled head when --at is absent. Each file is read at the selected commit.
```

## documents versions

```
documents versions TASK [--page N]
  TASK (task): a number from 1 to 18446744073709551615; required. The work's task
  --page N: a number from 1 to 4294967295; optional. The page, starting at 1
Read a task's document versions, newest first
Prints: Up to 50 commits with their time and subject, then whether more follow
--json: the record documents-versions.
Key: none.
History starts at the task's settled documents head.
```

## documents change

```
documents change TASK FROM [TO]
  TASK (task): a number from 1 to 18446744073709551615; required. The work's task
  FROM (from): text, at most 1048576 bytes; required. A full commit hash or at least 12 hexadecimal digits of one
  TO (to): text, at most 1048576 bytes; optional. The other version; defaults to the settled head
Compare two versions of a task's documents
Prints: The two commits, then each added, removed or changed file and its unified diff, or no change
--json: the record documents-change.
Key: none.
FROM and TO name versions as in documents show --at. The diff is made locally.
```
