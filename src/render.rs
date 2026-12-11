use std::borrow::Cow;
use std::collections::HashMap;

use pulldown_cmark::{
    html, CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

use crate::highlight;
use crate::store::fold_latin;

pub enum View {
    Html(Rendered),
    Binary,
}

#[derive(Clone, Debug, Default)]
pub struct Rendered {
    pub html: String,
    pub toc: Vec<TocItem>,
    pub has_mermaid: bool,
    pub has_code: bool,
}

impl Rendered {
    pub fn simple(html: String) -> Self {
        Self {
            html,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct TocItem {
    pub level: u8,
    pub id: String,
    pub text: String,
}

pub fn view_kind(content_type: &str, slug: &str) -> Kind {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("markdown") || slug.ends_with(".md") || slug.ends_with(".markdown") {
        return Kind::Markdown;
    }
    if ct.contains("html") || slug.ends_with(".html") || slug.ends_with(".htm") {
        return Kind::Html;
    }
    if ct.starts_with("image/") {
        return Kind::Image;
    }
    if ct.starts_with("text/")
        || ct.contains("json")
        || ct.contains("xml")
        || ct.contains("yaml")
        || ct.contains("csv")
        || matches!(
            ext(slug),
            "txt"
                | "json"
                | "xml"
                | "yml"
                | "yaml"
                | "csv"
                | "toml"
                | "rs"
                | "py"
                | "ts"
                | "js"
                | "sh"
                | "log"
        )
    {
        return Kind::Text;
    }
    if ct == "application/pdf" || slug.ends_with(".pdf") {
        return Kind::Pdf;
    }
    Kind::File
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    Html,
    Text,
    Image,
    Pdf,
    File,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Markdown => "Markdown",
            Kind::Html => "HTML",
            Kind::Text => "Text",
            Kind::Image => "Image",
            Kind::Pdf => "PDF",
            Kind::File => "File",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Kind::Markdown => "MD",
            Kind::Html => "HTML",
            Kind::Text => "TXT",
            Kind::Image => "IMG",
            Kind::Pdf => "PDF",
            Kind::File => "FILE",
        }
    }

    pub fn filter_key(self) -> &'static str {
        match self {
            Kind::Markdown => "md",
            Kind::Html => "html",
            Kind::Text => "text",
            Kind::Image => "image",
            Kind::Pdf => "pdf",
            Kind::File => "file",
        }
    }

    pub fn from_filter(s: &str) -> Option<Self> {
        match s {
            "md" | "markdown" => Some(Kind::Markdown),
            "html" => Some(Kind::Html),
            "text" | "txt" => Some(Kind::Text),
            "image" | "img" => Some(Kind::Image),
            "pdf" => Some(Kind::Pdf),
            "file" => Some(Kind::File),
            _ => None,
        }
    }

    pub const FILTERS: [Kind; 6] = [
        Kind::Markdown,
        Kind::Html,
        Kind::Text,
        Kind::Image,
        Kind::Pdf,
        Kind::File,
    ];
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn render_body(kind: Kind, body: &[u8]) -> View {
    render_document(kind, body, None)
}

/// `media_prefix` is `/d/{project}/{slug}/media`. Relative image, audio, and
/// video URLs in the page are rewritten onto it. Other links stay as written.
pub fn render_document(kind: Kind, body: &[u8], media_prefix: Option<&str>) -> View {
    match kind {
        Kind::Markdown => View::Html(render_markdown(
            &String::from_utf8_lossy(body),
            media_prefix,
        )),
        Kind::Html => {
            let text = String::from_utf8_lossy(body);
            let html = postprocess_svgs(wrap_tables(sanitize(&text, media_prefix)));
            let (html, toc) = extract_html_toc(html);
            let has_mermaid =
                html.contains("class=\"mermaid\"") || html.contains("class='mermaid'");
            View::Html(Rendered {
                html,
                toc,
                has_mermaid,
                ..Rendered::default()
            })
        }
        Kind::Text => {
            let text = esc(&String::from_utf8_lossy(body));
            View::Html(Rendered::simple(format!(
                "<pre class=\"plain\">{text}</pre>"
            )))
        }
        Kind::Image | Kind::Pdf | Kind::File => View::Binary,
    }
}

fn md_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options.insert(Options::ENABLE_DEFINITION_LIST);
    options
}

fn render_markdown(text: &str, media_prefix: Option<&str>) -> Rendered {
    let (prepared, svgs) = extract_markdown_svgs(text);
    let events: Vec<Event> = Parser::new_ext(&prepared, md_options()).collect();
    let (events, toc, has_mermaid, has_code) = rewrite(events);
    let mut html_out = String::new();
    html::push_html(&mut html_out, events.into_iter());
    let html_out = restore_markdown_svgs(html_out, &svgs);
    Rendered {
        html: postprocess_svgs(wrap_tables(sanitize(&html_out, media_prefix))),
        toc,
        has_mermaid,
        has_code,
    }
}

/// Extract raw `<svg ...>...</svg>` blocks outside fenced code blocks before
/// CommonMark parsing so blank lines and indentation inside multi-line SVGs
/// are not split into indented code blocks.
fn extract_markdown_svgs(md: &str) -> (String, Vec<String>) {
    let lower = md.to_ascii_lowercase();
    if !lower.contains("<svg") {
        return (md.to_string(), Vec::new());
    }
    let mut out = String::with_capacity(md.len());
    let mut svgs = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut i = 0;
    while i < md.len() {
        let line_end = md[i..].find('\n').map(|n| i + n + 1).unwrap_or(md.len());
        let line = &md[i..line_end];
        let trimmed = line.trim_start();

        if let Some((fc, flen)) = fence {
            let run = trimmed.chars().take_while(|&c| c == fc).count();
            if run >= flen && trimmed[run * fc.len_utf8()..].trim().is_empty() {
                fence = None;
            }
            out.push_str(line);
            i = line_end;
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fc = trimmed.chars().next().unwrap();
            let run = trimmed.chars().take_while(|&c| c == fc).count();
            fence = Some((fc, run));
            out.push_str(line);
            i = line_end;
            continue;
        }

        let leading_ws = line.len() - trimmed.len();
        let start = i + leading_ws;
        if leading_ws < 4 && is_tag_open(&lower, start, "svg") {
            if let Some(block_end) = find_svg_block_end(md, &lower, start) {
                let idx = svgs.len();
                svgs.push(md[start..block_end].to_string());
                out.push_str(&format!("\n<div data-gist-svg=\"{idx}\"></div>\n"));
                i = block_end;
                // Consume trailing whitespace on the closing `</svg>` line.
                while i < md.len() && matches!(md.as_bytes()[i], b' ' | b'\t' | b'\r') {
                    i += 1;
                }
                if i < md.len() && md.as_bytes()[i] == b'\n' {
                    i += 1;
                }
                continue;
            }
        }

        out.push_str(line);
        i = line_end;
    }
    (out, svgs)
}

fn find_svg_block_end(html: &str, lower: &str, start: usize) -> Option<usize> {
    let open_end = find_tag_end(html, start)?;
    let self_close = html[start..=open_end]
        .trim_end_matches('>')
        .trim_end()
        .ends_with('/');
    if self_close {
        return Some(open_end + 1);
    }
    let mut depth: usize = 1;
    let mut scan = open_end + 1;
    while scan < html.len() && depth > 0 {
        let next_lt = html[scan..].find('<').map(|n| scan + n)?;
        if is_tag_open(lower, next_lt, "svg") {
            let end = find_tag_end(html, next_lt)?;
            if !html[next_lt..=end]
                .trim_end_matches('>')
                .trim_end()
                .ends_with('/')
            {
                depth += 1;
            }
            scan = end + 1;
        } else if is_tag_close(lower, next_lt, "svg") {
            let end = find_tag_end(html, next_lt)?;
            depth -= 1;
            scan = end + 1;
        } else {
            scan = next_lt + 1;
        }
    }
    if depth == 0 {
        Some(scan)
    } else {
        None
    }
}

fn restore_markdown_svgs(mut html: String, svgs: &[String]) -> String {
    for (idx, svg) in svgs.iter().enumerate() {
        let token = format!("<div data-gist-svg=\"{idx}\"></div>");
        html = html.replacen(&token, svg, 1);
    }
    html
}

fn rewrite<'a>(mut events: Vec<Event<'a>>) -> (Vec<Event<'a>>, Vec<TocItem>, bool, bool) {
    let mut toc = Vec::new();
    let mut used_ids: HashMap<String, u32> = HashMap::new();
    let mut has_mermaid = false;
    let mut has_code = false;
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => {
                let level = *level;
                let mut id = id.clone();
                let classes = classes.clone();
                let attrs = attrs.clone();
                let mut text = String::new();
                let mut j = i + 1;
                while j < events.len() {
                    match &events[j] {
                        Event::End(TagEnd::Heading(_)) => break,
                        Event::Text(t) | Event::Code(t) => text.push_str(t),
                        _ => {}
                    }
                    j += 1;
                }
                let raw_id = id
                    .take()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| slugify(&text));
                let id_str = unique_id(&mut used_ids, raw_id);
                if !text.trim().is_empty() {
                    toc.push(TocItem {
                        level: heading_level(level),
                        id: id_str.clone(),
                        text: text.trim().to_string(),
                    });
                }
                events[i] = Event::Start(Tag::Heading {
                    level,
                    id: Some(CowStr::from(id_str)),
                    classes,
                    attrs,
                });
                i = j.saturating_add(1);
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                let mut j = i + 1;
                while j < events.len() {
                    match &events[j] {
                        Event::End(TagEnd::CodeBlock) => break,
                        Event::Text(t) => code.push_str(t),
                        _ => {}
                    }
                    j += 1;
                }
                let lang = fence_lang(&info);
                let html = if is_mermaid(&lang) {
                    has_mermaid = true;
                    mermaid_html(&code)
                } else {
                    has_code = true;
                    highlight::code_html(&lang, &code)
                };
                events.splice(i..=j, std::iter::once(Event::Html(html.into())));
                i += 1;
            }
            _ => i += 1,
        }
    }
    (events, toc, has_mermaid, has_code)
}

