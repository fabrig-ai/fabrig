//! Encode the reference application's typed host releases at the protocol edge.
use jig_domain_core::{
    self as core, SettledAnswer,
    engine::host::{self, Channel, Down},
};
use jig_domain_link as link;
use jig_domain_tasks as tasks;
use jig_ops_domain as root;
use jig_protocol_charter as charter;
use skein_lib::Token;

pub(crate) enum HostOutput {
    Link(link::LinkDown),
    TurnBusy { run: Token, attempt: Token, turn: u32 },
    PartBusy { run: Token, attempt: Token, part: u32 },
    Refuse { hello: Option<core::fleet::HelloRefused> },
}

pub(crate) struct Encoder {
    deployment: [u8; 16],
    endpoints: Box<[charter::EndpointName]>,
    tools: Box<[charter::Tool]>,
    limits: smith_charter::v5::Limits,
    bytes: u64,
}

impl Encoder {
    pub(crate) fn new(config: &root::Config, limits: &root::Limits) -> Self {
        Self {
            deployment: config.core.deployment,
            endpoints: config.charter_endpoints.clone(),
            tools: config.tools.clone(),
            limits: limits.charter,
            bytes: limits.charter_bytes,
        }
    }

    #[expect(clippy::result_large_err, reason = "the failure returns as an owned engine input")]
    pub(crate) fn delivery(&self, channel: Channel, down: Down) -> Result<HostOutput, core::Event> {
        let output = match down {
            Down::Link(down, _) => HostOutput::Link(down),
            Down::Assign(assignment) => match self.encode_assignment(&assignment) {
                Some(assignment) => HostOutput::Link(link::LinkDown::Assign { assignment }),
                None => {
                    return Err(invalid_assignment(
                        channel,
                        Token::new(assignment.task),
                        Token::new(assignment.attempt),
                    ));
                }
            },
            Down::AssignJob(job) => {
                assert!(job.workspace.is_none(), "ops has no workspace planner");
                HostOutput::Link(link::LinkDown::AssignJob {
                    job: link::JobAssignment {
                        run: Token::new(job.task),
                        attempt: Token::new(job.attempt),
                        kind: job.kind,
                        spec: job.spec,
                        deadline: job.deadline,
                        grants: job.grants,
                        workspace: None,
                    },
                })
            }
            Down::Message { run, attempt, word } => {
                HostOutput::Link(jig_protocol_charter::message(run, attempt, &word))
            }
            Down::Relayed { run, attempt, call, answer, .. } => {
                let answer = match answer {
                    Some(call) => match call.answer {
                        SettledAnswer::Host { error, body } => link::Relayed::Answer { error, text: body },
                        SettledAnswer::Delivery { .. } => unreachable!("ops has no delivery tool"),
                    },
                    None => link::Relayed::Busy,
                };
                HostOutput::Link(link::LinkDown::Relayed { run, attempt, call, answer })
            }
            Down::ModelGiven(given) => {
                let host::GivenModel { run, attempt, call, model, account } = *given;
                let llm = charter::given_model(model, account);
                let answer = match charter::encode_llm(llm, &self.endpoints) {
                    Some(bytes) => link::ModelAnswer::Llm(bytes),
                    None => link::ModelAnswer::Refused(b"model record could not be encoded".as_slice().into()),
                };
                HostOutput::Link(link::LinkDown::ModelGiven { run, attempt, call, answer })
            }
            Down::TurnBusy { run, attempt, turn } => HostOutput::TurnBusy { run, attempt, turn },
            Down::OutputBusy { .. } => unreachable!("these scripted hosts do not tell process output"),
            Down::PartBusy { run, attempt, part } => HostOutput::PartBusy { run, attempt, part },
            Down::Refuse { hello } => HostOutput::Refuse { hello },
        };
        Ok(output)
    }

    fn encode_assignment(&self, assignment: &core::Assignment) -> Option<link::Assignment> {
        // Missing endpoint names or fields outside the codec's bounds still refuse encoding.
        let encoded = charter::hosted(
            assignment,
            charter::RootParts {
                tools: self.tools.clone(),
                endpoints: &self.endpoints,
                deployment: &self.deployment,
                limits: &self.limits,
            },
        )?;
        // A provider catalogue can change inside the engine without an application refusal.
        (skein_lib::len_u64(encoded.assignment.charter.len()) <= self.bytes).then_some(encoded)
    }
}

fn invalid_assignment(channel: Channel, run: Token, attempt: Token) -> jig_domain_core::Event {
    jig_domain_core::Event::Host(
        channel,
        host::In::Ended(Box::new(host::Ended {
            run,
            attempt,
            answer: host::Answer::Run(Box::new(link::RunAnswer {
                bound: None,
                cut: Box::new([]),
                read: None,
                refused: Box::new([]),
                turns: 0,
                spent: 0,
                // No charter was rendered and there is no outcome to decode.
                ending: link::Ending::Ended { outcome: Box::new([]), work: link::Work { left: None, saved: None } },
            })),
            end: Some(tasks::End::Failed(tasks::Class::Invalid)),
            saved: None,
            invalid_saved: false,
            invalid: false,
            part: None,
            stopped: tasks::RunStop::empty(),
        })),
    )
}
