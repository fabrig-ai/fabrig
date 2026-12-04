//! The entries shipped as examples, never offered by the gallery (temper/docs/design/protocol/way-gallery.md, 2 and 3).
use crate::way_stock::{CHANGE, GOAL, MILESTONE, STOCK_LAND};
use skein_lib::{Overflow, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GalleryKind {
    Way,
    Defaults,
    Floor,
    Grant,
}

impl GalleryKind {
    /// The kind as a person reads it.
    #[must_use]
    pub fn words(self) -> &'static [u8] {
        match self {
            Self::Way => b"a way",
            Self::Defaults => b"a default of ways.toml",
            Self::Floor => b"the floor's settings",
            Self::Grant => b"a standing role's grant",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GalleryFile {
    pub path: &'static [u8],
    pub text: &'static [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GalleryEntry {
    pub name: &'static [u8],
    pub kind: GalleryKind,
    pub line: &'static [u8],
    /// What a held entry needs. A built entry has no need.
    pub needs: Option<&'static [u8]>,
    /// The whole files of a built entry; empty for a held one.
    pub files: &'static [GalleryFile],
}

#[expect(clippy::disallowed_macros, reason = "gallery files are compiled whole as static data")]
const ENTRIES: &[GalleryEntry] = &[
        GalleryEntry {
            name: STOCK_LAND.name,
            kind: GalleryKind::Way,
            line: b"Land what you and the chat made when you accept it, after CI and with no review since you were there.",
            needs: None,
            files: &[GalleryFile { path: b".temper/ways/land.toml", text: STOCK_LAND.text }],
        },
        GalleryEntry {
            name: b"change",
            kind: GalleryKind::Way,
            line: b"Describe a change, have an agent build it, and land it after review and CI.",
            needs: None,
            files: &[GalleryFile { path: b".temper/ways/change.toml", text: CHANGE }],
        },
        GalleryEntry {
            name: b"goal",
            kind: GalleryKind::Way,
            line: b"Build one goal on its own branch and land it when done.",
            needs: None,
            files: &[GalleryFile { path: b".temper/ways/goal.toml", text: GOAL }],
        },
        GalleryEntry {
            name: b"milestone",
            kind: GalleryKind::Way,
            line: b"Design first, then build each goal on its own branch and land the branch when the goal is done.",
            needs: None,
            files: &[GalleryFile { path: b".temper/ways/milestone.toml", text: MILESTONE }],
        },
        GalleryEntry {
            name: b"owner-approved-milestone",
            kind: GalleryKind::Way,
            line: b"Land each goal's branch on an owner's approval and ask for more approvals at a milestone's start if needed.",
            needs: None,
            files: &[GalleryFile {
                path: b".temper/ways/owner-approved-milestone.toml",
                text: include_bytes!("gallery/owner-approved-milestone.toml"),
            }],
        },
        GalleryEntry {
            name: b"docs-fast-lane",
            kind: GalleryKind::Defaults,
            line: b"Skip CI when a change touches only documentation; wait for it on all other changes.",
            needs: None,
            files: &[
                GalleryFile { path: b".temper/ways.toml", text: include_bytes!("gallery/docs-fast-lane/ways.toml") },
                GalleryFile {
                    path: b".temper/ways/change.toml",
                    text: include_bytes!("gallery/docs-fast-lane/change.toml"),
                },
                GalleryFile {
                    path: b".temper/ways/milestone.toml",
                    text: include_bytes!("gallery/docs-fast-lane/milestone.toml"),
                },
                GalleryFile { path: b"settings.json", text: include_bytes!("gallery/docs-fast-lane/settings.json") },
            ],
        },
        GalleryEntry {
            name: b"sensitive-paths",
            kind: GalleryKind::Defaults,
            line: b"Ask even when away and require two owners' approvals for changes touching these paths, whatever the way.",
            needs: None,
            files: &[
                GalleryFile { path: b".temper/ways.toml", text: include_bytes!("gallery/sensitive-paths.toml") },
                GalleryFile { path: b".temper/ways/change.toml", text: CHANGE },
                GalleryFile { path: b".temper/ways/milestone.toml", text: MILESTONE },
            ],
        },
        GalleryEntry {
            name: b"second-opinion",
            kind: GalleryKind::Way,
            line: b"Keep the usual review and add a second review for data safety, with its own charter.",
            needs: None,
            files: &[
                GalleryFile {
                    path: b".temper/ways/second-opinion.toml",
                    text: include_bytes!("gallery/second-opinion.toml"),
                },
                GalleryFile {
                    path: b".temper/charters/data-safety-reviewer.md",
                    text: include_bytes!("gallery/data-safety-reviewer.md"),
                },
            ],
        },
        GalleryEntry {
            name: b"hotfix",
            kind: GalleryKind::Way,
            line: b"Go straight into the landing branch, first in line, with decisions made now and told after, but still wait for CI.",
            needs: None,
            files: &[GalleryFile {
                path: b".temper/ways/hotfix.toml",
                text: include_bytes!("gallery/hotfix.toml"),
            }],
        },
        GalleryEntry {
            name: b"night-batch",
            kind: GalleryKind::Way,
            line: b"Run small goals on a cheaper model at low priority, landing them in turns of up to four.",
            needs: None,
            files: &[GalleryFile {
                path: b".temper/ways/night-batch.toml",
                text: include_bytes!("gallery/night-batch.toml"),
            }],
        },
        GalleryEntry {
            name: b"careful-newcomer",
            kind: GalleryKind::Way,
            line: b"Wait for the person who asked on every decision, even when they are away.",
            needs: None,
            files: &[GalleryFile {
                path: b".temper/ways/careful-newcomer.toml",
                text: include_bytes!("gallery/careful-newcomer.toml"),
            }],
        },
        GalleryEntry {
            name: b"standing-triage",
            kind: GalleryKind::Grant,
            line: b"Let a standing triager start Change and propose milestones to its person.",
            needs: None,
            files: &[GalleryFile { path: b"grant", text: include_bytes!("gallery/grant") }],
        },
        GalleryEntry {
            name: b"one-landing-milestone",
            kind: GalleryKind::Way,
            line: b"Keep a milestone on its own branch, catch up after each landing, and land it whole on an owner's approval.",
            needs: None,
            files: &[GalleryFile {
                path: b".temper/ways/one-landing-milestone.toml",
                text: include_bytes!("gallery/one-landing-milestone.toml"),
            }],
        },
];

/// The gallery in display order.
#[must_use]
pub fn gallery() -> &'static [GalleryEntry] {
    ENTRIES
}

/// Render the complete `way-gallery` reference.
/// # Errors
/// The page does not fit the writer.
pub fn gallery_reference(out: &mut Writer) -> Result<(), Overflow> {
    out.put(b"# The gallery of ways\n\nKind: reference\n\nExamples of ways, defaults, the floor's settings and standing roles' grants a project can choose to use.\n")?;
    for entry in gallery() {
        out.put(b"\n## ")?;
        out.put(entry.name)?;
        out.put(b"\n\nKind: ")?;
        out.put(entry.kind.words())?;
        out.put(b".\n\n")?;
        out.put(entry.line)?;
        out.put(b"\n")?;
        if let Some(needs) = entry.needs {
            out.put(b"\nThis build doesn't hold it: it needs ")?;
            out.put(needs)?;
            out.put(b".\n")?;
            continue;
        }
        for file in entry.files {
            out.put(b"\n### `")?;
            out.put(file.path)?;
            out.put(b"`\n\n```\n")?;
            out.put(file.text)?;
            out.put(b"```\n")?;
        }
        taking(entry, out)?;
    }
    Ok(())
}

fn taking(entry: &GalleryEntry, out: &mut Writer) -> Result<(), Overflow> {
    match entry.kind {
        GalleryKind::Way => {
            out.put(
                b"\nCopy the way into the project's home repository and land the files.\n\n```\ntemper ctl DIR way copy ",
            )?;
            out.put(entry.name)?;
            out.put(b"\n```\n")?;
        }
        GalleryKind::Defaults => {
            out.put(b"\nWrite these defaults in `.temper/ways.toml` in the project's home and land them with the two way files above.\nCopy any missing stock charters from your deployment (temper help ctl-charter).\nThe floor must stop requiring CI for the default to take effect.\n")?;
        }
        GalleryKind::Floor => {
            out.put(b"\nKeep these settings outside the project files.\nA project that accepts that a landing may change this requirement can instead write a `[[defaults.rules]]` rule with `sets` in `.temper/ways.toml`.\n")?;
        }
        GalleryKind::Grant => {
            out.put(b"\nUse `temper ctl role start` with one `--way` flag per name in the grant.\nThe grant is part of the role's words, not a repository file.\n")?;
        }
    }
    for file in entry.files {
        if file.path == b"settings.json" {
            return out.put(b"\nReplace project number 1 in the settings file with your project's number and propose the settings to its owners. The reason is optional.\n\n```\ntemper ctl DIR settings propose FILE REASON --against REVISION --key KEY\n```\n");
        }
    }
    Ok(())
}
