# temper ctl dial

Kind: reference

Dials: read or set your position on a project.

## dial show

```
dial show [--project PROJECT]
  --project PROJECT: a project's name or number; optional. A project listed by me
Read your dial positions
Prints: One `PROJECT POSITION` line per project, in me's order
--json: the record dials.
Key: none.
Omit --project to show every project listed by me. A project with no dial row shows as-set.
```

## dial set

```
dial set --project PROJECT POSITION --key KEY
  --project PROJECT: a project's name or number; required. A project listed by me
  POSITION (position): text, at most 1048576 bytes; required. hands-on, as-set or hands-off
Set your dial position on a project
Prints: `dial: PROJECT POSITION` once answered, even if it was already set
--json: the record dial.
Key: --key KEY, required.
Changes only your dial for that project.
```
