//! The startup probe and its journal line (temper/docs/design/domain/worker/reach.md, 8–10).
use skein_io::kernel::Unenforced;
use temper_config_shell::{FILE, File, Restrict};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Confined,
    Unavailable(Unenforced),
    Unconfined,
    Stock,
    NoTable,
    MacOs,
}

/// Probe only a confined worker, after its kernel opens and before it takes an assignment.
#[must_use]
pub fn check_reach(kernel: &mut skein_shell::Kernel, file: &File) -> Option<Unenforced> {
    let state = check_with(file, cfg!(target_os = "macos"), || kernel.can_restrict());
    eprintln!("{}", state.line());
    if let Start::Unavailable(reason) = state { Some(reason) } else { None }
}

fn check_with(file: &File, macos: bool, probe: impl FnOnce() -> Result<(), Unenforced>) -> Start {
    if macos {
        return Start::MacOs;
    }
    if !file.reach.present {
        return Start::NoTable;
    }
    if !file.reach.is_confined() {
        return if file.reach.unconfined == Some(true) { Start::Unconfined } else { Start::Stock };
    }
    let checked = match file.test.restrict {
        Some(Restrict::Absent) => Err(Unenforced::Absent),
        Some(Restrict::Disabled) => Err(Unenforced::Disabled),
        Some(Restrict::Helper) => Err(Unenforced::Helper),
        None => probe(),
    };
    match checked {
        Ok(()) => Start::Confined,
        Err(reason) => Start::Unavailable(reason),
    }
}

impl Start {
    fn line(self) -> String {
        match self {
            Self::Confined => "reach: runs are confined".into(),
            Self::Unavailable(reason) => {
                format!("reach: cannot confine runs: {reason}; runs with a workspace or a program source are refused")
            }
            Self::Unconfined => "reach: runs are unconfined, by reach.unconfined".into(),
            Self::Stock => "reach: runs are unconfined, by default".into(),
            Self::NoTable => format!("reach: runs are unconfined: {FILE} has no [reach]"),
            Self::MacOs => "reach: commands are not confined on macOS".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_confined_non_macos_worker_probes_and_each_start_says_why() {
        use temper_config_shell::Reach;
        let mut file = File { reach: Reach::confined(), ..File::default() };
        let mut probes = 0;
        let mut probe = || {
            probes += 1;
            Ok(())
        };
        assert_eq!(check_with(&file, false, &mut probe).line(), "reach: runs are confined");
        assert_eq!(check_with(&file, true, &mut probe).line(), "reach: commands are not confined on macOS");
        file.reach.unconfined = Some(true);
        assert_eq!(check_with(&file, false, &mut probe).line(), "reach: runs are unconfined, by reach.unconfined");
        file.reach = Reach::stock();
        assert_eq!(check_with(&file, false, &mut probe).line(), "reach: runs are unconfined, by default");
        file.reach = Reach::default();
        assert_eq!(
            check_with(&file, false, &mut probe).line(),
            format!("reach: runs are unconfined: {FILE} has no [reach]")
        );
        assert_eq!(probes, 1);
        file.reach = Reach::confined();
        let actual = check_with(&file, false, || Err(Unenforced::Disabled));
        assert_eq!(actual, Start::Unavailable(Unenforced::Disabled));
        assert_eq!(
            actual.line(),
            "reach: cannot confine runs: Landlock is disabled (EOPNOTSUPP); add landlock to the boot's lsm=; runs with a workspace or a program source are refused"
        );
    }

    #[test]
    fn the_test_file_gives_the_probe_answer_instead() {
        let facts = temper_config_shell::Facts { login: "tester".into(), hostname: "host".into(), provider_key: false };
        for (word, answer) in
            [("absent", Unenforced::Absent), ("disabled", Unenforced::Disabled), ("helper", Unenforced::Helper)]
        {
            let text = format!("engine = '127.0.0.1:7200'\n[reach]\nunconfined = false\n[test]\nrestrict = '{word}'\n");
            let file = temper_config_shell::parse(text.as_bytes(), temper_config_shell::Shape::WorkerAlone, &facts)
                .expect("test file")
                .file;
            assert_eq!(
                check_with(&file, false, || panic!("a test answer replaces the probe")),
                Start::Unavailable(answer)
            );
        }
    }
}