fn fence_lang(info: &str) -> String {
    info.split(|c: char| c == ',' || c.is_whitespace())
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn is_mermaid(lang: &str) -> bool {
    matches!(lang, "mermaid" | "mmd")
}

fn mermaid_html(code: &str) -> String {
    format!(
        "<div class=\"mermaid-wrap\"><pre class=\"mermaid\">{}</pre></div>\n",
        esc(code.trim())
    )
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn slugify(s: &str) -> String {
    let folded = fold_latin(s);
    let mut out = String::new();
    let mut dash = false;
    for c in folded.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if c.is_alphanumeric() {
            for x in c.to_lowercase() {
                out.push(x);
            }
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "section".into()
    } else {
        out
    }
}

fn unique_id(used: &mut HashMap<String, u32>, id: String) -> String {
    let n = used.entry(id.clone()).or_insert(0);
    *n += 1;
    if *n == 1 {
        id
    } else {
        format!("{id}-{}", *n - 1)
    }
}

const SVG_TAGS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "title",
    "desc",
    "marker",
    "pattern",
    "mask",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "filter",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "path",
    "text",
    "tspan",
    "textPath",
];

const SVG_COMMON_ATTRS: &[&str] = &[
    "xmlns",
    "viewBox",
    "preserveAspectRatio",
    "width",
    "height",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "dx",
    "dy",
    "d",
    "points",
    "transform",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "opacity",
    "color",
    "vector-effect",
    "paint-order",
    "shape-rendering",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "letter-spacing",
    "word-spacing",
    "text-anchor",
    "dominant-baseline",
    "alignment-baseline",
    "text-decoration",
    "textLength",
    "lengthAdjust",
    "writing-mode",
    "marker-start",
    "marker-mid",
    "marker-end",
    "clip-path",
    "clip-rule",
    "mask",
    "filter",
    "role",
    "aria-label",
    "aria-labelledby",
    "aria-describedby",
    "aria-hidden",
    "focusable",
    "pathLength",
    "data-motion-item",
    "data-step",
    "data-motion-decorative",
    "data-motion-primitive",
];

fn is_svg_local_fragment_only(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find("url(") {
        let after = &rest[pos + 4..];
        let Some(end) = after.find(')') else {
            return false;
        };
        let inner = after[..end].trim().trim_matches(['"', '\'']).trim();
        if !inner.starts_with('#') || inner.len() < 2 {
            return false;
        }
        rest = &after[end + 1..];
    }
    true
}

fn sanitize(html: &str, media_prefix: Option<&str>) -> String {
    let stripped = strip_head_and_outer_titles(html);
    let mut builder = ammonia::Builder::default();
    builder
        .add_clean_content_tags(["foreignObject", "noscript"])
        .add_tags([
            "div",
            "main",
            "header",
            "footer",
            "article",
            "button",
            "input",
            "section",
            "aside",
            "nav",
            "video",
            "audio",
            "source",
            "picture",
            "figure",
            "figcaption",
        ])
        .add_tags(SVG_TAGS.iter().copied())
        .add_generic_attributes(["class", "id"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes(
            "button",
            [
                "type",
                "disabled",
                "data-motion-action",
                "aria-pressed",
                "aria-label",
            ],
        )
        .add_tag_attributes(
            "span",
            [
                "data-motion-status",
                "data-motion-status-visible",
                "data-motion-step-label",
                "role",
                "aria-live",
                "aria-atomic",
                "aria-hidden",
            ],
        )
        .add_tag_attributes(
            "p",
            [
                "data-motion-status",
                "data-motion-status-visible",
                "role",
                "aria-live",
                "aria-atomic",
                "aria-hidden",
            ],
        )
        .add_tag_attributes("th", ["style"])
        .add_tag_attributes("td", ["style"])
        .add_tag_attributes("img", ["srcset"])
        .add_tag_attributes(
            "video",
            [
                "src",
                "poster",
                "controls",
                "loop",
                "muted",
                "playsinline",
                "preload",
                "width",
                "height",
            ],
        )
        .add_tag_attributes("audio", ["src", "controls", "loop", "muted", "preload"])
        .add_tag_attributes(
            "source",
            ["src", "type", "srcset", "media", "width", "height"],
        )
        .filter_style_properties(["text-align"].into_iter().collect())
        .id_prefix(Some(""));

    for container in ["main", "section", "div", "article", "figure"] {
        builder.add_tag_attributes(
            container,
            [
                "data-motion-root",
                "data-motion-mode",
                "data-step-count",
                "data-step-current",
                "data-frame",
                "data-static-frame",
                "data-motion-controls",
                "role",
                "aria-label",
                "aria-hidden",
                "hidden",
            ],
        );
    }

    for &tag in SVG_TAGS {
        builder.add_tag_attributes(tag, SVG_COMMON_ATTRS.iter().copied());
    }
    builder
        .add_tag_attributes(
            "marker",
            [
                "markerWidth",
                "markerHeight",
                "refX",
                "refY",
                "orient",
                "markerUnits",
            ],
        )
        .add_tag_attributes(
            "pattern",
            [
                "patternUnits",
                "patternContentUnits",
                "patternTransform",
                "href",
            ],
        )
        .add_tag_attributes(
            "linearGradient",
            ["gradientUnits", "gradientTransform", "spreadMethod", "href"],
        )
        .add_tag_attributes(
            "radialGradient",
            [
                "fx",
                "fy",
                "fr",
                "gradientUnits",
                "gradientTransform",
                "spreadMethod",
                "href",
            ],
        )
        .add_tag_attributes("stop", ["offset", "stop-color", "stop-opacity"])
        .add_tag_attributes("clipPath", ["clipPathUnits"])
        .add_tag_attributes("mask", ["maskUnits", "maskContentUnits"])
        .add_tag_attributes(
            "filter",
            [
                "filterUnits",
                "primitiveUnits",
                "color-interpolation-filters",
            ],
        )
        .add_tag_attributes(
            "feTurbulence",
            [
                "type",
                "baseFrequency",
                "numOctaves",
                "seed",
                "stitchTiles",
                "result",
            ],
        )
        .add_tag_attributes(
            "feDisplacementMap",
            [
                "in",
                "in2",
                "scale",
                "xChannelSelector",
                "yChannelSelector",
                "result",
            ],
        )
        .add_tag_attributes(
            "feGaussianBlur",
            ["in", "stdDeviation", "edgeMode", "result"],
        )
        .add_tag_attributes("feOffset", ["in", "dx", "dy", "result"])
        .add_tag_attributes("feFlood", ["flood-color", "flood-opacity", "result"])
        .add_tag_attributes(
            "feComposite",
            ["in", "in2", "operator", "k1", "k2", "k3", "k4", "result"],
        )
        .add_tag_attributes("feBlend", ["in", "in2", "mode", "result"])
        .add_tag_attributes("feColorMatrix", ["in", "type", "values", "result"])
        .add_tag_attributes(
            "feDropShadow",
            [
                "dx",
                "dy",
                "stdDeviation",
                "flood-color",
                "flood-opacity",
                "result",
            ],
        )
        .add_tag_attributes("feMergeNode", ["in"])
        .add_tag_attributes("use", ["href"])
        .add_tag_attributes(
            "textPath",
            ["href", "startOffset", "method", "spacing", "side"],
        );

    let prefix = media_prefix.map(str::to_string);
    builder.attribute_filter(move |element, attribute, value| {
        // SVG href attributes may only reference local fragment ids (`#...`).
        if attribute == "href"
            && matches!(
                element,
                "use" | "pattern" | "linearGradient" | "radialGradient" | "textPath"
            )
        {
            let trimmed = value.trim();
            return if trimmed.starts_with('#') && trimmed.len() > 1 {
                Some(Cow::Borrowed(value))
            } else {
                None
            };
        }
        // SVG paint/reference attributes may only use local `url(#...)` refs.
        if matches!(
            attribute,
            "fill"
                | "stroke"
                | "clip-path"
                | "mask"
                | "filter"
                | "marker-start"
                | "marker-mid"
                | "marker-end"
        ) && !is_svg_local_fragment_only(value)
        {
            return None;
        }
        if let Some(ref prefix) = prefix {
            let rewrite = matches!(
                (element, attribute),
                ("img", "src" | "srcset")
                    | ("video", "src" | "poster")
                    | ("audio", "src")
                    | ("source", "src" | "srcset")
                    | ("a", "href")
            );
            if rewrite {
                if attribute == "srcset" {
                    return Some(Cow::Owned(crate::media::rewrite_srcset(value, prefix)));
                }
                if let Some(next) = crate::media::rewrite_media_ref(value, prefix) {
                    return Some(Cow::Owned(next));
                }
            }
        }
        Some(Cow::Borrowed(value))
    });
    builder.clean(&stripped).to_string()
}

/// Remove `<head>...</head>` and any `<title>...</title>` outside `<svg>` so
/// HTML page titles do not leak into rendered content while `<svg><title>` is
/// preserved for accessibility and diagram commenting.
fn strip_head_and_outer_titles(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    if !lower.contains("<head") && !lower.contains("<title") {
        return html.to_string();
    }
    let bytes = lower.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let mut svg_depth: usize = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if is_tag_open(&lower, i, "svg") {
                let end = find_tag_end(html, i).unwrap_or(html.len() - 1);
                if !html[i..=end]
                    .trim_end_matches('>')
                    .trim_end()
                    .ends_with('/')
                {
                    svg_depth += 1;
                }
                out.push_str(&html[i..=end]);
                i = end + 1;
                continue;
            }
            if is_tag_close(&lower, i, "svg") {
                let end = find_tag_end(html, i).unwrap_or(html.len() - 1);
                svg_depth = svg_depth.saturating_sub(1);
                out.push_str(&html[i..=end]);
                i = end + 1;
                continue;
            }
            if svg_depth == 0 {
                if is_tag_open(&lower, i, "head") {
                    if let Some(close) = find_close_tag(&lower, i + 5, "head") {
                        i = close;
                        continue;
                    }
                }
                if is_tag_open(&lower, i, "title") {
                    if let Some(close) = find_close_tag(&lower, i + 6, "title") {
                        i = close;
                        continue;
                    }
                }
            }
        }
        let next = html[i + 1..]
            .find('<')
            .map(|n| i + 1 + n)
            .unwrap_or(html.len());
        out.push_str(&html[i..next]);
        i = next;
    }
    out
}

fn is_tag_open(lower: &str, pos: usize, name: &str) -> bool {
    let rest = &lower[pos..];
    let Some(after) = rest.strip_prefix('<').and_then(|s| s.strip_prefix(name)) else {
        return false;
    };
    matches!(
        after.as_bytes().first(),
        Some(b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')
    )
}

fn is_tag_close(lower: &str, pos: usize, name: &str) -> bool {
    let rest = &lower[pos..];
    let Some(after) = rest.strip_prefix("</").and_then(|s| s.strip_prefix(name)) else {
        return false;
    };
    matches!(
        after.as_bytes().first(),
        Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
    )
}

fn find_tag_end(html: &str, from: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut i = from;
    let mut quote = 0u8;
    while i < bytes.len() {
        let c = bytes[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_close_tag(lower: &str, from: usize, name: &str) -> Option<usize> {
    let needle = format!("</{name}");
    let mut pos = from;
    while let Some(rel) = lower[pos..].find(&needle) {
        let idx = pos + rel;
        let after = idx + needle.len();
        if matches!(
            lower.as_bytes().get(after),
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
        ) {
            return find_tag_end(lower, after).map(|end| end + 1);
        }
        pos = after;
    }
    None
}

/// Namespace internal SVG ids (`<defs>`, `<marker>`, `<pattern>`, `<title>`, etc.)
/// per `<svg>` block so multiple inline diagrams in one document never collide,
/// and wrap diagram SVGs in `.diagram-wrap` for zoom/pan/comment.
fn postprocess_svgs(html: String) -> String {
    let lower = html.to_ascii_lowercase();
    if !lower.contains("<svg") {
        return html;
    }
    let mut out = String::with_capacity(html.len() + 128);
    let mut i = 0;
    let mut svg_index: usize = 0;
    while i < html.len() {
        let Some(rel) = lower[i..].find("<svg") else {
            out.push_str(&html[i..]);
            break;
        };
        let start = i + rel;
        if !is_tag_open(&lower, start, "svg") {
            out.push_str(&html[i..start + 4]);
            i = start + 4;
            continue;
        }
        out.push_str(&html[i..start]);
        let Some(open_end) = find_tag_end(&html, start) else {
            out.push_str(&html[start..]);
            break;
        };
        let self_close = html[start..=open_end]
            .trim_end_matches('>')
            .trim_end()
            .ends_with('/');
        let block_end = if self_close {
            open_end + 1
        } else {
            let mut depth: usize = 1;
            let mut scan = open_end + 1;
            while scan < html.len() && depth > 0 {
                let Some(next_lt) = html[scan..].find('<').map(|n| scan + n) else {
                    scan = html.len();
                    break;
                };
                if is_tag_open(&lower, next_lt, "svg") {
                    let end = find_tag_end(&html, next_lt).unwrap_or(html.len() - 1);
                    if !html[next_lt..=end]
                        .trim_end_matches('>')
                        .trim_end()
                        .ends_with('/')
                    {
                        depth += 1;
                    }
                    scan = end + 1;
                } else if is_tag_close(&lower, next_lt, "svg") {
                    let end = find_tag_end(&html, next_lt).unwrap_or(html.len() - 1);
                    depth -= 1;
                    scan = end + 1;
                } else {
                    scan = next_lt + 1;
                }
            }
            scan
        };

        svg_index += 1;
        let svg_block = &html[start..block_end];
        let open_tag = &html[start..=open_end];
        let prefix = format!("svg-{svg_index}-");
        let namespaced = namespace_svg_ids(svg_block, &prefix);

        if is_diagram_svg(open_tag) {
            let title = extract_svg_title(svg_block, open_tag);
            if let Some(title) = title {
                out.push_str(&format!(
                    "<div class=\"diagram-wrap\" data-diagram-title=\"{}\">{}</div>",
                    esc(&title),
                    namespaced
                ));
            } else {
                out.push_str("<div class=\"diagram-wrap\">");
                out.push_str(&namespaced);
                out.push_str("</div>");
            }
        } else {
            out.push_str(&namespaced);
        }
        i = block_end;
    }
    out
}

fn is_diagram_svg(open_tag: &str) -> bool {
    if let Some(vb) = svg_attr_value(open_tag, "viewBox") {
        let nums: Vec<f64> = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums[2] >= 120.0 {
            return true;
        }
    }
    if let Some(w) = svg_attr_value(open_tag, "width") {
        let trimmed = w.trim().trim_end_matches("px");
        if !trimmed.ends_with('%') {
            if let Ok(n) = trimmed.parse::<f64>() {
                if n >= 120.0 {
                    return true;
                }
            }
        }
    }
    if let Some(role) = svg_attr_value(open_tag, "role") {
        if role.trim().eq_ignore_ascii_case("img") {
            return true;
        }
    }
    false
}

fn extract_svg_title(svg_block: &str, open_tag: &str) -> Option<String> {
    let lower = svg_block.to_ascii_lowercase();
    if let Some(rel) = lower.find("<title") {
        if is_tag_open(&lower, rel, "title") {
            if let Some(open_end) = find_tag_end(svg_block, rel) {
                if let Some(close_rel) = lower[open_end + 1..].find("</title") {
                    let raw = &svg_block[open_end + 1..open_end + 1 + close_rel];
                    let text = normalize_ws(&decode_entities(&strip_tags(raw)));
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
        }
    }
    if let Some(label) = svg_attr_value(open_tag, "aria-label") {
        let text = normalize_ws(&decode_entities(&label));
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn svg_attr_value(open_tag: &str, wanted: &str) -> Option<String> {
    let bytes = open_tag.as_bytes();
    let mut i = 0;
    if bytes.get(i) == Some(&b'<') {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/'
    {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &open_tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = None;
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let vs = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                val = Some(&open_tag[vs..i]);
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                val = Some(&open_tag[vs..i]);
            }
        }
        if name.eq_ignore_ascii_case(wanted) {
            return val.map(str::to_string);
        }
    }
    None
}

fn namespace_svg_ids(svg_block: &str, prefix: &str) -> String {
    use std::collections::HashSet;
    let mut ids: HashSet<String> = HashSet::new();
    let mut scan = 0;
    while scan < svg_block.len() {
        let Some(rel) = svg_block[scan..].find('<') else {
            break;
        };
        let start = scan + rel;
        let Some(end) = find_tag_end(svg_block, start) else {
            break;
        };
        let tag = &svg_block[start..=end];
        if !tag.starts_with("</") && !tag.starts_with("<!") {
            if let Some(id) = svg_attr_value(tag, "id") {
                let id = id.trim();
                if !id.is_empty() {
                    ids.insert(id.to_string());
                }
            }
        }
        scan = end + 1;
    }
    if ids.is_empty() {
        return svg_block.to_string();
    }

    let mut out = String::with_capacity(svg_block.len() + ids.len() * prefix.len() * 2);
    let mut pos = 0;
    while pos < svg_block.len() {
        let Some(rel) = svg_block[pos..].find('<') else {
            out.push_str(&svg_block[pos..]);
            break;
        };
        let start = pos + rel;
        out.push_str(&svg_block[pos..start]);
        let Some(end) = find_tag_end(svg_block, start) else {
            out.push_str(&svg_block[start..]);
            break;
        };
        let tag = &svg_block[start..=end];
        if tag.starts_with("</") || tag.starts_with("<!") {
            out.push_str(tag);
        } else {
            out.push_str(&rewrite_svg_tag_ids(tag, prefix, &ids));
        }
        pos = end + 1;
    }
    out
}

fn rewrite_svg_tag_ids(tag: &str, prefix: &str, ids: &std::collections::HashSet<String>) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len() + 32);
    let mut i = 0;
    if bytes.get(i) == Some(&b'<') {
        i += 1;
    }
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/'
    {
        i += 1;
    }
    out.push_str(&tag[..i]);

    while i < bytes.len() {
        let ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&tag[ws_start..i]);
        if i >= bytes.len() || bytes[i] == b'>' || bytes[i] == b'/' {
            out.push_str(&tag[i..]);
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &tag[name_start..i];
        out.push_str(name);
        let eq_ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            out.push_str(&tag[eq_ws_start..i]);
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&tag[eq_ws_start..i]);
        let (quote_ch, val_start, val_end, after) =
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                let vs = i + 1;
                let mut ve = vs;
                while ve < bytes.len() && bytes[ve] != q {
                    ve += 1;
                }
                let next = if ve < bytes.len() { ve + 1 } else { ve };
                (Some(q as char), vs, ve, next)
            } else {
                let vs = i;
                let mut ve = vs;
                while ve < bytes.len() && !bytes[ve].is_ascii_whitespace() && bytes[ve] != b'>' {
                    ve += 1;
                }
                (None, vs, ve, ve)
            };
        let raw_val = &tag[val_start..val_end];
        let new_val = if name.eq_ignore_ascii_case("id") {
            let trimmed = raw_val.trim();
            if ids.contains(trimmed) {
                format!("{prefix}{trimmed}")
            } else {
                raw_val.to_string()
            }
        } else if name.eq_ignore_ascii_case("href") {
            let trimmed = raw_val.trim();
            if let Some(target) = trimmed.strip_prefix('#') {
                if ids.contains(target) {
                    format!("#{prefix}{target}")
                } else {
                    raw_val.to_string()
                }
            } else {
                raw_val.to_string()
            }
        } else if name.eq_ignore_ascii_case("aria-labelledby")
            || name.eq_ignore_ascii_case("aria-describedby")
        {
            raw_val
                .split_whitespace()
                .map(|tok| {
                    if ids.contains(tok) {
                        format!("{prefix}{tok}")
                    } else {
                        tok.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        } else if raw_val.contains("url(") || raw_val.contains("URL(") {
            rewrite_url_refs(raw_val, prefix, ids)
        } else {
            raw_val.to_string()
        };

        if let Some(q) = quote_ch {
            out.push(q);
            out.push_str(&new_val);
            out.push(q);
        } else {
            out.push_str(&new_val);
        }
        i = after;
    }
    out
}

fn rewrite_url_refs(value: &str, prefix: &str, ids: &std::collections::HashSet<String>) -> String {
    let lower = value.to_ascii_lowercase();
    let mut out = String::with_capacity(value.len() + 16);
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("url(") {
        let start = pos + rel;
        out.push_str(&value[pos..start + 4]);
        let after = start + 4;
        let Some(end_rel) = value[after..].find(')') else {
            out.push_str(&value[after..]);
            return out;
        };
        let inner = &value[after..after + end_rel];
        let trimmed = inner.trim();
        let (q, unquoted) =
            if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
                || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
            {
                (
                    Some(trimmed.as_bytes()[0] as char),
                    &trimmed[1..trimmed.len() - 1],
                )
            } else {
                (None, trimmed)
            };
        if let Some(target) = unquoted.trim().strip_prefix('#') {
            if ids.contains(target) {
                if let Some(q) = q {
                    out.push(q);
                    out.push('#');
                    out.push_str(prefix);
                    out.push_str(target);
                    out.push(q);
                } else {
                    out.push('#');
                    out.push_str(prefix);
                    out.push_str(target);
                }
            } else {
                out.push_str(inner);
            }
        } else {
            out.push_str(inner);
        }
        out.push(')');
        pos = after + end_rel + 1;
    }
    out.push_str(&value[pos..]);
    out
}

fn extract_html_toc(html: String) -> (String, Vec<TocItem>) {
    let mut toc = Vec::new();
    let mut used_ids: HashMap<String, u32> = HashMap::new();
    let mut out = String::with_capacity(html.len() + 64);
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some((start, level)) = find_heading_open(&lower, i, 4) {
        out.push_str(&html[i..start]);
        let Some(open_end) = html[start..].find('>').map(|n| start + n) else {
            out.push_str(&html[start..]);
            return (out, toc);
        };
        let close_pat = format!("</h{level}");
        let search_from = open_end + 1;
        let Some(close_rel) = lower[search_from..].find(&close_pat) else {
            out.push_str(&html[start..]);
            return (out, toc);
        };
        let close_start = search_from + close_rel;
        let Some(close_end_rel) = html[close_start..].find('>') else {
            out.push_str(&html[start..]);
            return (out, toc);
        };
        let close_end = close_start + close_end_rel + 1;
        let open_tag = &html[start..=open_end];
        let inner = &html[open_end + 1..close_start];
        let text = decode_entities(&strip_tags(inner));
        let text = text.trim();
        let mut open_out = open_tag.to_string();
        if !text.is_empty() {
            let id_str = if let Some(existing) = attr_id(open_tag) {
                let n = used_ids.entry(existing.clone()).or_insert(0);
                *n += 1;
                existing
            } else {
                let id_str = unique_id(&mut used_ids, slugify(text));
                open_out = format!(
                    "{} id=\"{}\">",
                    open_tag[..open_tag.len() - 1].trim_end(),
                    esc(&id_str)
                );
                id_str
            };
            toc.push(TocItem {
                level,
                id: id_str,
                text: text.to_string(),
            });
        }
        out.push_str(&open_out);
        out.push_str(inner);
        out.push_str(&html[close_start..close_end]);
        i = close_end;
    }
    if i < html.len() {
        out.push_str(&html[i..]);
    }
    (out, toc)
}

pub fn find_heading_open(lower: &str, from: usize, max_level: u8) -> Option<(usize, u8)> {
    let bytes = lower.as_bytes();
    let max_digit = b'0' + max_level.clamp(1, 6);
    let mut i = from;
    while i + 3 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'h' {
            let n = bytes[i + 2];
            if n >= b'1' && n <= max_digit {
                let next = bytes[i + 3];
                if next == b'>' || next.is_ascii_whitespace() {
                    return Some((i, n - b'0'));
                }
            }
        }
        i += 1;
    }
    None
}

fn attr_id(open_tag: &str) -> Option<String> {
    let lower = open_tag.to_ascii_lowercase();
    let i = lower.find("id=")?;
    if i > 0 {
        let before = lower.as_bytes()[i - 1];
        if before.is_ascii_alphanumeric() || before == b'-' || before == b'_' {
            return None;
        }
    }
    let rest = open_tag[i + 3..].trim_start();
    let id = match rest.as_bytes().first() {
        Some(q @ (b'"' | b'\'')) => {
            let q = *q as char;
            let rest = &rest[1..];
            let end = rest.find(q)?;
            rest[..end].trim()
        }
        Some(_) => {
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(rest.len());
            rest[..end].trim()
        }
        None => return None,
    };
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut quote: Option<char> = None;
    for c in s.chars() {
        if in_tag {
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '>' {
                in_tag = false;
            }
        } else if c == '<' {
            in_tag = true;
            quote = None;
        } else {
            out.push(c);
        }
    }
    out
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let decoded = if let Some(next) = rest.strip_prefix("&amp;") {
            rest = next;
            Some('&')
        } else if let Some(next) = rest.strip_prefix("&lt;") {
            rest = next;
            Some('<')
        } else if let Some(next) = rest.strip_prefix("&gt;") {
            rest = next;
            Some('>')
        } else if let Some(next) = rest.strip_prefix("&quot;") {
            rest = next;
            Some('"')
        } else if let Some(next) = rest
            .strip_prefix("&#39;")
            .or_else(|| rest.strip_prefix("&apos;"))
        {
            rest = next;
            Some('\'')
        } else if let Some(next) = rest.strip_prefix("&nbsp;") {
            rest = next;
            Some(' ')
        } else {
            None
        };
        match decoded {
            Some(c) => out.push(c),
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn wrap_tables(html: String) -> String {
    if !html.contains("<table") {
        return html;
    }
    html.replace("<table", "<div class=\"table-wrap\"><table")
        .replace("</table>", "</table></div>")
}

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn ext(slug: &str) -> &str {
    slug.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_strips_script() {
        let View::Html(html) = render_body(Kind::Markdown, b"# Hi\n\n<script>alert(1)</script>")
        else {
            panic!("expected html");
        };
        assert!(html.html.contains("<h1"));
        assert!(html.html.contains(">Hi</h1>"));
        assert!(html.html.contains("id=\"hi\""));
        assert!(!html.html.to_ascii_lowercase().contains("<script"));
        assert_eq!(html.toc.len(), 1);
        assert_eq!(html.toc[0].id, "hi");
    }

    #[test]
    fn html_is_sanitized() {
        let View::Html(html) = render_body(Kind::Html, b"<h1>Ok</h1><img src=x onerror=alert(1)>")
        else {
            panic!("expected html");
        };
        assert!(html.html.contains("<h1"));
        assert!(html.html.contains("Ok</h1>"));
        assert!(!html.html.contains("onerror"));
    }

    #[test]
    fn html_headings_become_sidebar_toc() {
        let src = r##"
<nav class="toc"><ol><li><a href="#s1">Problem</a></li></ol></nav>
<h1>WFO Cutover</h1>
<section id="s1"><h2>Problem</h2></section>
<h2 id="custom">Vault topology &amp; naming</h2>
<h3>Details</h3>
"##;
        let View::Html(out) = render_body(Kind::Html, src.as_bytes()) else {
            panic!("expected html");
        };
        assert!(
            out.html.contains("id=\"problem\"") || out.html.contains("id=\"Problem\""),
            "expected generated heading id: {}",
            out.html
        );
        let texts: Vec<&str> = out.toc.iter().map(|t| t.text.as_str()).collect();
        assert!(texts.contains(&"WFO Cutover"), "{texts:?}");
        assert!(texts.contains(&"Problem"), "{texts:?}");
        assert!(texts.contains(&"Vault topology & naming"), "{texts:?}");
        assert!(texts.contains(&"Details"), "{texts:?}");
        assert_eq!(
            out.toc
                .iter()
                .find(|t| t.text == "Vault topology & naming")
                .map(|t| t.id.as_str()),
            Some("custom")
        );
        assert!(out.toc.iter().any(|t| t.level == 2 && t.id == "problem"));
    }

    #[test]
    fn highlights_rust_and_keeps_mermaid() {
        let md = r#"
## Code

```rust
fn main() { println!("hi"); }
```

## Diagram

```mermaid
graph TD
  A --> B
```
"#;
        let View::Html(out) = render_body(Kind::Markdown, md.as_bytes()) else {
            panic!("expected html");
        };
        assert!(out.has_code);
        assert!(out.has_mermaid);
        assert!(out.html.contains("syn-code"));
        assert!(out.html.contains("class=\"mermaid\""));
        assert!(out.html.contains("A --&gt; B") || out.html.contains("A --> B"));
        assert_eq!(
            out.toc.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["code", "diagram"]
        );
    }

    #[test]
    fn tables_are_wrapped_for_mobile_scroll() {
        let md = b"| a | b |\n| --- | --- |\n| 1 | 2 |\n";
        let View::Html(out) = render_body(Kind::Markdown, md) else {
            panic!("expected html");
        };
        assert!(out.html.contains("class=\"table-wrap\""));
        assert!(out.html.contains("<table"));
        assert!(out.html.contains("</table></div>") || out.html.contains("</table>\n</div>"));
    }

    #[test]
    fn alerts_and_task_lists() {
        let md = b"> [!NOTE]\n> Hello\n\n- [x] done\n- [ ] todo\n";
        let View::Html(out) = render_body(Kind::Markdown, md) else {
            panic!("expected html");
        };
        assert!(
            out.html.contains("markdown-alert-note"),
            "missing alert class: {}",
            out.html
        );
        assert!(
            out.html.contains("checkbox"),
            "missing checkbox: {}",
            out.html
        );
    }

    #[test]
    fn duplicate_headings_get_unique_ids() {
        let View::Html(out) = render_body(Kind::Markdown, b"# Same\n\n# Same\n") else {
            panic!("expected html");
        };
        assert_eq!(out.toc[0].id, "same");
        assert_eq!(out.toc[1].id, "same-1");
    }

    #[test]
    fn vietnamese_headings_get_ascii_ids() {
        let md = "# Tiếng Việt\n\nĐường đi.\n\n## Ở nhà\n\n# Tiếng Việt\n";
        let View::Html(out) = render_body(Kind::Markdown, md.as_bytes()) else {
            panic!("expected html");
        };
        assert_eq!(out.toc[0].id, "tieng-viet");
        assert_eq!(out.toc[1].id, "o-nha");
        assert_eq!(out.toc[2].id, "tieng-viet-1");
        assert!(out.html.contains("id=\"tieng-viet\""));
        assert!(out.html.contains("id=\"o-nha\""));
        assert!(out.html.contains("Tiếng Việt"));
    }

    #[test]
    fn relative_media_is_rewritten_onto_the_document() {
        let prefix = "/d/inbox/notes.md/media";
        let md = "# Page\n\n![Hero](images/hero.png)\n\n[design](design.md)\n\n![](https://example.com/a.png)\n\n<video src=\"clip.mp4\" controls></video>\n";
        let View::Html(out) = render_document(Kind::Markdown, md.as_bytes(), Some(prefix)) else {
            panic!("expected html");
        };
        assert!(
            out.html
                .contains("src=\"/d/inbox/notes.md/media/images/hero.png\""),
            "{}",
            out.html
        );
        assert!(
            out.html.contains("https://example.com/a.png"),
            "{}",
            out.html
        );
        assert!(
            out.html.contains("href=\"design.md\""),
            "sibling doc link should stay relative: {}",
            out.html
        );
        assert!(
            out.html
                .contains("src=\"/d/inbox/notes.md/media/clip.mp4\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("controls"), "{}", out.html);

        let html = r#"<h1>Report</h1><img src="shot.png" alt="s" onerror="alert(1)"><a href="other.md">other</a>"#;
        let View::Html(out) = render_document(Kind::Html, html.as_bytes(), Some(prefix)) else {
            panic!("expected html");
        };
        assert!(out
            .html
            .contains("src=\"/d/inbox/notes.md/media/shot.png\""));
        assert!(!out.html.contains("onerror"));
        assert!(out.html.contains("href=\"other.md\""));
    }

    #[test]
    fn inline_svg_diagrams_survive_and_namespace_ids() {
        let html = r##"<!DOCTYPE html>
<html>
<head>
  <title>Page Head Title</title>
  <style>body { color: red; }</style>
</head>
<body>
  <h1>Architecture</h1>
  <svg viewBox="0 0 960 480" xmlns="http://www.w3.org/2000/svg" role="img" aria-labelledby="t1 d1">
    <title id="t1">Content site</title>
    <desc id="d1">Flow from CDN to origin.</desc>
    <defs>
      <pattern id="dots" width="22" height="22" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r="1"/></pattern>
      <marker id="arrow" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto"><polygon points="0 0, 8 3, 0 6"/></marker>
      <filter id="sketch"><feTurbulence type="fractalNoise" baseFrequency="0.02" numOctaves="3" result="n"/><feDisplacementMap in="SourceGraphic" in2="n" scale="2"/></filter>
    </defs>
    <rect width="100%" height="100%" fill="url(#dots)"/>
    <path d="M 10,10 H 100" stroke="#333" marker-end="url(#arrow)" filter="url(#sketch)"/>
    <use href="#dots"/>
  </svg>
  <svg viewBox="0 0 800 320" xmlns="http://www.w3.org/2000/svg" role="img">
    <title>Second diagram</title>
    <defs><marker id="arrow" markerWidth="8" markerHeight="6" refX="7" refY="3" orient="auto"><polygon points="0 0, 8 3, 0 6"/></marker></defs>
    <line x1="0" y1="0" x2="100" y2="0" marker-end="url(#arrow)"/>
  </svg>
  <svg viewBox="0 0 24 24" width="16" height="16"><path d="M1 1h22"/></svg>
</body>
</html>"##;
        let View::Html(out) = render_body(Kind::Html, html.as_bytes()) else {
            panic!("expected html");
        };
        assert!(!out.html.contains("Page Head Title"), "{}", out.html);
        assert!(!out.html.contains("<style"), "{}", out.html);
        assert!(out.html.contains("class=\"diagram-wrap\""), "{}", out.html);
        assert!(!out.html.contains("mermaid-wrap"), "{}", out.html);
        assert!(
            out.html.contains("data-diagram-title=\"Content site\""),
            "{}",
            out.html
        );
        assert!(
            out.html.contains("data-diagram-title=\"Second diagram\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("viewBox=\"0 0 960 480\""), "{}", out.html);
        assert!(out.html.contains("markerWidth=\"8\""), "{}", out.html);
        assert!(out.html.contains("refX=\"7\""), "{}", out.html);
        assert!(
            out.html.contains("patternUnits=\"userSpaceOnUse\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("baseFrequency=\"0.02\""), "{}", out.html);
        // IDs are namespaced per SVG block so two diagrams never collide.
        assert!(out.html.contains("id=\"svg-1-arrow\""), "{}", out.html);
        assert!(
            out.html.contains("marker-end=\"url(#svg-1-arrow)\""),
            "{}",
            out.html
        );
        assert!(
            out.html.contains("fill=\"url(#svg-1-dots)\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("href=\"#svg-1-dots\""), "{}", out.html);
        assert!(
            out.html.contains("aria-labelledby=\"svg-1-t1 svg-1-d1\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("id=\"svg-2-arrow\""), "{}", out.html);
        assert!(
            out.html.contains("marker-end=\"url(#svg-2-arrow)\""),
            "{}",
            out.html
        );
        // Small 24x24 icon without role="img" is NOT wrapped as a diagram.
        assert_eq!(
            out.html.matches("class=\"diagram-wrap\"").count(),
            2,
            "{}",
            out.html
        );
    }

    #[test]
    fn inline_svg_strips_scripts_foreign_object_and_external_refs() {
        let html = r#"<svg viewBox="0 0 400 200" onload="alert(1)">
            <script>alert(1)</script>
            <foreignObject width="100" height="100"><div>bad</div></foreignObject>
            <rect width="100" height="100" onclick="alert(2)" filter="url(https://evil.test/f.svg#x)"/>
            <use href="https://evil.test/icons.svg#a"/>
            <use href="javascript:alert(3)"/>
        </svg>"#;
        let View::Html(out) = render_body(Kind::Html, html.as_bytes()) else {
            panic!("expected html");
        };
        assert!(!out.html.contains("alert("), "{}", out.html);
        assert!(!out.html.contains("onload"), "{}", out.html);
        assert!(!out.html.contains("onclick"), "{}", out.html);
        assert!(!out.html.contains("foreignObject"), "{}", out.html);
        assert!(!out.html.contains("foreignobject"), "{}", out.html);
        assert!(!out.html.contains("evil.test"), "{}", out.html);
        assert!(!out.html.contains("javascript:"), "{}", out.html);
    }

    #[test]
    fn markdown_multiline_svg_with_blank_lines_does_not_become_code_block() {
        let md = "# Diagrams\n\n<svg viewBox=\"0 0 960 480\" role=\"img\">\n  <title>Indented Diagram</title>\n  <defs>\n    <marker id=\"arrow\" markerWidth=\"8\" markerHeight=\"6\" refX=\"7\" refY=\"3\"><polygon points=\"0 0, 8 3, 0 6\"/></marker>\n  </defs>\n\n      <rect x=\"10\" y=\"10\" width=\"100\" height=\"50\" fill=\"#fff\"/>\n\n      <path d=\"M 10,10 H 90\" marker-end=\"url(#arrow)\"/>\n</svg>\n\n```svg\n<svg viewBox=\"0 0 200 100\"><rect/></svg>\n```\n";
        let View::Html(out) = render_body(Kind::Markdown, md.as_bytes()) else {
            panic!("expected html");
        };
        assert_eq!(
            out.html.matches("class=\"diagram-wrap\"").count(),
            1,
            "{}",
            out.html
        );
        assert!(
            out.html.contains("marker-end=\"url(#svg-1-arrow)\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("<rect x=\"10\""), "{}", out.html);
        // Fenced ```svg block stays a highlighted code block, not a rendered diagram.
        assert!(out.html.contains("syn-code"), "{}", out.html);
    }

    #[test]
    fn diagram_design_motion_attributes_survive_while_script_and_noscript_strip() {
        let html = r##"<main data-motion-root data-motion-mode="step" data-step-count="2" data-step-current="2" data-frame="static">
            <svg viewBox="0 0 960 480" role="img">
                <title>Request flow</title>
                <g data-motion-item data-step="1" aria-label="Step 1"><rect width="100" height="50"/></g>
                <path data-motion-item data-step="2" data-motion-decorative pathLength="1" class="draw-path" d="M10 10 H90"/>
            </svg>
            <div data-motion-controls role="group" aria-label="Playback">
                <button type="button" data-motion-action="play" aria-pressed="false" onclick="alert(1)">Play</button>
                <span data-motion-status-visible>Step <span data-motion-step-label>2</span> of 2</span>
            </div>
            <noscript><p>JS required</p></noscript>
            <script data-diagram-controls>alert(2)</script>
        </main>"##;
        let View::Html(out) = render_body(Kind::Html, html.as_bytes()) else {
            panic!("expected html");
        };
        assert!(out.html.contains("data-motion-root"), "{}", out.html);
        assert!(out.html.contains("data-step-count=\"2\""), "{}", out.html);
        assert!(out.html.contains("data-motion-item"), "{}", out.html);
        assert!(out.html.contains("pathLength=\"1\""), "{}", out.html);
        assert!(
            out.html.contains("data-motion-action=\"play\""),
            "{}",
            out.html
        );
        assert!(out.html.contains("data-motion-step-label"), "{}", out.html);
        assert!(!out.html.contains("alert("), "{}", out.html);
        assert!(!out.html.contains("onclick"), "{}", out.html);
        assert!(!out.html.contains("JS required"), "{}", out.html);
    }
}
