//! Count limits for fixtures pinned to the stock catalogue, not to capacity.

pub(crate) fn stock_counts() -> (u64, u64) {
    static COUNTS: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
    *COUNTS.get_or_init(|| {
        let llm = jig_protocol_config::Llm { endpoints: Box::new([]), models: Box::new([]), providers: Box::new([]) };
        let stock = super::stock::defaults(&llm, 128);
        (
            u64::try_from(stock.charters.len()).expect("stock charter count"),
            u64::try_from(stock.rules.ceiling.delegation.kinds.len()).expect("stock executor count"),
        )
    })
}
