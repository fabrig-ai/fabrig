# design: status

2026-12-12. Where the fuzz run's code lags or departs from [design.md](design.md).

- **Departs:** 4, step 1, and 5: the coverage build adds `-Csymbol-mangling-version=legacy` to `cargo fuzz coverage`'s `-Cinstrument-coverage`, and the run demangles a gap's legacy name itself, dropping its hash and its generic arguments and keeping a `<T as Trait>` form, because the pinned `llvm-tools` hold no demangler. rustc warns that coverage asks for v0 mangling; the coverage measured is the same, and a gap is found by its file and its first region's start, its name only labelling it. Decided for the run goal, 2026-12-12.
