//! Passage identity for comments.
//!
//! A document is a list of visible passages. Each passage keeps an id across
//! a rewrite when its text is the same or clearly the same paragraph edited.
//! Comments bind to that id, so a thread stays on the passage after `PUT`
//! replaces the file.

use serde::{Deserialize, Serialize};

use crate::render::{self, decode_entities, esc, strip_tags, Kind, Rendered, View};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Passage {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PassageFile {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub blocks: Vec<Passage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Visible passage texts, in reading order.
///
/// Markdown and HTML use the rendered top-level elements, which is the text
/// a selection in the browser actually comes from. Plain text is one passage
/// per blank-line paragraph, because the page shows those as one `<pre>`.
pub fn passage_texts(kind: Kind, source: &str, rendered_html: &str) -> Vec<String> {
    match kind {
        Kind::Text => raw_paragraphs(source)
            .into_iter()
            .map(|p| normalize(&p))
            .filter(|t| !t.is_empty())
            .collect(),
        Kind::Markdown | Kind::Html => spans(rendered_html)
            .into_iter()
            .map(|s| s.text)
            .collect(),
        Kind::Image | Kind::Pdf | Kind::File => Vec::new(),
    }
}

/// Stamp `data-block` on each passage. The id list must match [`passage_texts`].
pub fn stamp(kind: Kind, source: &str, rendered_html: &str, ids: &[String]) -> String {
    match kind {
        Kind::Text => stamp_plain(source, ids),
        Kind::Markdown | Kind::Html => stamp_html(rendered_html, ids),
        Kind::Image | Kind::Pdf | Kind::File => rendered_html.to_string(),
    }
}

pub fn render_passages(kind: Kind, body: &[u8], media_prefix: Option<&str>) -> (Rendered, Vec<String>) {
    let source = String::from_utf8_lossy(body).into_owned();
    let rendered = match render::render_document(kind, body, media_prefix) {
        View::Html(html) => html,
        View::Binary => Rendered::default(),
    };
    let texts = passage_texts(kind, &source, &rendered.html);
    (rendered, texts)
}

/// Carry ids forward. Exact text wins, in order, so two copies of the same
/// paragraph keep their own ids. A unique near-match keeps the id when a
/// passage was edited. Anything else is a new passage.
pub fn align(prev: &PassageFile, texts: &[String]) -> PassageFile {
    if prev.blocks.len() == texts.len()
        && prev.blocks.iter().zip(texts).all(|(b, t)| &b.text == t)
    {
        let mut next = prev.next;
        for block in &prev.blocks {
            if let Some(n) = block_num(&block.id) {
                next = next.max(n);
            }
        }
        return PassageFile {
            next,
            blocks: prev.blocks.clone(),
        };
    }

    let mut next = prev.next;
    for block in &prev.blocks {
        if let Some(n) = block_num(&block.id) {
            next = next.max(n);
        }
    }
    let mut used = vec![false; prev.blocks.len()];
    let mut ids: Vec<Option<String>> = vec![None; texts.len()];

    // Pass 1: exact in-order matches. Search forward with a local cursor so
    // an inserted or edited paragraph does not advance `oi` past the rest.
    let mut oi = 0;
    for (ni, text) in texts.iter().enumerate() {
        let mut j = oi;
        while j < prev.blocks.len() && (used[j] || &prev.blocks[j].text != text) {
            j += 1;
        }
        if j < prev.blocks.len() {
            ids[ni] = Some(prev.blocks[j].id.clone());
            used[j] = true;
            oi = j + 1;
        }
    }

    // Pass 2: exact out-of-order matches (e.g. moved/swapped paragraphs),
    // preferring the closest original position.
    for (ni, text) in texts.iter().enumerate() {
        if ids[ni].is_some() {
            continue;
        }
        let best_exact = prev
            .blocks
            .iter()
            .enumerate()
            .filter(|(idx, old)| !used[*idx] && &old.text == text)
            .min_by_key(|(idx, _)| (ni as isize - *idx as isize).unsigned_abs())
            .map(|(idx, _)| idx);
        if let Some(idx) = best_exact {
            ids[ni] = Some(prev.blocks[idx].id.clone());
            used[idx] = true;
        }
    }

    for (ni, text) in texts.iter().enumerate() {
        if ids[ni].is_some() {
            continue;
        }
        let mut best: Option<(usize, f32)> = None;
        let mut second = 0.0_f32;
        for (oi, old) in prev.blocks.iter().enumerate() {
            if used[oi] {
                continue;
            }
            let Some(score) = similarity(&old.text, text) else {
                continue;
            };
            let distance = (ni as isize - oi as isize).unsigned_abs() as f32;
            let adjusted = score - 0.02 * distance;
            if adjusted < 0.55 {
                continue;
            }
            if best.is_none() || adjusted > best.unwrap().1 {
                if let Some((_, s)) = best {
                    second = second.max(s);
                }
                best = Some((oi, adjusted));
            } else {
                second = second.max(adjusted);
            }
        }
        if let Some((oi, score)) = best {
            if score - second >= 0.04 {
                ids[ni] = Some(prev.blocks[oi].id.clone());
                used[oi] = true;
            }
        }
    }

    let mut blocks = Vec::with_capacity(texts.len());
    for (text, id) in texts.iter().zip(ids) {
        let id = match id {
            Some(id) => id,
            None => {
                next += 1;
                format!("b{next}")
            }
        };
        blocks.push(Passage {
            id,
            text: text.clone(),
        });
    }
    PassageFile { next, blocks }
}

pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn contains_quote(text: &str, quote: &str) -> bool {
    let quote = normalize(quote);
    !quote.is_empty() && normalize(text).contains(&quote)
}

#[derive(Debug)]
pub enum Locate<'a> {
    Found(&'a Passage),
    Ambiguous,
    Missing,
}

/// Find the passage a quote belongs to. `hint` is the block id the client
/// already had under the selection.
pub fn locate<'a>(
    blocks: &'a [Passage],
    quote: &str,
    prefix: &str,
    suffix: &str,
    hint: Option<&str>,
) -> Locate<'a> {
    let quote_n = normalize(quote);
    if quote_n.is_empty() {
        return Locate::Missing;
    }
    let hits: Vec<&Passage> = blocks
        .iter()
        .filter(|b| normalize(&b.text).contains(&quote_n))
        .collect();
    if hits.is_empty() {
        return Locate::Missing;
    }
    if hits.len() == 1 {
        return Locate::Found(hits[0]);
    }
    if let Some(id) = hint {
        if let Some(block) = hits.iter().find(|b| b.id == id) {
            return Locate::Found(block);
        }
    }
    let mut ranked: Vec<(&Passage, i32)> = hits
        .into_iter()
        .map(|b| (b, context_score(&b.text, &quote_n, prefix, suffix)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
    if ranked.len() >= 2 && ranked[0].1 > ranked[1].1 {
        return Locate::Found(ranked[0].0);
    }
    Locate::Ambiguous
}

fn context_score(text: &str, quote_n: &str, prefix: &str, suffix: &str) -> i32 {
    let text = normalize(text);
    let prefix = normalize(prefix);
    let suffix = normalize(suffix);
    let mut best = 0;
    let mut start = 0;
    while let Some(rel) = text[start..].find(quote_n) {
        let at = start + rel;
        let mut score = 1;
        if !prefix.is_empty() && text[..at].trim_end().ends_with(&prefix) {
            score += 2;
        }
        let after = at + quote_n.len();
        if !suffix.is_empty() && text[after..].trim_start().starts_with(&suffix) {
            score += 2;
        }
        best = best.max(score);
        start = after.max(start + 1);
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Matched,
    Changed,
    Moved,
    Lost,
}

impl Anchor {
    pub fn as_str(self) -> &'static str {
        match self {
            Anchor::Matched => "matched",
            Anchor::Changed => "changed",
            Anchor::Moved => "moved",
            Anchor::Lost => "lost",
        }
    }
}

#[derive(Clone, Debug)]
pub struct QuoteRef {
    pub block: Option<String>,
    pub quote: String,
    pub prefix: String,
    pub suffix: String,
}

/// Where a stored quote sits after the passages have been aligned.
/// `Moved` updates `item.block` to the passage that now contains the quote.
pub fn place(item: &mut QuoteRef, blocks: &[Passage]) -> Anchor {
    let quote = normalize(&item.quote);
    if quote.is_empty() {
        item.block = None;
        return Anchor::Lost;
    }
    if let Some(id) = item.block.clone() {
        if let Some(block) = blocks.iter().find(|b| b.id == id) {
            if contains_quote(&block.text, &quote) {
                return Anchor::Matched;
            }
            if let Locate::Found(other) =
                locate(blocks, &item.quote, &item.prefix, &item.suffix, None)
            {
                if other.id != id {
                    item.block = Some(other.id.clone());
                    return Anchor::Moved;
                }
            }
            return Anchor::Changed;
        }
    }
    match locate(blocks, &item.quote, &item.prefix, &item.suffix, None) {
        Locate::Found(block) => {
            item.block = Some(block.id.clone());
            Anchor::Moved
        }
        Locate::Ambiguous | Locate::Missing => {
            item.block = None;
            Anchor::Lost
        }
    }
}

fn block_num(id: &str) -> Option<u32> {
    id.strip_prefix('b')?.parse().ok()
}

fn similarity(a: &str, b: &str) -> Option<f32> {
    if a == b {
        return Some(1.0);
    }
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let jac = jaccard(a, b);
    let contain = containment(a, b);
    let score = jac.max(contain);
    let short = token_count(a) < 4 && token_count(b) < 4;
    if short && contain < 0.8 {
        return None;
    }
    if score >= 0.55 {
        Some(score)
    } else {
        None
    }
}

fn token_count(s: &str) -> usize {
    s.split_whitespace().count()
}

fn jaccard(a: &str, b: &str) -> f32 {
    use std::collections::HashSet;
    let ta: HashSet<&str> = a.split_whitespace().collect();
    let tb: HashSet<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count();
    let union = ta.union(&tb).count();
    inter as f32 / union as f32
}

fn containment(a: &str, b: &str) -> f32 {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.chars().count() < 12 {
        return 0.0;
    }
    if long.contains(short) {
        short.len() as f32 / long.len() as f32
    } else {
        0.0
    }
}

fn raw_paragraphs(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in source.split_inclusive('\n') {
        if line.trim().is_empty() {
            if !cur.trim().is_empty() {
                out.push(cur.trim_end_matches(['\n', '\r']).to_string());
                cur.clear();
            }
        } else {
            cur.push_str(line);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim_end_matches(['\n', '\r']).to_string());
    }
    out
}

fn stamp_plain(source: &str, ids: &[String]) -> String {
    let paras = raw_paragraphs(source);
    if paras.len() != ids.len() {
        return format!("<pre class=\"plain\">{}</pre>", esc(source));
    }
    let mut out = String::from("<pre class=\"plain\">");
    for (i, (para, id)) in paras.iter().zip(ids).enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&format!(
            "<span class=\"g-block\" data-block=\"{}\">{}</span>",
            esc(id),
            esc(para)
        ));
    }
    out.push_str("</pre>");
    out
}

