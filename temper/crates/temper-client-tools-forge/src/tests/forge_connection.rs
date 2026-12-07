#[test]
fn tokens_file_layout_preserves_values_and_names_only_errors() {
    use crate::forges::tokens::Tokens;
    let file = b"git git placeholder  \nwebhook_secret hook placeholder\napi api placeholder";
    let Ok(bundle) = Tokens::read(file, true) else { panic!("connect tokens") };
    let expected = temper_client_domain_forge::forge::forges::pasted_tokens(
        Some(b"api placeholder"),
        Some(b"git placeholder  "),
        Some(b"hook placeholder"),
    )
    .unwrap();
    assert!(bundle.expose() == expected.expose());
    for (file, connect, words) in [
        (b"api placeholder\nother hidden".as_slice(), true, b"tokens file line 2: unknown name".as_slice()),
        (b"api placeholder\napi hidden", true, b"tokens file line 2: a name twice"),
        (b"api placeholder\ngit", true, b"tokens file line 2: no value"),
        (b"api placeholder\ngit ", true, b"tokens file line 2: no value"),
        (b"api placeholder\n", true, b"tokens file line 2: unknown name"),
        (b"api placeholder\n\ngit hidden", true, b"tokens file line 2: unknown name"),
        (b"api placeholder", true, b"tokens file names no git"),
        (b"git placeholder", true, b"tokens file names no api"),
        (b"webhook_secret placeholder", false, b"tokens file names no token"),
    ] {
        let Err(error) = Tokens::read(file, connect) else { panic!("invalid tokens file accepted") };
        assert_eq!(error.words().as_ref(), words);
    }
}
