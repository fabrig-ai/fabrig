//! A worker assignment as observed at the engine's delivery boundary.

use smith_domain_run::charter::{Brief, Charter, Grants, Section};
use std::ops::Deref;
use temper_engine_domain::{Assignment, FittedCharter};

/// The claim metadata and the fitted payload that arrived with it.
#[derive(Debug, PartialEq, Eq)]
pub struct ObservedRun {
    pub assignment: Assignment,
    pub fitted: Box<FittedCharter>,
}

impl ObservedRun {
    /// Copy an observation when the delivery log needs to retain its original.
    #[must_use]
    pub fn from_delivery(assignment: &Assignment, fitted: &FittedCharter) -> Self {
        let FittedCharter { charter, routes, gathered_text_bytes } = fitted;
        Self {
            assignment: assignment.clone(),
            fitted: Box::new(FittedCharter {
                charter: copy_charter(charter),
                routes: routes.clone(),
                gathered_text_bytes: *gathered_text_bytes,
            }),
        }
    }

    #[must_use]
    pub fn charter(&self) -> &Charter {
        &self.fitted.charter
    }

    /// The first delivered section with this exact title.
    #[must_use]
    pub fn section(&self, title: &[u8]) -> Option<&[u8]> {
        self.charter()
            .brief
            .sections
            .iter()
            .find(|section| section.title.as_ref() == title)
            .map(|section| &*section.text)
    }
}

impl Clone for ObservedRun {
    fn clone(&self) -> Self {
        Self::from_delivery(&self.assignment, &self.fitted)
    }
}

impl Deref for ObservedRun {
    type Target = Assignment;

    fn deref(&self) -> &Assignment {
        &self.assignment
    }
}

/// Copy a typed charter so a test can hand it to another step or vary its inputs.
#[must_use]
pub fn copy_charter(source: &Charter) -> Charter {
    let Charter {
        mode,
        conversation,
        resume,
        waiting,
        instructions,
        brief: Brief { sections },
        conventions,
        grants: Grants { contract, wait, deliver, save, tools, agents, host_tools },
        outcome,
        budget,
        reserve,
        llm,
        models,
        check_timeout,
        more,
    } = source;
    Charter {
        mode: *mode,
        conversation: *conversation,
        resume: *resume,
        waiting: *waiting,
        instructions: instructions.clone(),
        brief: Brief {
            sections: sections
                .iter()
                .map(|Section { title, text }| Section { title: title.clone(), text: text.clone() })
                .collect(),
        },
        conventions: conventions.clone(),
        grants: Grants {
            contract: *contract,
            wait: *wait,
            deliver: deliver.clone(),
            save: *save,
            tools: *tools,
            agents: *agents,
            host_tools: host_tools.clone(),
        },
        outcome: outcome.clone(),
        budget: *budget,
        reserve: *reserve,
        llm: llm.clone(),
        models: models.clone(),
        check_timeout: *check_timeout,
        more: more.clone(),
    }
}