fn stamp_html(html: &str, ids: &[String]) -> String {
    let parts = spans(html);
    if parts.len() != ids.len() {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len() + ids.len() * 40);
    let mut cursor = 0;
    for (part, id) in parts.iter().zip(ids) {
        out.push_str(&html[cursor..part.start]);
        out.push_str(&stamp_one(&html[part.start..part.end], id));
        cursor = part.end;
    }
    out.push_str(&html[cursor..]);
    out
}

fn stamp_one(fragment: &str, id: &str) -> String {
    let trimmed = fragment.trim_start();
    let lead = fragment.len() - trimmed.len();
    if !trimmed.starts_with('<') {
        return format!(
            "{}<span class=\"g-block\" data-block=\"{}\">{}</span>",
            &fragment[..lead],
            esc(id),
            trimmed
        );
    }
    let Some(gt) = find_gt(trimmed, 0) else {
        return fragment.to_string();
    };
    let open = &trimmed[..=gt];
    let rest = &trimmed[gt + 1..];
    let mut stamped = open.to_string();
    if find_attr_span(&stamped, "data-block").is_none() {
        let attr = format!(" data-block=\"{}\"", esc(id));
        if let Some(slash) = stamped.strip_suffix("/>") {
            stamped = format!("{slash}{attr}/>");
        } else if let Some(head) = stamped.strip_suffix('>') {
            stamped = format!("{head}{attr}>");
        }
    }
    if let Some((val_start, val_end, _quote)) = find_attr_span(&stamped, "class") {
        let existing = &stamped[val_start..val_end];
        if !existing.split_whitespace().any(|c| c == "g-block") {
            let mut next = String::with_capacity(stamped.len() + 8);
            next.push_str(&stamped[..val_start]);
            next.push_str("g-block");
            if !existing.is_empty() {
                next.push(' ');
            }
            next.push_str(&stamped[val_start..]);
            stamped = next;
        }
    } else if let Some(head) = stamped.strip_suffix('>') {
        let (head, close) = if let Some(h) = head.strip_suffix('/') {
            (h, "/>")
        } else {
            (head, ">")
        };
        stamped = format!("{head} class=\"g-block\"{close}");
    }
    format!("{}{stamped}{rest}", &fragment[..lead])
}

