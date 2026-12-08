# chat-files

A version-2 walk after `project-landing`. The terminal starts in a
fixture directory separate from the worker's copy of `work/hello`.
In a chat in its own copy, choose `/send`, correct `orchard note.tx`
to `orchard note.txt`, then send the attachment with a message.

The scripted agent reads the note in `/received`, takes the ticket from
its contents, writes the orchard ledger in the copy, and hands back a
report and a shorter summary. The person opens and scrolls the ledger
diff, opens `/files`, moves from the newer summary to the older report,
saves it, and returns to the same part of the diff. The world proof
checks the report's bytes in the terminal directory and that no summary
was written there. The save notice takes one row at the foot on return;
ledger rows 13–31 are still visible starting at the same row.

| Frames | What they show |
|---|---|
| `01`–`03` | Choose `/send`, retry the missing path, and see the attachment with the message ready to send. |
| `04` | The agent's reply and both handed-file hints. |
| `05`–`06` | The ledger diff, first at its top and then scrolled. |
| `07`–`08` | The newer file initially selected, then a save notice for the selected older file. |
| `09` | Back in the chat with the same scrolled ledger segment. |
