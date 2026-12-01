# The repository step: status

2026-12-01. Where the code lags or departs from [design.md](design.md).

- **Not yet:**
  - 2.1: the snapshot, `fabrig_boundary::snapshot::Snapshot`, and the step's support module, with `github` read through it [in flight: change 28568]
  - 2.1 and 2.2: `outward` and `cli_names` read through the snapshot, each with one matcher [in flight: change 28584]
  - 2.1 and 2.2: `shared_test_code`, `sizes`, `codecs` and `generated_tests`, and the library's module-tree and generated-file readers, read through the snapshot, the two tree families sharing one reader [in flight: change 28585]
  - 2.1 and 2.2: `skein_worlds`, `schema_texts`, `check_counts` and `codec_arrays` read through the snapshot and parse only what their prefilters keep [in flight: change 28588]
  - 2.1 and 2.2: `reads`, `codec_impls`, `fixture_paths` and `configuration` read through the snapshot and check substrings before tokens [in flight: change 28589]
  - 2.1: `binaries`, `cli`, `direction`, `fail_stop`, `features`, `journey_walk`, `layers`, `lints`, `merge_codecs` and `profiles` read through the snapshot, `features`' platform graphs started together [in flight: change 28590]
  - 2.1: `client_layouts`, `formats` and `host_tools` on their current side, `hearth`, and the rules that stay in `temper` and `smith` read through the snapshot [in flight: change 28593]
  - 2.1, 2.2 and 3: jig's rules read jig-boundary's own input of the files the step hands over, sharing one inventory, the attribute rule prefiltered [in flight: change 28602]
  - 2.2: `syn`, `proc-macro2`, `memchr` and `aho-corasick` build at `opt-level = 3` [in flight: change 28558]
  - 3: QA's committed recipe rules run in `temper-client-journeys-tool::committed_recipes` [in flight: change 28576]
  - 3: the gallery's stylesheet rule and the twin-script rules run in `temper-client-gallery-tool::stylesheets` and `temper-qa-tool::twin_scripts` [in flight: change 28578]
  - 3: the step links no product crate, with `direction::the_step_links_no_product_crate`, and `.config/gate/read-by-tests.txt` names each moved rule's binary as a reader of its inputs [in flight: change 28614]
