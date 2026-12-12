//! Wanted names and how to grant missing permissions (temper/docs/design/client/forge/repositories.md, 4).
use alloc::boxed::Box;
use skein_forge::github::document::Access;
use skein_forge_setup::github::Lacking;
use skein_lib::{Overflow, Writer};

pub(super) fn names(lacking: &[Lacking]) -> Box<[u8]> {
    let mut measure = Writer::measure(usize::MAX);
    write(lacking, &mut measure).expect("bounded wanted permissions and events");
    let mut out = Writer::new(measure.written());
    write(lacking, &mut out).expect("measured diagnostic");
    out.finish()
}

fn write(lacking: &[Lacking], out: &mut Writer) -> Result<(), Overflow> {
    for lack in lacking {
        match lack {
            Lacking::Permission { name, access } => {
                out.put(b"permission ")?;
                out.put(name)?;
                out.put(b"=")?;
                out.put(access.text())?;
            }
            Lacking::Event { name } => {
                out.put(b"event ")?;
                out.put(name)?;
            }
        }
        out.put(b"; ")?;
    }
    let mut separator: &[u8] = b"";
    for lack in lacking {
        if let Lacking::Permission { name, access } = lack
            && let Some(level) = access_label(*access)
        {
            out.put(separator)?;
            out.put(b"on the App's page on GitHub, Permissions, ")?;
            out.put(permission_label(name))?;
            out.put(b", \"")?;
            out.put(level)?;
            out.put(b"\", then approve it on each installation")?;
            separator = b"; ";
        }
    }
    Ok(())
}

fn permission_label(name: &[u8]) -> &[u8] {
    match name {
        b"contents" => b"Contents",
        b"pull_requests" => b"Pull requests",
        b"issues" => b"Issues",
        b"merge_queues" => b"Merge queues",
        b"workflows" => b"Workflows",
        b"checks" => b"Checks",
        b"statuses" => b"Commit statuses",
        b"actions" => b"Actions",
        b"administration" => b"Administration",
        b"metadata" => b"Metadata",
        _ => name,
    }
}

fn access_label(access: Access) -> Option<&'static [u8]> {
    match access {
        Access::Read => Some(b"Read-only"),
        Access::Write => Some(b"Read and write"),
        // The App's wanted permissions never ask for Admin.
        Access::Admin => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::disallowed_macros, reason = "the test table builds the expected diagnostic string")]
    fn lacking_permissions_show_where_and_what_to_grant() {
        for (name, access, value, label, level) in [
            ("contents", Access::Write, "write", "Contents", "Read and write"),
            ("pull_requests", Access::Write, "write", "Pull requests", "Read and write"),
            ("issues", Access::Write, "write", "Issues", "Read and write"),
            ("merge_queues", Access::Write, "write", "Merge queues", "Read and write"),
            ("workflows", Access::Write, "write", "Workflows", "Read and write"),
            ("checks", Access::Read, "read", "Checks", "Read-only"),
            ("statuses", Access::Read, "read", "Commit statuses", "Read-only"),
            ("actions", Access::Read, "read", "Actions", "Read-only"),
            ("administration", Access::Read, "read", "Administration", "Read-only"),
            ("metadata", Access::Read, "read", "Metadata", "Read-only"),
            ("some_permission", Access::Read, "read", "some_permission", "Read-only"),
        ] {
            let expected = alloc::format!(
                "permission {name}={value}; on the App's page on GitHub, Permissions, {label}, \"{level}\", then approve it on each installation"
            );
            assert_eq!(
                names(&[Lacking::Permission { name: name.as_bytes().into(), access }]).as_ref(),
                expected.as_bytes()
            );
        }
    }

    #[test]
    fn lacking_events_are_named_without_grant_instructions() {
        let event = Lacking::Event { name: b"push".as_slice().into() };
        assert_eq!(names(core::slice::from_ref(&event)).as_ref(), b"event push; ");
        let mixed = [
            Lacking::Permission { name: b"workflows".as_slice().into(), access: Access::Write },
            Lacking::Permission { name: b"statuses".as_slice().into(), access: Access::Read },
            event,
        ];
        assert_eq!(
            names(&mixed).as_ref(),
            b"permission workflows=write; permission statuses=read; event push; \
              on the App's page on GitHub, Permissions, Workflows, \"Read and write\", then approve it on each installation; \
              on the App's page on GitHub, Permissions, Commit statuses, \"Read-only\", then approve it on each installation"
        );
    }
}
