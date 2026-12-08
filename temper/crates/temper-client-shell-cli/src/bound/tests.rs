use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

const ID: [u8; ID_BYTES] = *b"test-deployment!";
const OTHER_ID: [u8; ID_BYTES] = *b"next-deployment!";
const PARTY: u64 = 17;

struct Scratch {
    root: tempfile::TempDir,
    env: Vec<EnvironmentEntry>,
    clock: Clock,
}

impl Scratch {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join("state");
        let env = vec![(b"XDG_STATE_HOME".as_slice().into(), state.as_os_str().as_bytes().into())];
        fs::create_dir(root.path().join("data")).unwrap();
        Self { root, env, clock: Clock::new() }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn binding(&self) -> Binding {
        Binding::new(&self.path("data"), ID).unwrap()
    }

    fn setup(&self) -> BoundDirectory {
        BoundDirectory::setup(self.binding(), &self.env, &self.clock).unwrap()
    }

    fn open(&self, path: &Path) -> Result<Option<BoundDirectory>, String> {
        BoundDirectory::open(path, &self.env, false, &self.clock)
    }
}

fn owner(bearer_byte: u8) -> Authorization {
    Authorization { party: PARTY, bearer: Some(Secret::new(Box::new([bearer_byte; BEARER_BYTES]))) }
}

