# tools: status

2026-12-16. Where temper's code lags or departs from [tools.md](tools.md).

- **Not yet:**
  - 4.4: the gallery, journeys, transcripts, stage-one and twin tools
    have no reference documents. The playground host's and QA's
    documents are rendered and checked, and so is the tree's test
    document (`../cli/README.md`, 9 and 11).
  - 6: `temper-client-gallery`, `temper-client-walk`,
    `temper-git-transcripts`, `temper-playground-serve` and `temper-qa`
    still launch the binary for each row of their tables, rather than
    their crates' unit tests holding the rows beyond one launch per
    path.
- **Departs:**
  - 6: `temper-client-gallery`'s table test runs its refusal outside a
    checkout from `/`, not from its scratch directory, since a scratch
    directory may sit inside a checkout and the gallery finds its
    checkout from its working directory (`../client/web/gallery.md`, 1);
    its output path is still in scratch, and nothing is written.
