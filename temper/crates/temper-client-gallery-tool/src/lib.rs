//! Static browser pages from real client states (client/web/gallery.md).
use skein_lib::Queue;
use skein_ui::{DrawingKind, Role, scene::Scene};
use skein_ui_web::{Look, mapping::Primary, page::Page};
use std::fmt::{self, Write};
use std::{
    fs,
    path::{Path, PathBuf},
};
use temper_client_shell_web::FILES;
pub use temper_client_shell_web::STYLESHEETS;

mod cli;
pub use cli::{TABLE, main};
mod driver;
mod needs;
pub mod samples;
#[cfg(test)]
mod tests;
mod worlds;
pub use samples::Sample;

// The box at 420 pixels, with a phone's 16 pixels each side (client/pages/README.md).
const NARROW: u16 = 388;

#[derive(Debug)]
pub enum Refusal {
    NoCheckout { start: PathBuf },
    MissingAsset { path: PathBuf },
    NotGallery { out: PathBuf },
    Bundle(skein_ui_bundle::Refusal),
    Io { path: PathBuf },
}
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCheckout { start } => write!(
                f,
                "no {} in {} or above it: run it inside the repository's checkout",
                STYLESHEETS[0],
                start.display()
            ),
            Self::MissingAsset { path } => write!(f, "missing bundle asset: {}", path.display()),
            Self::NotGallery { .. } | Self::Bundle(_) | Self::Io { .. } => write!(f, "{self:?}"),
        }
    }
}

/// Finds the nearest checkout at or above `start` (client/web/gallery.md, 1).
/// # Errors
/// Refuses when no ancestor, including `start`, holds the first stylesheet.
pub fn checkout(start: &Path) -> Result<PathBuf, Refusal> {
    start
        .ancestors()
        .find(|dir| dir.join(STYLESHEETS[0]).is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| Refusal::NoCheckout { start: start.to_owned() })
}

/// Prints every state's page, the bundle and the index into `out`, using assets from `root`.
/// # Errors
/// Refuses missing assets, an existing directory without index.html, or a bundle or filesystem failure.
pub fn print(root: &Path, out: &Path) -> Result<(), Refusal> {
    print_with(root, out, |_, _| {})
}
/// Prints the gallery, visiting each written page's semantic tree without rebuilding it.
/// # Errors
/// Refuses the same failures as [`print`].
pub fn print_with(root: &Path, out: &Path, mut visit: impl FnMut(&Sample, &skein_ui::Tree)) -> Result<(), Refusal> {
    let stylesheets = STYLESHEETS.map(|path| root.join(path));
    for path in &stylesheets {
        if !path.is_file() {
            return Err(Refusal::MissingAsset { path: path.clone() });
        }
    }
    let files = root.join(FILES);
    if !files.is_dir() {
        return Err(Refusal::MissingAsset { path: files });
    }
    replace_gallery(out)?;
    let inputs = skein_ui_bundle::Inputs {
        // Prints are opened as files, so no compressed form is read.
        gzip: false,
        title: None,
        placeholder: None,
        name: "temper_client_shell_web".to_owned(),
        prefix: "/bundle/".to_owned(),
        stylesheets: Vec::from(stylesheets),
        pictures: vec![],
        page: None,
        files: Some(files),
        noscript: "temper needs WebAssembly and scripts.".to_owned(),
    };
    let digest = match skein_ui_bundle::bundle(
        &inputs,
        &skein_ui_bundle::Glue { js: vec![], wasm: vec![], snippets: vec![] },
        &out.join("bundle"),
    ) {
        Ok(digest) => digest,
        Err(why) => return Err(Refusal::Bundle(why)),
    };
    let samples = samples::samples();
    let mut inputs = ViewInputs::new();
    let limits = *inputs.limits();
    for sample in &samples {
        let (html, view) = page_with(sample, &digest, inputs);
        write(&out.join(format!("{}.html", sample.name)), &html)?;
        visit(sample, view.tree());
        inputs = ViewInputs::from_view(view, limits);
    }
    write(&out.join("index.html"), &index(&samples))
}
// Replace only an owned print, whole (client/web/gallery.md, 1).
fn replace_gallery(out: &Path) -> Result<(), Refusal> {
    if out.exists() {
        if !out.join("index.html").is_file() {
            return Err(Refusal::NotGallery { out: out.to_owned() });
        }
        if fs::remove_dir_all(out).is_err() {
            return Err(Refusal::Io { path: out.to_owned() });
        }
    }
    if fs::create_dir_all(out).is_err() {
        return Err(Refusal::Io { path: out.to_owned() });
    }
    Ok(())
}
fn write(path: &Path, bytes: &str) -> Result<(), Refusal> {
    match fs::write(path, bytes) {
        Ok(()) => Ok(()),
        Err(_) => Err(Refusal::Io { path: path.to_owned() }),
    }
}
fn draw(kind: DrawingKind, data: &[u8], width: u16, height: u16, scene: &mut Scene) -> bool {
    temper_client_view::paths::draw_any(kind, data, width, height, scene)
}

