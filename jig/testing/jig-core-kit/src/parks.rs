//! Parked-run workload faults (`jig/docs/design/domain/testing-workloads.md`, 2).
use skein_world::faults::Kind;

pub const FAMILY: &str = "runs that park, resume and move";
pub const ANSWERED_WHILE_PARKED: Kind =
    Kind { family: FAMILY, name: "a parked run's answer arrives while it is parked" };
pub const ANSWERED_AFTER_ITS_END: Kind = Kind { family: FAMILY, name: "a parked run's answer arrives after it ended" };
pub const ANSWERED_TO_ITS_SUCCESSOR: Kind =
    Kind { family: FAMILY, name: "a parked run's answer reaches its successor" };
pub const COORDINATOR_ENDS_WHILE_A_CHILD_WAITS: Kind =
    Kind { family: FAMILY, name: "a coordinator ends while a child waits for its answer" };
pub const PARKS_WITH_A_QUESTION_OPEN: Kind =
    Kind { family: FAMILY, name: "a run parks with a question to its requester open" };
pub const STUCK_IN_A_CIRCLE: Kind = Kind { family: FAMILY, name: "a circle of questions and watches" };
pub const PARKS_ON_NOTHING: Kind = Kind { family: FAMILY, name: "a run parks with nothing to await" };
pub const WATCHES_A_TASK_THAT_CAN_ANSWER: Kind =
    Kind { family: FAMILY, name: "a watch that can still bring the answer" };
pub const REMINDER: Kind = Kind { family: FAMILY, name: "an unanswered holding wakes its holder by reminder" };
pub const MET_BY_ANSWER: Kind = Kind { family: FAMILY, name: "an answer meets a deferral" };
pub const MET_BY_TASK_END: Kind = Kind { family: FAMILY, name: "a task's end meets a deferral" };
pub const REFUSED_OUTSIDE_WORK: Kind =
    Kind { family: FAMILY, name: "a deferral refuses a task outside the holder's work" };
pub const DEAD_BY_QUESTION_END: Kind = Kind { family: FAMILY, name: "an unanswered question ends a deferral" };
pub const DEAD_BY_UNREADABLE_WATCH: Kind = Kind { family: FAMILY, name: "an unreadable watch ends a deferral" };
pub const DEAD_BY_UNSUBSCRIBE: Kind = Kind { family: FAMILY, name: "unsubscribing ends a deferral" };
pub const DEFERRED_PASS_UP: Kind = Kind { family: FAMILY, name: "a deferred question passes up" };
