use crate::render::{decode_entities, find_heading_open, strip_tags, Kind};
use markdown2pdf::config::ConfigSource;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn filename(slug: &str) -> String {
    let slug = slug.replace(['"', '/', '\\'], "");
    let lower = slug.to_ascii_lowercase();
    if lower.ends_with(".pdf") {
        slug
    } else if let Some((stem, _)) = slug.rsplit_once('.') {
        if stem.is_empty() {
            format!("{slug}.pdf")
        } else {
            format!("{stem}.pdf")
        }
    } else {
        format!("{slug}.pdf")
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn render(kind: Kind, title: &str, slug: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    render_with_media(kind, title, slug, body, None)
}

pub fn render_with_media(
    kind: Kind,
    title: &str,
    slug: &str,
    body: &[u8],
    media_root: Option<&Path>,
) -> Result<Vec<u8>, String> {
    match kind {
        Kind::Pdf => Ok(body.to_vec()),
        Kind::File => Err("this file type cannot be exported as PDF".into()),
        Kind::Image => render_image(title, slug, body),
        Kind::Markdown | Kind::Html | Kind::Text => {
            let markdown = to_markdown(kind, title, body);
            bytes_from_markdown(&markdown, title, media_root)
        }
    }
}

fn bytes_from_markdown(
    markdown: &str,
    title: &str,
    image_root: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let fallback;
    let confined_root = match image_root {
        Some(path) => path,
        None => {
            // Always supply an image_root so markdown2pdf never falls back to
            // unconfined relative path reads against the process CWD.
            fallback = std::env::temp_dir().join(format!("gist-no-media-{}", nanoid::nanoid!(12)));
            &fallback
        }
    };
    let cfg = config_toml(title, confined_root);
    markdown2pdf::parse_into_bytes(markdown.to_string(), ConfigSource::Embedded(&cfg), None)
        .map_err(|e| e.to_string())
}

fn config_toml(title: &str, image_root: &Path) -> String {
    format!(
        r#"
theme = "github"

[metadata]
title = {title}
creator = "gist"

[page]
size = "A4"
orientation = "portrait"
margins = {{ top = 20.0, right = 18.0, bottom = 20.0, left = 18.0 }}

[toc]
enabled = false

[security]
allow_remote_images = false
allow_absolute_image_paths = false
image_root = {root}
"#,
        title = toml_string(title),
        root = toml_string(&image_root.display().to_string()),
    )
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => out.push(' '),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn to_markdown(kind: Kind, title: &str, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    match kind {
        Kind::Markdown => text.into_owned(),
        Kind::Html => html_to_markdown(title, &text),
        Kind::Text => {
            let fence = backtick_fence(&text);
            format!("# {}\n\n{fence}\n{text}\n{fence}\n", heading_text(title))
        }
        _ => format!("# {}\n", heading_text(title)),
    }
}

fn backtick_fence(s: &str) -> String {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for b in s.bytes() {
        if b == b'`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    "`".repeat(max_run.max(2) + 1)
}

fn heading_text(s: &str) -> String {
    s.replace(['\n', '\r', '#'], " ").trim().to_string()
}

fn html_to_markdown(title: &str, html: &str) -> String {
    let html = img_tags_to_markdown(html);
    let mut out = String::new();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    let mut saw_h1 = false;
    while let Some((start, level)) = find_heading_open(&lower, i, 6) {
        out.push_str(&html_chunk_to_md(&html[i..start]));
        let Some(open_end) = html[start..].find('>').map(|n| start + n) else {
            break;
        };
        let close_pat = format!("</h{level}");
        let search_from = open_end + 1;
        let Some(close_rel) = lower[search_from..].find(&close_pat) else {
            break;
        };
        let close_start = search_from + close_rel;
        let Some(close_end_rel) = html[close_start..].find('>') else {
            break;
        };
        let close_end = close_start + close_end_rel + 1;
        let inner = strip_tags(&html[open_end + 1..close_start]);
        let text = decode_entities(&inner);
        let text = heading_text(text.trim());
        if !text.is_empty() {
            if level == 1 {
                saw_h1 = true;
            }
            out.push_str("\n\n");
            out.push_str(&"#".repeat(level as usize));
            out.push(' ');
            out.push_str(&text);
            out.push_str("\n\n");
        }
        i = close_end;
    }
    out.push_str(&html_chunk_to_md(&html[i..]));
    let out = out.trim().to_string();
    if saw_h1 || out.starts_with('#') {
        out
    } else if out.is_empty() {
        format!("# {}\n", heading_text(title))
    } else {
        format!("# {}\n\n{}\n", heading_text(title), out)
    }
}

fn img_tags_to_markdown(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < bytes.len() {
        let is_img = lower[i..].starts_with("<img")
            && bytes
                .get(i + 4)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/' || *b == b'>');
        if is_img {
            if let Some(rel_end) = html[i..].find('>') {
                let end = i + rel_end + 1;
                if let Some(src) = html_attr(&html[i..end], "src") {
                    let alt = html_attr(&html[i..end], "alt").unwrap_or("");
                    let alt = alt.replace(['[', ']', '\n', '\r'], " ");
                    out.push_str("\n\n![");
                    out.push_str(alt.trim());
                    out.push_str("](");
                    out.push_str(src.trim());
                    out.push_str(")\n\n");
                }
                i = end;
                continue;
            }
        }
        let ch = html[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn html_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let key = format!("{name}=");
    let mut from = 0;
    while let Some(rel) = lower[from..].find(&key) {
        let at = from + rel;
        let boundary = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        if !boundary {
            from = at + 1;
            continue;
        }
        let mut i = at + key.len();
        let bytes = tag.as_bytes();
        if i >= bytes.len() {
            return None;
        }
        let quote = bytes[i];
        if quote == b'"' || quote == b'\'' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            return Some(&tag[start..i]);
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
            i += 1;
        }
        return Some(&tag[start..i]);
    }
    None
}

fn html_chunk_to_md(s: &str) -> String {
    let mut t = s.replace("<br>", "\n");
    t = t.replace("<br/>", "\n");
    t = t.replace("<br />", "\n");
    t = t.replace("<BR>", "\n");
    t = t.replace("<p>", "\n\n");
    t = t.replace("</p>", "\n");
    t = t.replace("<P>", "\n\n");
    t = t.replace("</P>", "\n");
    t = t.replace("<li>", "\n- ");
    t = t.replace("<LI>", "\n- ");
    t = t.replace("</li>", "");
    t = t.replace("<pre>", "\n```\n");
    t = t.replace("</pre>", "\n```\n");
    t = t.replace("<PRE>", "\n```\n");
    t = t.replace("</PRE>", "\n```\n");
    decode_entities(&strip_tags(&t))
}

fn render_image(title: &str, slug: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    let ext = image_ext(slug);
    let dir: PathBuf = std::env::temp_dir().join(format!("gist-pdf-{}", nanoid::nanoid!(8)));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("image{ext}");
    let img = dir.join(&name);
    let result = (|| {
        let mut f = fs::File::create(&img).map_err(|e| e.to_string())?;
        f.write_all(body).map_err(|e| e.to_string())?;
        f.flush().map_err(|e| e.to_string())?;
        let md = format!("# {}\n\n![]({name})\n", heading_text(title));
        bytes_from_markdown(&md, title, Some(&dir))
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}

fn image_ext(slug: &str) -> &'static str {
    match slug.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
        Some(ref e) if e == "png" => ".png",
        Some(ref e) if e == "jpg" || e == "jpeg" => ".jpg",
        Some(ref e) if e == "gif" => ".gif",
        Some(ref e) if e == "webp" => ".webp",
        _ => ".png",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_pdf_is_document_with_outline() {
        let md = "# Design\n\nIntro paragraph.\n\n## Plan\n\nMore text.\n\n### Risks\n\nNone.\n";
        let pdf = render(Kind::Markdown, "Design", "design.md", md.as_bytes()).expect("pdf");
        assert!(pdf.starts_with(b"%PDF"), "not a PDF");
        let plain = inflate_pdf_streams(&pdf);
        assert!(plain.contains("/Outlines"), "expected a native PDF outline");
        assert!(plain.contains("/Title"));
        assert!(!plain.to_ascii_lowercase().contains("logout"));
    }

    fn inflate_pdf_streams(bytes: &[u8]) -> String {
        use flate2::read::ZlibDecoder;
        use std::io::Read;
        let mut plain = bytes.to_vec();
        let mut i = 0;
        while i + 6 < bytes.len() {
            let Some(rel) = bytes[i..].windows(6).position(|w| w == b"stream") else {
                break;
            };
            let mut start = i + rel + 6;
            if bytes.get(start) == Some(&b'\r') {
                start += 1;
            }
            if bytes.get(start) == Some(&b'\n') {
                start += 1;
            }
            let Some(end_rel) = bytes[start..].windows(9).position(|w| w == b"endstream") else {
                break;
            };
            let mut blob = &bytes[start..start + end_rel];
            blob = blob
                .strip_suffix(b"\r\n")
                .or_else(|| blob.strip_suffix(b"\n"))
                .unwrap_or(blob);
            let mut dec = ZlibDecoder::new(blob);
            let mut out = Vec::new();
            if dec.read_to_end(&mut out).is_ok() {
                plain.extend_from_slice(&out);
            }
            i = start + end_rel + 9;
        }
        String::from_utf8_lossy(&plain).into_owned()
    }

    #[test]
    fn html_headings_become_markdown() {
        let md = html_to_markdown(
            "Fallback",
            "<h1>Cutover</h1><p>Hello</p><h2>Plan</h2><p>Do it.</p>",
        );
        assert!(md.contains("# Cutover"));
        assert!(md.contains("## Plan"));
        assert!(md.contains("Hello"));
        assert!(!md.contains("<h1>"));
    }

    #[test]
    fn filename_swaps_extension() {
        assert_eq!(filename("notes.md"), "notes.pdf");
        assert_eq!(filename("report.pdf"), "report.pdf");
        assert_eq!(filename("plain"), "plain.pdf");
    }

    #[test]
    fn code_and_table_export() {
        let mut md = String::from("# Notes\n\n");
        for i in 0..22 {
            md.push_str(&format!(
                "Filler paragraph {i} with enough text to push the following blocks toward a page break.\n\n"
            ));
        }
        md.push_str("```rust\n");
        for i in 0..8 {
            md.push_str(&format!("let x{i} = {i};\n"));
        }
        md.push_str("```\n\n| Col | Val |\n| --- | --- |\n");
        for i in 0..6 {
            md.push_str(&format!("| row {i} | {i} |\n"));
        }
        let pdf = render(Kind::Markdown, "Notes", "notes.md", md.as_bytes()).expect("pdf");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf.len() > 500);
        if std::env::var("GIST_DUMP_PDF").is_ok() {
            std::fs::write("/tmp/gist-keep.pdf", &pdf).unwrap();
        }
    }

    #[test]
    fn pdf_without_media_root_does_not_read_relative_files_from_cwd() {
        // Minimal valid 1x1 PNG placed in temp dir, referenced via a relative
        // path from CWD if image_root were omitted.
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let cwd = std::env::current_dir().unwrap();
        let probe = cwd.join(format!("target/gist-pdf-probe-{}.png", nanoid::nanoid!(6)));
        std::fs::create_dir_all(probe.parent().unwrap()).unwrap();
        std::fs::write(&probe, png).unwrap();
        let rel = probe
            .strip_prefix(&cwd)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let md = format!("# Test\n\n![secret]({rel})\n");
        let pdf =
            render_with_media(Kind::Markdown, "Test", "t.md", md.as_bytes(), None).expect("pdf");
        let _ = std::fs::remove_file(&probe);
        let plain = inflate_pdf_streams(&pdf);
        assert!(
            !plain.contains("/Subtype /Image"),
            "PDF must not embed files outside media_root"
        );
    }

    #[test]
    fn control_chars_in_title_and_backticks_in_text_export() {
        let pdf = render(
            Kind::Text,
            "Title\twith\x07control",
            "log.txt",
            b"before\n```\ninside\n```\nafter",
        )
        .expect("pdf");
        assert!(pdf.starts_with(b"%PDF"));
    }

    #[test]
    fn html_entities_are_not_double_decoded() {
        let md = html_to_markdown("Doc", "<p>&amp;lt;script&amp;gt;</p>");
        assert!(md.contains("&lt;script&gt;"), "{md}");
    }
}
