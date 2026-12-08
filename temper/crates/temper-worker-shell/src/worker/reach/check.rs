//! Probe after stock preflight and before taking work (domain/worker/reach.md, 8–10).
use skein_io::kernel::Unenforced;

pub(in crate::worker) fn check(
    prepared: bool,
    probe: impl FnOnce() -> Result<(), Unenforced>,
) -> Result<(), Unenforced> {
    if prepared { probe() } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_preparation_gates_the_probe_and_the_probe_can_refuse() {
        assert_eq!(check(false, || panic!("a preparation failure needs no probe")), Ok(()));
        let mut probes = 0;
        assert_eq!(
            check(true, || {
                probes += 1;
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(probes, 1);
        assert_eq!(check(true, || Err(Unenforced::Disabled)), Err(Unenforced::Disabled));
    }
}
