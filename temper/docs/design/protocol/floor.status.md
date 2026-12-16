# floor: status

2026-12-16. Where temper's code lags or departs from [floor.md](floor.md).

- **Not yet:** 3: `settings::Engine` has no `schemas` and there is no `prepare_schemas`; the engine's shell and the box's serve prepare nothing, and the component's and temper-service's test kits open their stores with no prepared schemas. [in flight: change 41573]
- **Not yet:** 3: the prepared slice holds the store's texts alone, and neither the engine's workers nor a worker's start (`worker_settings::prepare`) reads it. [in flight: change 41574]
