//! The checkout world's chat-file operations on its fake disk.
use temper_fake_checkout::Checkout;
use temper_worker_domain_checkout::{
    files::{self, Entry, Operation, Place},
    git::{Done, Fault},
};

pub(super) fn perform(disk: &mut Checkout, at: &Place, operation: Operation) -> Done {
    use temper_fake_checkout::Kind;
    let workspace = super::dir(at.workspace);
    let directory = joined(&workspace, &at.directory);
    let root = disk.root(&workspace);
    let (siblings, _) = disk.scan(root, b"", usize::MAX).expect("workspace root");
    let present = siblings.iter().find(|(name, _)| **name == *at.directory).map(|(_, kind)| *kind);
    if matches!(operation, Operation::Make) {
        return match present {
            None => {
                disk.mkdir(&directory);
                Done::Succeeded
            }
            Some(Kind::Directory) => Done::Succeeded,
            Some(Kind::Link | Kind::Special | Kind::File) => failed(),
        };
    }
    if present != Some(Kind::Directory) {
        return failed();
    }
    match operation {
        Operation::Make => unreachable!("handled above"),
        Operation::List => {
            let (entries, more) = disk.scan(root, &at.directory, usize::MAX).expect("plain directory");
            assert_eq!(more, 0);
            Done::ChatFiles(files::Done::Listed(
                entries
                    .into_iter()
                    .map(|(name, kind)| Entry { name: name.into_boxed_slice(), regular: kind == Kind::File })
                    .collect(),
            ))
        }
        Operation::Read { name, file_bytes, turn_bytes } => {
            let root = disk.root(&directory);
            let Ok((bytes, _)) = disk.load(root, &name, u64::MAX) else { return failed() };
            let size = u32::try_from(bytes.len()).expect("fixture file size");
            let result = if size > file_bytes {
                files::Done::TooLarge
            } else if turn_bytes.is_none_or(|left| size > left) {
                files::Done::PastTurn
            } else {
                files::Done::Read(bytes.into_boxed_slice())
            };
            Done::ChatFiles(result)
        }
        Operation::Write { name, offset, bytes } => {
            let path = joined(&directory, &name);
            let old = if offset == 0 {
                if disk.exists(&path) {
                    return failed();
                }
                b"".as_slice()
            } else {
                disk.content(&path).expect("already created the temporary file")
            };
            assert_eq!(old.len(), usize::try_from(offset).expect("piece offset"));
            let combined = [old, &bytes].concat();
            disk.write(&path, &combined);
            Done::Succeeded
        }
        Operation::Rename { from, to } => {
            let from = joined(&directory, &from);
            let to = joined(&directory, &to);
            let content = disk.content(&from).expect("written temporary file").to_vec();
            disk.remove(&to);
            disk.write(&to, &content);
            disk.remove(&from);
            Done::Succeeded
        }
        Operation::Remove { name } => {
            disk.remove(&joined(&directory, &name));
            Done::Succeeded
        }
    }
}

fn joined(parent: &[u8], name: &[u8]) -> Vec<u8> {
    [parent, b"/", name].concat()
}

fn failed() -> Done {
    Done::Failed { fault: Fault::Broken }
}
