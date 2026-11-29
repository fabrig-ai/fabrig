# pair: status

2026-11-29. Where the design lags or departs from [pair.md](pair.md).

- **Design lags:** none.
- **Design departs:**
  - 3.5, step 2: no fence. "Land this" keeps the offer's commit itself, reading no ref, and the finish job checks that commit, so a turn running meanwhile changes nothing of what lands, and nothing waits for a turn or stops one (`../../domain/copies/offers.md`, 3). Goal 22114's designer decided, 2026-11-29: jig has no fence for an agent's turns, and the pin keeps what the fence was for.
  - 3.7: the replay onto the landed base runs as the holder's next turn starts, in its preparation, the turn's own hold of the copy keeping it from racing a save, rather than under a fence as the change lands; a conflict reaches the agent as news at its turn after (`../../domain/copies/offers.md`, 6). Goal 22114's designer decided, 2026-11-29, for the same reason.
  - 3.1 and [../ways-recipes.md](../ways-recipes.md), 2: a copy is held only by an agent in a conversation, with a report contract and no `delegates` (`../../protocol/way-file.md`, 3.2), since its offers are its person's to land and it starts nothing. Goal 22114's designer decided, 2026-11-29.
- **Open:** none.