/// Find an attribute's value byte range `(start, end, quote)` inside an opening HTML tag,
/// skipping quoted values so substrings inside other attributes are never matched.
fn find_attr_span(open_tag: &str, wanted: &str) -> Option<(usize, usize, Option<u8>)> {
    let bytes = open_tag.as_bytes();
    let mut i = 0;
    if bytes.get(i) == Some(&b'<') {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len()
        && !bytes[i].is_ascii_whitespace()
        && bytes[i] != b'>'
        && bytes[i] != b'/'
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
        let mut val_span = None;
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
                val_span = Some((vs, i, Some(q)));
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                val_span = Some((vs, i, None));
            }
        }
        if name.eq_ignore_ascii_case(wanted) {
            return val_span.or(Some((name_start, name_start, None)));
        }
    }
    None
}

fn spans(html: &str) -> Vec<Span> {
    let bytes = html.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] != b'<' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            let text = normalize(&decode_entities(&html[start..i]));
            if !text.is_empty() {
                out.push(Span {
                    start,
                    end: i,
                    text,
                });
            }
            continue;
        }
        if html[i..].starts_with("<!--") {
            if let Some(rel) = html[i + 4..].find("-->") {
                i = i + 4 + rel + 3;
                continue;
            }
            break;
        }
        let start = i;
        let Some(gt) = find_gt(html, i) else {
            break;
        };
        let open = &html[i..=gt];
        let name = tag_name(open);
        let self_close = is_void(&name) || open.trim_end_matches('>').trim_end().ends_with('/');
        if name.is_empty() {
            i = gt + 1;
            continue;
        }
        if self_close {
            out.push(span_for(html, start, gt + 1, &name));
            i = gt + 1;
            continue;
        }
        let mut depth = 1;
        i = gt + 1;
        while i < bytes.len() && depth > 0 {
            if bytes[i] != b'<' {
                i += 1;
                continue;
            }
            if html[i..].starts_with("<!--") {
                if let Some(rel) = html[i + 4..].find("-->") {
                    i = i + 4 + rel + 3;
                    continue;
                }
                break;
            }
            let Some(inner_gt) = find_gt(html, i) else {
                break;
            };
            let inner = &html[i..=inner_gt];
            let inner_name = tag_name(inner);
            let inner_close = inner.starts_with("</");
            let inner_self = is_void(&inner_name)
                || inner.trim_end_matches('>').trim_end().ends_with('/');
            if inner_close {
                depth -= 1;
            } else if !inner_self && !inner_name.is_empty() {
                depth += 1;
            }
            i = inner_gt + 1;
        }
        out.push(span_for(html, start, i, &name));
    }
    out
}

