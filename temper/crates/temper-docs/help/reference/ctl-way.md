# temper ctl way

Kind: reference

Ways: list a project's ways, copy a gallery way, or move work to the newest revision.

## way copy

```
way copy NAME [--into DIR]
  NAME (name): text, at most 1048576 bytes; required. The way's name in the gallery
  --into DIR: text, at most 1048576 bytes; optional. The destination directory; the working directory when absent
Copy a way of temper's gallery and its missing charters into a project
Prints: Each path written and its length in bytes
--json: the record way_files.
Key: none.
Adds the way's name to offer in .temper/ways.toml. The first ways.toml switches the project to its own ways once it lands.
Never writes over a way or a charter already there. Takes its destination from command-line arguments, not --call.
```

## way list

```
way list --project PROJECT
  --project PROJECT: a project's name or number; required. The project
Read a project's offered ways
Prints: The state of .temper/, any refusal and the offered ways with their defaults
--json: the record ways.
Key: none.
--json prints the way catalog as the engine supplies it.
```

## way update

```
way update TASK [--key KEY]
  TASK (task): a number; required. The work's root task
Move your work to its way's newest revision
Prints: The revision it moved to, or the refusal
--json: the record way_update.
Key: --key KEY, optional.
Only the work's requester can move it.
```
