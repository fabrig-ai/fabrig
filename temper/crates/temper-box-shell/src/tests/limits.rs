use skein_lib::Writer;
use temper_service::limits;

type Renderer = fn(&mut Writer) -> Result<(), skein_lib::Overflow>;

#[test]
fn the_pages_limits_are_what_the_tables_render() {
    let pages: [(&str, Renderer); 2] = [("limits", limits::reference), ("limits-engine", limits::engine_reference)];
    for (name, render) in pages {
        let mut measured = Writer::new(temper_docs::PAGE_BYTES);
        render(&mut measured).expect("limits page fits PAGE_BYTES");
        let mut out = Writer::new(measured.written());
        render(&mut out).expect("limits page fits its measured length");
        let rendered = String::from_utf8(out.finish().into_vec()).expect("reference UTF-8");
        assert!(rendered.len() <= temper_docs::PAGE_BYTES, "{name}: {} bytes", rendered.len());
        render(&mut Writer::new(rendered.len() - 1)).expect_err("one byte short");
        super::reference_matches(name, &rendered);
    }
}