fn private_file(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn a_binding_uses_canonical_path_bytes_and_the_restored_id() {
    let scratch = Scratch::new();
    let original = scratch.binding();
    let prospective = original.path(&scratch.env).unwrap();
    assert!(!scratch.path("state").exists(), "skill preflight makes nothing");
    let alias = scratch.path("alias");
    symlink(scratch.path("data"), &alias).unwrap();
    let reopened = Binding::new(&alias, ID).unwrap();
    assert_eq!(reopened, original);
    assert_eq!(reopened.data(), scratch.path("data").canonicalize().unwrap());
    assert_eq!(reopened.deployment(), ID);
    assert_eq!(reopened.path(&scratch.env).unwrap(), prospective);
    assert_ne!(Binding::new(&alias, OTHER_ID).unwrap().key(), original.key());
    let other = scratch.path("other");
    fs::create_dir(&other).unwrap();
    assert_ne!(Binding::new(&other, ID).unwrap().key(), original.key());
    let fixed = Binding::from_canonical(PathBuf::from("/fixture"), std::array::from_fn(|i| u8::try_from(i).unwrap()));
    assert_eq!(fixed.unwrap().key(), "84392f10a9c4a85e814c98230953efe24809a5bb9fb0b37d47b78b9c49a26f98");
    drop(scratch.setup());
    assert_eq!(scratch.open(&prospective).unwrap().unwrap().binding(), &original);
    assert_eq!(fs::metadata(&prospective).unwrap().mode() & 0o7777, 0o700);
    let state_alias = scratch.path("state-alias");
    symlink(scratch.path("state"), &state_alias).unwrap();
    let aliased_ctl = state_alias.join(NAMESPACE).join(original.key());
    assert_eq!(scratch.open(&aliased_ctl).unwrap().unwrap().binding(), &original);
}

#[test]
fn an_existing_unbound_managed_directory_is_refused_even_under_an_alias() {
    let scratch = Scratch::new();
    let binding = scratch.binding();
    let ctl = binding.path(&scratch.env).unwrap();
    let namespace = disk::namespace(&scratch.path("state"), true).unwrap();
    assert!(disk::make_directory(&namespace, binding.key()).unwrap());
    assert!(BoundDirectory::setup(binding, &scratch.env, &scratch.clock).is_err());
    assert!(!ctl.join(BINDING).exists());

    symlink(scratch.path("state"), scratch.path("alias")).unwrap();
    let alias = scratch.path("alias").join(NAMESPACE).join(ctl.file_name().unwrap());
    assert!(scratch.open(&alias).is_err());
    assert!(scratch.open(&ctl).is_err());
    assert!(scratch.open(&scratch.path("data")).unwrap().is_none());
    let manual = scratch.path("state").join("temper/ctl/manual");
    fs::create_dir(&manual).unwrap();
    let across = scratch.path("alias").join(NAMESPACE).join("../manual");
    assert!(scratch.open(&across).unwrap().is_none());
}

#[test]
fn bound_layouts_refuse_legacy_files_including_dangling_links() {
    let scratch = Scratch::new();
    drop(scratch.setup());
    let ctl = scratch.binding().path(&scratch.env).unwrap();
    for name in ["address", "token", "store", "party"] {
        let legacy = ctl.join(name);
        symlink(scratch.path("absent"), &legacy).unwrap();
        assert_eq!(scratch.open(&ctl).err().as_deref(), Some("Box ctl refuses a directory with legacy ctl files"));
        fs::remove_file(legacy).unwrap();
    }
    assert!(scratch.open(&ctl).unwrap().is_some());
}

#[test]
fn a_relocated_binding_cannot_be_used_at_its_key_outside_the_namespace() {
    let scratch = Scratch::new();
    let old = scratch.setup();
    let ctl = old.binding().path(&scratch.env).unwrap();
    let renamed = ctl.with_file_name("another-key");
    fs::rename(&ctl, &renamed).unwrap();
    assert!(scratch.open(&renamed).is_err());
    let relocated = scratch.path(old.binding().key());
    fs::rename(&renamed, &relocated).unwrap();
    let ordinary = fs::File::open(&relocated).unwrap();
    assert!(disk::same_directory(&old.file, &ordinary).unwrap());
    let replacement = scratch.setup();
    assert!(replacement.check().is_ok());
    assert!(scratch.open(&relocated).is_err());
    assert!(old.check().is_err());
    assert!(!relocated.join(AUTHORIZATION).exists());
}

#[test]
fn unsafe_bound_inodes_are_refused() {
    let scratch = Scratch::new();
    drop(scratch.setup());
    let ctl = scratch.binding().path(&scratch.env).unwrap();
    let leaf_alias = ctl.with_file_name("alias");
    symlink(&ctl, &leaf_alias).unwrap();
    assert!(scratch.open(&leaf_alias).is_err());
    fs::set_permissions(&ctl, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(scratch.open(&ctl).is_err());
    fs::set_permissions(&ctl, fs::Permissions::from_mode(0o700)).unwrap();

    let auth = ctl.join(AUTHORIZATION);
    let external = scratch.path("external");
    private_file(&external, b"synthetic wrong record");
    fs::hard_link(&external, &auth).unwrap();
    assert!(scratch.open(&ctl).is_err(), "a hard-linked record is not private");
    fs::remove_file(&auth).unwrap();
    symlink(&external, &auth).unwrap();
    assert!(scratch.open(&ctl).is_err(), "a linked record is not private");
    fs::remove_file(&auth).unwrap();
    fs::write(&auth, b"synthetic wrong record").unwrap();
    fs::set_permissions(&auth, fs::Permissions::from_mode(0o640)).unwrap();
    assert!(scratch.open(&ctl).is_err(), "a group-readable record is not private");
}

#[test]
fn authorization_failure_before_rename_preserves_the_previous_record() {
    let scratch = Scratch::new();
    let bound = scratch.setup();
    let old = owner(1);
    bound.publish_authorization(&old).unwrap();
    let injected = "injected pre-rename fault";
    assert_eq!(
        bound
            .publish_with(&owner(2), |checkpoint| {
                if checkpoint == disk::Checkpoint::BeforeRename { Err(injected.into()) } else { Ok(()) }
            })
            .err()
            .as_deref(),
        Some(injected)
    );
    assert_eq!(bound.authorization().unwrap(), Some(old));
    let path = bound.binding().path(&scratch.env).unwrap();
    assert_eq!(fs::read_dir(path).unwrap().count(), 2, "temporary removed without touching the old record");
}

#[test]
fn a_post_rename_sync_failure_leaves_the_new_record_to_resync_unchanged() {
    let scratch = Scratch::new();
    let bound = scratch.setup();
    bound.publish_authorization(&owner(1)).unwrap();
    let new = owner(2);
    assert_eq!(
        bound
            .publish_with(&new, |checkpoint| {
                if checkpoint == disk::Checkpoint::BeforeDirectorySync {
                    Err("injected sync fault".into())
                } else {
                    Ok(())
                }
            })
            .err()
            .as_deref(),
        Some("injected sync fault")
    );
    let auth = bound.binding().path(&scratch.env).unwrap().join(AUTHORIZATION);
    let visible_inode = fs::metadata(&auth).unwrap().ino();
    drop(bound);
    let rerun = scratch.setup();
    let visible = rerun.authorization().unwrap().unwrap();
    assert_eq!(visible, new, "a failed directory sync does not roll back the rename");
    assert!(rerun.resync_authorization(&owner(1)).is_err(), "resync must match the verified authorization");
    rerun.resync_authorization(&visible).unwrap();
    assert_eq!(fs::metadata(&auth).unwrap().ino(), visible_inode, "resync does not publish again");
    assert_eq!(fs::metadata(&auth).unwrap().mode() & 0o7777, 0o600);
}

#[test]
fn sign_out_clears_only_the_bearer_and_cannot_rebind_the_party() {
    let scratch = Scratch::new();
    let bound = scratch.setup();
    assert_eq!(bound.authorization().unwrap(), None);
    bound.clear_bearer().unwrap();
    assert_eq!(bound.authorization().unwrap(), None, "no authorization means no bound party");
    bound.publish_authorization(&owner(1)).unwrap();
    bound.clear_bearer().unwrap();
    bound.clear_bearer().unwrap();
    let new_party = Authorization { party: PARTY + 1, ..owner(2) };
    assert!(bound.publish_authorization(&new_party).is_err());
    assert_eq!(bound.authorization().unwrap(), Some(Authorization { party: PARTY, bearer: None }));
}

#[test]
fn pending_reads_the_bound_store_offline_without_authorization_or_a_lock() {
    const RECORD: &[u8] = b"\x00\x00\x00\x01\x00\x00\x00\x03key\x00\x00\x00\x04kept";
    let scratch = Scratch::new();
    let bound = scratch.setup();
    let ctl = bound.binding().path(&scratch.env).unwrap();
    fs::remove_dir(scratch.path("data")).unwrap();
    private_file(&ctl.join(AUTHORIZATION), b"malformed synthetic authorization");
    private_file(&ctl.join(STORE), RECORD);
    let pending = scratch.open(&ctl).unwrap().unwrap();
    assert!(pending.authorization().is_err());
    let max = u32::try_from(RECORD.len()).unwrap();
    let records = pending.records(max).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].key.as_ref(), b"key");
    assert_eq!(records[0].bytes.as_ref(), b"kept");
    assert!(pending.records(max - 1).is_err());
    assert!(pending.clear_bearer().is_err());
    let mut native = Shell::new(crate::limits::settings(
        skein_io::Addr::Ip(([127, 0, 0, 1], 1234).into()),
        b"unused".as_slice().into(),
    ));
    assert!(pending.adopt_store(&mut native, 0).is_err());
    drop(bound);
}

#[test]
fn the_checked_handle_shares_ctls_exclusive_flock_until_the_last_duplicate_closes() {
    let scratch = Scratch::new();
    let bound = scratch.setup();
    let path = bound.binding().path(&scratch.env).unwrap();
    let separate = File::open(path).unwrap();
    let shared = bound.duplicate().unwrap();
    drop(bound);
    assert!(matches!(separate.try_lock(), Err(fs::TryLockError::WouldBlock)));
    drop(shared);
    separate.try_lock().unwrap();
}
