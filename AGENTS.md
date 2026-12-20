# Working on fabrig

Everyone working here reads this file. Also read:

- the `AGENTS.md` of the tree you work in;
- `CODING.md` if you write, review or plan code or tests;
- `DESIGN.md` if you write or review a tree's design documents (`docs/design/`).

## The repository

- **One repository, one Cargo workspace, five trees:**
  - `skein/`: the io and protocol kit, and the rules all code follows;
  - `smith/`: the agent kit;
  - `jig/`: the kit for agentic applications;
  - `temper/`: the application, built on jig;
  - `hearth/`: immutable machines.
- **Each tree** keeps its crates in `crates/`, their test worlds in `tests/` and shared test harnesses in `testing/`.
- **Dependencies point one way:** smith builds on skein, jig on smith and skein, temper on all three, and hearth on skein alone. Nothing depends on hearth. A generic mechanism that's missing goes into skein first, then into the tree that needs it.

## How we work

- **The code's rules** are in `skein/docs/foundation/`: `programming-model.md` and `testing-strategy.md`. Read the first section of each, and a later one when your work touches it. If you depart from a rule, write down why in the design or the commit.
- **Design documents are maps:** they say what an area is for and how it's shaped, and the code and its tests decide the details. Read your tree's map and the map of each area you work in. A few documents are exact contracts and say so in their first line.
- **fabrig never names** the tools, machines or repositories used to develop it.
- **Throwaway code** stays untracked and is gone before you push. If the work needs a tool that doesn't exist, ask; don't write one beside it.
- **When in doubt, stop and ask.**