fn span_for(html: &str, start: usize, end: usize, name: &str) -> Span {
    let fragment = &html[start..end];
    let visible = normalize(&decode_entities(&strip_tags(fragment)));
    let text = if !visible.is_empty() {
        visible
    } else if let Some(label) = media_label(fragment) {
        label
    } else if name.is_empty() {
        "text".to_string()
    } else {
        name.to_string()
    };
    Span { start, end, text }
}

/// Label for an image/audio/video block that has no surrounding visible text,
/// using `alt` when present or the `src` filename as fallback.
fn media_label(fragment: &str) -> Option<String> {
    let bytes = fragment.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let Some(gt) = find_gt(fragment, i) else {
            break;
        };
        let tag = &fragment[i..=gt];
        let tname = tag_name(tag);
        if tname == "div" {
            if let Some((s, e, _)) = find_attr_span(tag, "data-diagram-title") {
                let title = normalize(&decode_entities(&tag[s..e]));
                if !title.is_empty() {
                    return Some(title);
                }
            }
        }
        if tname == "svg" {
            if let Some((s, e, _)) = find_attr_span(tag, "aria-label") {
                let label = normalize(&decode_entities(&tag[s..e]));
                if !label.is_empty() {
                    return Some(label);
                }
            }
            return Some("diagram".to_string());
        }
        if matches!(tname.as_str(), "img" | "video" | "audio") {
            if let Some((s, e, _)) = find_attr_span(tag, "alt") {
                let alt = normalize(&decode_entities(&tag[s..e]));
                if !alt.is_empty() {
                    return Some(alt);
                }
            }
            if let Some((s, e, _)) = find_attr_span(tag, "src") {
                let src = decode_entities(&tag[s..e]);
                let no_q = src.split(['?', '#']).next().unwrap_or(&src);
                let file = no_q.rsplit('/').next().unwrap_or(no_q).trim();
                if !file.is_empty() {
                    return Some(file.to_string());
                }
            }
        }
        i = gt + 1;
    }
    None
}

