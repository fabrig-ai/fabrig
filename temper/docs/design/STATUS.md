# Status

The status of each of temper's design documents and drafts that has one is
beside it, as `<name>.status.md`: where the code lags or departs from a
design document (**Not yet**, **Departs**), and where the design lags or
departs from a draft (**Design lags**, **Design departs**, **Open**).
Those files stay until their area is next worked on, and new work adds
none (`DESIGN.md`, 1). A gap goes in its document's status file, never
on this page.

To roll them up, from the repository root:

    python3 -I -B tools/citations/status.py temper

It prints the open entries by label, a line for each status file with
an open entry, and what's due: the files over 48 KB, largest first, the
drafts whose status records no gap, and the status files it can't read.

This page is fixed: `python3 -I -B tools/citations/status.py --page temper`
prints it, and the citation checker refuses any other text.
