# record: status

2026-12-01. Where jig's code lags or departs from [record.md](record.md).

- **Not yet:** 1, 2 and 3: the executor part itself, holding the executor's identity, with a person's and a procedure's fields, and the translation that builds it. [in flight: change 29452]
- **Not yet:** 2 and 3: the hosted run, in an agent's part and a job's. [in flight: change 29453]
- **Not yet:** 2 and 3: an agent's turns and conversation, in its part. A stored value that no part holds, in the fields of a person's part, a procedure's, a hosted run or an agent's turns, is refused on read. Today the reader drops it. [in flight: change 29454]
- **Not yet:** 2 and 3: an agent's charter set and binding, instructions, LLM choice, kept account and run budget, in its part. A stored value of these on another executor's task is refused on read. [in flight: change 29455]