fn find_gt(s: &str, from: usize) -> Option<usize> {
    let bytes = s.as_bytes();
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

fn tag_name(tag: &str) -> String {
    let s = tag.trim_start_matches('<').trim_start_matches('/');
    s.chars()
        .skip_while(|c| c.is_ascii_whitespace())
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "source"
            | "track"
            | "wbr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_edit_keeps_the_passage_id() {
        let first = align(
            &PassageFile::default(),
            &[
                "The screenshots are 1600×1000.".into(),
                "Ship it Friday.".into(),
            ],
        );
        assert_eq!(first.blocks[0].id, "b1");
        assert_eq!(first.blocks[1].id, "b2");
        let second = align(
            &first,
            &[
                "The screenshots are 1920×1080.".into(),
                "Ship it Friday.".into(),
            ],
        );
        assert_eq!(second.blocks[0].id, "b1");
        assert_eq!(second.blocks[1].id, "b2");
        let third = align(
            &second,
            &[
                "The screenshots are 1920×1080.".into(),
                "A completely different closing.".into(),
            ],
        );
        assert_eq!(third.blocks[0].id, "b1");
        assert_ne!(third.blocks[1].id, "b2");
        assert_eq!(third.blocks[1].id, "b3");
    }

    #[test]
    fn swapped_paragraphs_keep_their_ids() {
        let first = align(
            &PassageFile::default(),
            &["Alpha passage here.".into(), "Beta passage here.".into()],
        );
        let swapped = align(
            &first,
            &["Beta passage here.".into(), "Alpha passage here.".into()],
        );
        assert_eq!(swapped.blocks[0].id, "b2");
        assert_eq!(swapped.blocks[1].id, "b1");
    }

    #[test]
    fn quote_stays_when_the_words_move() {
        let blocks = vec![
            Passage {
                id: "b1".into(),
                text: "Intro.".into(),
            },
            Passage {
                id: "b2".into(),
                text: "The screenshots are 1600×1000 today.".into(),
            },
        ];
        let mut item = QuoteRef {
            block: Some("b9".into()),
            quote: "1600×1000".into(),
            prefix: "are ".into(),
            suffix: " today".into(),
        };
        assert_eq!(place(&mut item, &blocks), Anchor::Moved);
        assert_eq!(item.block.as_deref(), Some("b2"));
    }

    #[test]
    fn edited_passage_keeps_the_thread_when_the_quote_is_gone() {
        let blocks = vec![Passage {
            id: "b1".into(),
            text: "The screenshots are 1920×1080.".into(),
        }];
        let mut item = QuoteRef {
            block: Some("b1".into()),
            quote: "1600×1000".into(),
            prefix: String::new(),
            suffix: String::new(),
        };
        assert_eq!(place(&mut item, &blocks), Anchor::Changed);
        assert_eq!(item.block.as_deref(), Some("b1"));
    }

    #[test]
    fn markdown_stamps_one_id_per_rendered_passage() {
        let src = "\
# Title

The screenshots are 1600×1000.

## Next

- one
- two

> a quoted line

```
fn main() {}
```

| a | b |
| - | - |
| 1 | 2 |

---
";
        let (rendered, texts) = render_passages(Kind::Markdown, src.as_bytes(), None);
        assert!(
            !texts.is_empty(),
            "no passages in {}",
            rendered.html
        );
        let file = align(&PassageFile::default(), &texts);
        let stamped = stamp(
            Kind::Markdown,
            src,
            &rendered.html,
            &file.blocks.iter().map(|b| b.id.clone()).collect::<Vec<_>>(),
        );
        let found = stamped.matches("data-block=").count();
        assert_eq!(
            found,
            texts.len(),
            "stamped {found} of {} in {stamped}",
            texts.len()
        );
        assert!(stamped.contains("data-block=\"b1\""));
        assert!(texts.iter().any(|t| t.contains("1600×1000")));
    }

    #[test]
    fn html_scanner_keeps_nested_elements_together() {
        let html = "<div class=\"code-block\"><pre>fn main() {}</pre></div>\n<hr />\n<p>Hi <em>there</em></p>";
        let parts = spans(html);
        assert_eq!(parts.len(), 3, "{parts:?} from {html}");
        assert!(parts[0].text.contains("fn main()"));
        assert_eq!(parts[1].text, "hr");
        assert_eq!(parts[2].text, "Hi there");
        let ids = vec!["b1".into(), "b2".into(), "b3".into()];
        let stamped = stamp_html(html, &ids);
        assert_eq!(stamped.matches("data-block=").count(), 3);
        assert!(stamped.contains("class=\"g-block code-block\""));
        assert!(stamped.contains("<hr"));
        assert!(stamped.contains("data-block=\"b2\""));
    }

    #[test]
    fn plain_text_is_one_span_per_paragraph() {
        let src = "first paragraph\nstill first\n\nsecond paragraph\n";
        let texts = passage_texts(Kind::Text, src, "<pre class=\"plain\">ignored</pre>");
        assert_eq!(texts.len(), 2);
        let ids = vec!["b1".into(), "b2".into()];
        let html = stamp(Kind::Text, src, "", &ids);
        assert!(html.contains("data-block=\"b1\""));
        assert!(html.contains("data-block=\"b2\""));
        assert!(html.contains("still first"));
        assert!(html.starts_with("<pre class=\"plain\">"));
    }

    #[test]
    fn inserting_many_paragraphs_at_top_keeps_all_following_ids() {
        let orig = vec![
            "Repeated note.".to_string(),
            "Main body paragraph.".to_string(),
            "Repeated note.".to_string(),
            "Closing line.".to_string(),
        ];
        let first = align(&PassageFile::default(), &orig);
        let mut next = (0..30)
            .map(|i| format!("Inserted summary paragraph number {i}."))
            .collect::<Vec<_>>();
        next.extend(orig);
        let second = align(&first, &next);
        assert_eq!(second.blocks[30].id, first.blocks[0].id);
        assert_eq!(second.blocks[31].id, first.blocks[1].id);
        assert_eq!(second.blocks[32].id, first.blocks[2].id);
        assert_eq!(second.blocks[33].id, first.blocks[3].id);
    }

    #[test]
    fn stamp_one_ignores_class_substring_inside_other_attributes() {
        let html = r#"<p title="example class='fake'">Hello</p>"#;
        let stamped = stamp_html(html, &["b1".into()]);
        assert!(
            stamped.contains(r#"title="example class='fake'""#),
            "title attribute was corrupted: {stamped}"
        );
        assert!(stamped.contains(r#"data-block="b1""#), "{stamped}");
        assert!(stamped.contains(r#"class="g-block""#), "{stamped}");
    }

    #[test]
    fn image_blocks_use_alt_or_filename_as_passage_text() {
        let html = r#"<p><img src="/d/p/s/media/chart.png" alt="Latency chart"></p><p><img src="/d/p/s/media/shot.png"></p>"#;
        let parts = spans(html);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].text, "Latency chart");
        assert_eq!(parts[1].text, "shot.png");
    }
}