/// The same browser view construction used by pages and semantic tests.
#[must_use]
pub fn view(sample: &Sample) -> temper_client_view::View {
    let (view, _, _) = built(sample);
    view
}
/// Shipped browser words and bounds shared by a gallery catalogue walk (client/web/gallery.md, 2).
pub struct ViewInputs {
    limits: temper_client_domain::Limits,
    words: temper_client_view::words::Words,
    bounds: temper_client_view::Limits,
}
impl ViewInputs {
    #[must_use]
    pub fn new() -> Self {
        let limits = driver::limits();
        let words = temper_client_view::words::Words::english(
            temper_client_protocol_wire::FORGE,
            limits.client.domain.text,
            temper_client_view::words::Shell::Browser,
        )
        .expect("shipped browser words");
        let bounds = temper_client_view::Limits::of(&limits, &words).expect("shipped view bounds");
        Self { limits, words, bounds }
    }
    /// Reuse a completed view's owned words for the next sample, without cloning the phrasebook.
    #[must_use]
    pub fn from_view(view: temper_client_view::View, limits: temper_client_domain::Limits) -> Self {
        let bounds = *view.limits();
        Self { limits, bounds, words: view.into_words() }
    }
    #[must_use]
    pub const fn limits(&self) -> &temper_client_domain::Limits {
        &self.limits
    }
}
impl Default for ViewInputs {
    fn default() -> Self {
        Self::new()
    }
}
fn built(sample: &Sample) -> (temper_client_view::View, temper_client_view::Limits, Vec<skein_ui::Patch>) {
    built_with(sample, ViewInputs::new())
}
fn built_with(
    sample: &Sample,
    inputs: ViewInputs,
) -> (temper_client_view::View, temper_client_view::Limits, Vec<skein_ui::Patch>) {
    built_root(sample, inputs, &samples::domain(sample))
}
/// Build a sample's view and browser patches over its already-stepped root.
#[must_use]
pub fn built_root(
    sample: &Sample,
    inputs: ViewInputs,
    root: &temper_client_domain::Domain,
) -> (temper_client_view::View, temper_client_view::Limits, Vec<skein_ui::Patch>) {
    let ViewInputs { limits, words, bounds } = inputs;
    let mut view = temper_client_view::View::with_sign_in(
        &bounds,
        &limits,
        words,
        temper_client_protocol_wire::FORGE,
        temper_client_view::sign_in::Ways {
            google: sample.then == samples::Then::GoogleSignIn,
            origin: Some(Box::from(b"https://temper.example.com".as_slice())),
        },
    );
    let mut forge_sign_in = temper_client_view::forge_sign_in::Forges::new();
    forge_sign_in.read("3 forgejo http://127.0.0.1:8368 owned");
    view.forge_sign_in(forge_sign_in);
    let mut patches = Queue::with_capacity(bounds.tree.patches);
    temper_client_view::build(&mut view, root, sample.now(), &mut patches);
    let mut collected = Vec::new();
    for _ in 0..patches.len() {
        collected.push(patches.pop().expect("queued patch"));
    }
    (view, bounds, collected)
}
/// One state's page, a whole HTML document.
#[must_use]
pub fn page(sample: &Sample, digest: &skein_ui_bundle::Digest) -> String {
    page_with(sample, digest, ViewInputs::new()).0
}
#[expect(clippy::too_many_lines, reason = "This print keeps the page and its narrow scenes together.")]
fn page_with(
    sample: &Sample,
    digest: &skein_ui_bundle::Digest,
    inputs: ViewInputs,
) -> (String, temper_client_view::View) {
    let root = samples::domain(sample);
    let night = if root.pages().look().night.on() { " data-night" } else { "" };
    let (mut view, bounds, collected) = built_root(sample, inputs, &root);
    let mut page = Page::new(
        Look {
            names: &[temper_client_view::look::NAMES],
            pictures: &[],
            components: &[],
            elements: temper_client_view::look::ELEMENTS,
            decorative_text: temper_client_view::look::DECORATIVE_TEXT,
            button_labels: temper_client_view::look::BUTTON_LABELS,
            wrapped_disclosure_names: &[],
            draw,
        },
        &bounds.tree,
        b"temper",
        Primary::Control,
    );
    let mut ops = Vec::new();
    page.apply(&collected, &mut ops);
    for node in view.tree().nodes() {
        if node.drawing.as_ref().is_some_and(|drawing| drawing.kind == temper_client_view::paths::KIND)
            || node.styles.as_slice().contains(&temper_client_view::look::WAY_RAIL_FIGURE)
        {
            page.resized(node.id, 720, 0, &mut ops);
        }
    }
    let links = page.links().to_vec();
    for node in links {
        if let Some(href) = temper_client_view::href(&mut view, node, root.pages().me(root.client())) {
            page.set_href(node, &href, &mut ops);
        }
    }
    if let Some(name) = sample.open_menu()
        && let Some(node) = view.tree().nodes().iter().find(|n| n.role == Role::Menu && n.name.as_deref() == Some(name))
    {
        let _act = page.act(skein_ui_web::page::Event::Click { node: node.id, modifier: false }, &mut ops);
    }
    if sample.name == "chat-work-reading" || sample.name == "agent-work" {
        let log = view.tree().nodes().iter().find(|node| node.role == Role::Log).expect("conversation log");
        let _act = page
            .act(skein_ui_web::page::Event::Scrolled { node: log.id, top: 100, height: 1000, viewport: 200 }, &mut ops);
    }
    let title = escape(&skein_ui_web::title::text(&heading(view.tree()), b"temper"));
    let mut html = page.html().replacen("<div", "<div id=\"app\"", 1).replace("<dialog ", "<dialog open ");
    let open_stop = match sample.name {
        "how-card" => Some(b"review".as_slice()),
        "how-rules-card" => Some(b"you (if protocol core)".as_slice()),
        _ => None,
    };
    if let Some(name) = open_stop {
        // Gallery pages have no browser host. Open the stop's native disclosure for this print.
        let stop = view
            .tree()
            .nodes()
            .iter()
            .find(|node| {
                node.styles.as_slice().contains(&temper_client_view::look::WAY_RAIL_DISCLOSURE)
                    && node.name.as_deref() == Some(name)
            })
            .expect("gallery card disclosure");
        let closed = format!("<details data-node=\"{}\"", stop.id.0);
        let opened = format!("<details open data-node=\"{}\"", stop.id.0);
        html = html.replacen(&closed, &opened, 1);
    }
    let mut has_narrow = false;
    for node in view.tree().nodes() {
        let Some(drawing) = node.drawing.as_ref().filter(|drawing| drawing.kind == temper_client_view::paths::KIND)
        else {
            continue;
        };
        let mut scene = Scene::new(&bounds.tree);
        if !draw(drawing.kind, &drawing.data, NARROW, 0, &mut scene) || scene.refused() {
            continue;
        }
        let attribute = format!("data-node=\"{}\"", node.id.0);
        if let Some(start) = html.find(&attribute)
            && let Some(end) = html[start..].find("</svg>")
        {
            let mut svg = skein_ui_web::svg::draw(
                &scene,
                &[temper_client_view::look::NAMES],
                NARROW,
                0,
                &format!("temper-gallery-narrow-{}", node.id.0),
            );
            svg.set("data-gallery-narrow", "");
            html.insert_str(start + end + "</svg>".len(), &skein_ui_web::dom::print(&svg));
            has_narrow = true;
        }
    }
    if let Some(name) = sample.open_disclosure() {
        for node in view.tree().nodes() {
            if node.role == Role::Disclosure && node.name.as_deref() == Some(name) {
                let attribute = format!("data-node=\"{}\"", node.id.0);
                html = html.replacen(&attribute, &format!("{attribute} open"), 1);
                break;
            }
        }
    }
    for op in &ops {
        if let skein_ui_web::page::Op::Focus { node } = op {
            let attribute = format!("data-node=\"{}\"", node.0);
            html = html.replacen(&attribute, &format!("{attribute} autofocus"), 1);
        }
    }
    if sample.name == "goal-landed-open" {
        html = html.replace("class=\"temper-goal-landed-fold\"", "open class=\"temper-goal-landed-fold\"");
    }
    let mut styles = String::new();
    for file in ["skein-ui.css", "temper.css", "task-pages.css"] {
        write!(styles, "<link rel=\"stylesheet\" href=\"bundle/{digest}/{file}\">").expect("write string");
    }
    if has_narrow {
        styles.push_str(concat!(
            "<style>\n",
            "@media (max-width: 760px) { #app .temper-ways-path[data-drawn] > svg:not([data-gallery-narrow]) { display: none; } }\n",
            "@media (min-width: 761px) { #app .temper-ways-path[data-drawn] > svg[data-gallery-narrow] { display: none; } }\n",
            "</style>",
        ));
    }
    if open_stop.is_some() {
        styles.push_str(concat!(
            "<style>#app .temper-way-rail-figure > .temper-way-rail-stops:has(details[open]) { ",
            "position: static; width: auto; height: auto; margin: 0; overflow: visible; clip-path: none; white-space: normal; } ",
            "#app .temper-way-rail-stops:has(details[open]) > li:not(:has(details[open])) { display: none; }</style>"
        ));
    }
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"{night}><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\"><title>{title}</title>{styles}</head><body>{html}</body></html>\n"
    );
    (html, view)
}
fn heading(tree: &skein_ui::Tree) -> Vec<u8> {
    let nodes = tree.nodes();
    for (index, node) in nodes.iter().enumerate() {
        if node.role == Role::Main {
            if node.styles.as_slice().contains(&temper_client_view::look::CHATS_PAGE) {
                return b"Chats".to_vec();
            }
            if node.styles.as_slice().contains(&temper_client_view::look::WELCOME) {
                return "Welcome · first run".as_bytes().to_vec();
            }
            let end = index + usize::try_from(node.size).expect("main subtree");
            for (offset, heading) in nodes[index..end].iter().enumerate() {
                if heading.role == (Role::Heading { level: 1 }) {
                    let start = index + offset;
                    let end = start + usize::try_from(heading.size).expect("heading subtree");
                    let mut result = Vec::new();
                    for node in &nodes[start..end] {
                        for run in &node.text {
                            result.extend_from_slice(&run.text);
                        }
                    }
                    return result;
                }
            }
        }
    }
    Vec::new()
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
#[must_use]
pub fn index(samples: &[Sample]) -> String {
    let mut html = String::from(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1, viewport-fit=cover\"><title>temper gallery</title></head><body><h1>temper gallery</h1><ul>\n",
    );
    for sample in samples {
        write!(html, "<li><a href=\"{0}.html\">{0}</a>", sample.name).expect("write string");
        if let Some(mockup) = samples::mockup(sample) {
            write!(html, " <span>{}</span>", escape(&mockup)).expect("write string");
        }
        html.push_str("</li>\n");
    }
    html.push_str("</ul></body></html>\n");
    html
}
