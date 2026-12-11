//! Passage comments stored beside a document.
//!
//! `blocks.json` is the passage ids. `comments.json` is the threads.
//! A document PUT rewrites the body and leaves both files in place, then
//! rebinds each thread to the passage it still belongs to.

use serde::{Deserialize, Serialize};
use std::path::Path;
use time::OffsetDateTime;

use crate::blocks::{self, Anchor, Passage, PassageFile, QuoteRef};
use crate::render::{view_kind, Kind, Rendered};
use crate::store::{Meta, Store, StoreError};

const MAX_COMMENTS: usize = 100;
const MAX_QUOTE: usize = 400;
const MAX_CONTEXT: usize = 80;
const MAX_BODY: usize = 2_000;
const MAX_BY: usize = 40;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub by: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    #[serde(default)]
    pub block: Option<String>,
    pub quote: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
    #[serde(default)]
    pub resolved: bool,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct CommentFile {
    #[serde(default)]
    comments: Vec<Comment>,
}

#[derive(Debug)]
pub enum CommentError {
    NotFound,
    Bad(&'static str),
    Store(StoreError),
}

impl From<StoreError> for CommentError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => CommentError::NotFound,
            other => CommentError::Store(other),
        }
    }
}

#[derive(Serialize)]
pub struct CommentOut {
    pub id: String,
    pub block: Option<String>,
    pub quote: String,
    pub prefix: String,
    pub suffix: String,
    pub resolved: bool,
    pub anchor: &'static str,
    pub notes: Vec<Note>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Clone, Debug)]
pub struct NewNote {
    pub quote: String,
    pub prefix: String,
    pub suffix: String,
    pub body: String,
    pub by: String,
    pub block: Option<String>,
}

pub struct PageNotes {
    pub rendered: Rendered,
    pub comments: Vec<CommentOut>,
}

pub fn commentable(kind: Kind) -> bool {
    matches!(kind, Kind::Markdown | Kind::Html | Kind::Text)
}

pub fn clean_author(value: Option<&str>) -> String {
    let raw = value.unwrap_or("you").trim();
    let text: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_BY)
        .collect();
    let text = text.trim();
    if text.is_empty() {
        "you".to_string()
    } else {
        text.to_string()
    }
}

/// Render the document, carry passage ids forward, and rebind threads.
pub async fn prepare(
    store: &Store,
    project: &str,
    slug: &str,
    kind: Kind,
    body: &[u8],
    media_prefix: Option<&str>,
) -> Result<PageNotes, CommentError> {
    if !commentable(kind) {
        return Ok(PageNotes {
            rendered: Rendered::default(),
            comments: Vec::new(),
        });
    }
    let lock = store.doc_lock(project, slug);
    let _guard = lock.lock().await;
    let dir = store.require_doc(project, slug).await?;
    let (rendered, passages) = sync_passages(&dir, kind, body, media_prefix).await?;
    let mut file = read_comments(&dir).await?;
    let (anchors, changed) = rebind(&mut file.comments, &passages);
    if changed {
        write_comments(&dir, &file).await?;
    }
    let comments = file
        .comments
        .iter()
        .zip(anchors)
        .map(|(c, anchor)| to_out(c, anchor, None, None))
        .collect();
    Ok(PageNotes { rendered, comments })
}

pub async fn list_doc(
    store: &Store,
    meta: &Meta,
    body: &[u8],
    origin: &str,
) -> Result<Vec<CommentOut>, CommentError> {
    let kind = view_kind(&meta.content_type, &meta.slug);
    let media = format!("{}/media", meta.href());
    let page = prepare(store, &meta.project, &meta.slug, kind, body, Some(&media)).await?;
    Ok(page
        .comments
        .into_iter()
        .map(|mut c| {
            c.url = Some(format!("{origin}{}#comment-{}", meta.href(), c.id));
            c.project = Some(meta.project.clone());
            c.slug = Some(meta.slug.clone());
            c.title = Some(meta.title.clone());
            c
        })
        .collect())
}

pub async fn list_inbox(
    store: &Store,
    origin: &str,
    open_only: bool,
) -> Result<Vec<CommentOut>, CommentError> {
    let docs = store.list().await?;
    let mut out = Vec::new();
    for meta in docs {
        let dir = match store.require_doc(&meta.project, &meta.slug).await {
            Ok(dir) => dir,
            Err(StoreError::NotFound | StoreError::BadSlug) => continue,
            Err(e) => return Err(e.into()),
        };
        let file = read_comments(&dir).await?;
        if file.comments.is_empty() {
            continue;
        }
        let passages = read_passages(&dir).await?.blocks;
        for comment in file.comments {
            if open_only && comment.resolved {
                continue;
            }
            let anchor = anchor_of(&comment, &passages);
            let mut item = to_out(&comment, anchor, None, None);
            item.url = Some(format!("{origin}{}#comment-{}", meta.href(), comment.id));
            item.project = Some(meta.project.clone());
            item.slug = Some(meta.slug.clone());
            item.title = Some(meta.title.clone());
            out.push(item);
        }
    }
    Ok(out)
}

pub async fn open_count(store: &Store, project: &str, slug: &str) -> usize {
    match store.require_doc(project, slug).await {
        Ok(dir) => read_comments(&dir)
            .await
            .map(|f| f.comments.iter().filter(|c| !c.resolved).count())
            .unwrap_or(0),
        Err(_) => 0,
    }
}

pub async fn open_counts(store: &Store, docs: &[Meta]) -> Vec<usize> {
    let mut counts = Vec::with_capacity(docs.len());
    for meta in docs {
        counts.push(open_count(store, &meta.project, &meta.slug).await);
    }
    counts
}

pub async fn create(
    store: &Store,
    meta: &Meta,
    body: &[u8],
    note: NewNote,
    origin: &str,
) -> Result<CommentOut, CommentError> {
    let kind = view_kind(&meta.content_type, &meta.slug);
    if !commentable(kind) {
        return Err(CommentError::Bad(
            "comments attach to markdown, html, and text",
        ));
    }
    let quote = normalize_field(&note.quote, MAX_QUOTE);
    let prefix = normalize_tail(&note.prefix, MAX_CONTEXT);
    let suffix = normalize_field(&note.suffix, MAX_CONTEXT);
    let text = normalize_field(&note.body, MAX_BODY);
    if quote.is_empty() {
        return Err(CommentError::Bad("quote is empty"));
    }
    if text.is_empty() {
        return Err(CommentError::Bad("comment is empty"));
    }
    if note.quote.trim().chars().count() > MAX_QUOTE || note.body.trim().chars().count() > MAX_BODY
    {
        return Err(CommentError::Bad("comment is too long"));
    }
    let lock = store.doc_lock(&meta.project, &meta.slug);
    let _guard = lock.lock().await;
    let dir = store.require_doc(&meta.project, &meta.slug).await?;
    let media = format!("{}/media", meta.href());
    let (_rendered, passages) = sync_passages(&dir, kind, body, Some(&media)).await?;
    let mut file = read_comments(&dir).await?;
    if file.comments.len() >= MAX_COMMENTS {
        return Err(CommentError::Bad("too many comments on this document"));
    }
    let hint = note.block.as_deref().filter(|id| valid_block_id(id));
    let block_id = match blocks::locate(&passages, &quote, &prefix, &suffix, hint) {
        blocks::Locate::Found(block) => block.id.clone(),
        blocks::Locate::Ambiguous => {
            return Err(CommentError::Bad(
                "quote matches more than one passage; include the words around it",
            ));
        }
        blocks::Locate::Missing => {
            return Err(CommentError::Bad("quote was not found in the document"));
        }
    };
    let comment = Comment {
        id: fresh_id(&file),
        block: Some(block_id),
        quote,
        prefix,
        suffix,
        resolved: false,
        notes: vec![Note {
            at: OffsetDateTime::now_utc(),
            by: clean_author(Some(&note.by)),
            body: text,
        }],
    };
    file.comments.push(comment.clone());
    write_comments(&dir, &file).await?;
    let mut out = to_out(&comment, Anchor::Matched, None, None);
    out.url = Some(format!("{origin}{}#comment-{}", meta.href(), comment.id));
    Ok(out)
}

pub async fn reply(
    store: &Store,
    meta: &Meta,
    id: &str,
    body: &str,
    by: &str,
    origin: &str,
) -> Result<CommentOut, CommentError> {
    let text = normalize_field(body, MAX_BODY);
    if text.is_empty() {
        return Err(CommentError::Bad("comment is empty"));
    }
    if body.trim().chars().count() > MAX_BODY {
        return Err(CommentError::Bad("comment is too long"));
    }
    let lock = store.doc_lock(&meta.project, &meta.slug);
    let _guard = lock.lock().await;
    let dir = store.require_doc(&meta.project, &meta.slug).await?;
    let mut file = read_comments(&dir).await?;
    let comment = file
        .comments
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or(CommentError::NotFound)?;
    comment.notes.push(Note {
        at: OffsetDateTime::now_utc(),
        by: clean_author(Some(by)),
        body: text,
    });
    let comment = comment.clone();
    write_comments(&dir, &file).await?;
    finish_one_in_dir(&dir, meta, comment, origin).await
}

pub async fn set_resolved(
    store: &Store,
    meta: &Meta,
    id: &str,
    resolved: bool,
    origin: &str,
) -> Result<CommentOut, CommentError> {
    let lock = store.doc_lock(&meta.project, &meta.slug);
    let _guard = lock.lock().await;
    let dir = store.require_doc(&meta.project, &meta.slug).await?;
    let mut file = read_comments(&dir).await?;
    let comment = file
        .comments
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or(CommentError::NotFound)?;
    comment.resolved = resolved;
    let comment = comment.clone();
    write_comments(&dir, &file).await?;
    finish_one_in_dir(&dir, meta, comment, origin).await
}

pub async fn delete_comment(store: &Store, meta: &Meta, id: &str) -> Result<(), CommentError> {
    let lock = store.doc_lock(&meta.project, &meta.slug);
    let _guard = lock.lock().await;
    let dir = store.require_doc(&meta.project, &meta.slug).await?;
    let mut file = read_comments(&dir).await?;
    let before = file.comments.len();
    file.comments.retain(|c| c.id != id);
    if file.comments.len() == before {
        return Err(CommentError::NotFound);
    }
    write_comments(&dir, &file).await?;
    Ok(())
}

async fn finish_one_in_dir(
    dir: &Path,
    meta: &Meta,
    comment: Comment,
    origin: &str,
) -> Result<CommentOut, CommentError> {
    let passages = read_passages(dir).await?.blocks;
    let anchor = anchor_of(&comment, &passages);
    let mut out = to_out(&comment, anchor, None, None);
    out.url = Some(format!("{origin}{}#comment-{}", meta.href(), comment.id));
    Ok(out)
}

async fn sync_passages(
    dir: &Path,
    kind: Kind,
    body: &[u8],
    media_prefix: Option<&str>,
) -> Result<(Rendered, Vec<Passage>), CommentError> {
    let (mut rendered, texts) = blocks::render_passages(kind, body, media_prefix);
    let prev = read_passages(dir).await?;
    let next = blocks::align(&prev, &texts);
    if next != prev {
        write_json(dir, "blocks.json", &next).await?;
    }
    let ids: Vec<String> = next.blocks.iter().map(|b| b.id.clone()).collect();
    let source = String::from_utf8_lossy(body);
    rendered.html = blocks::stamp(kind, &source, &rendered.html, &ids);
    Ok((rendered, next.blocks))
}

fn rebind(comments: &mut [Comment], passages: &[Passage]) -> (Vec<Anchor>, bool) {
    let mut changed = false;
    let mut anchors = Vec::with_capacity(comments.len());
    for comment in comments.iter_mut() {
        let mut item = QuoteRef {
            block: comment.block.clone(),
            quote: comment.quote.clone(),
            prefix: comment.prefix.clone(),
            suffix: comment.suffix.clone(),
        };
        let anchor = blocks::place(&mut item, passages);
        if item.block != comment.block {
            comment.block = item.block;
            changed = true;
        }
        anchors.push(anchor);
    }
    (anchors, changed)
}

fn anchor_of(comment: &Comment, passages: &[Passage]) -> Anchor {
    let mut item = QuoteRef {
        block: comment.block.clone(),
        quote: comment.quote.clone(),
        prefix: comment.prefix.clone(),
        suffix: comment.suffix.clone(),
    };
    blocks::place(&mut item, passages)
}

fn to_out(
    comment: &Comment,
    anchor: Anchor,
    project: Option<String>,
    slug: Option<String>,
) -> CommentOut {
    CommentOut {
        id: comment.id.clone(),
        block: comment.block.clone(),
        quote: comment.quote.clone(),
        prefix: comment.prefix.clone(),
        suffix: comment.suffix.clone(),
        resolved: comment.resolved,
        anchor: anchor.as_str(),
        notes: comment.notes.clone(),
        url: None,
        project,
        slug,
        title: None,
    }
}

fn fresh_id(file: &CommentFile) -> String {
    loop {
        let id = format!("c{}", nanoid::nanoid!(8));
        if !file.comments.iter().any(|c| c.id == id) {
            return id;
        }
    }
}

fn valid_block_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix('b') else {
        return false;
    };
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) && rest.len() <= 9
}

fn normalize_field(value: &str, max_chars: usize) -> String {
    let text = value.trim();
    text.chars()
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Keep the trailing `max_chars` of a prefix so the characters immediately
/// preceding the quote survive truncation.
fn normalize_tail(value: &str, max_chars: usize) -> String {
    let text = value.trim();
    let count = text.chars().count();
    let skip = count.saturating_sub(max_chars);
    text.chars()
        .skip(skip)
        .collect::<String>()
        .trim()
        .to_string()
}

async fn read_passages(dir: &Path) -> Result<PassageFile, CommentError> {
    read_json(dir, "blocks.json").await
}

async fn read_comments(dir: &Path) -> Result<CommentFile, CommentError> {
    read_json(dir, "comments.json").await
}

async fn write_comments(dir: &Path, file: &CommentFile) -> Result<(), CommentError> {
    write_json(dir, "comments.json", file).await
}

async fn read_json<T: for<'de> Deserialize<'de> + Default>(
    dir: &Path,
    name: &str,
) -> Result<T, CommentError> {
    let path = dir.join(name);
    match tokio::fs::read(&path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| CommentError::Store(e.into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(CommentError::Store(e.into())),
    }
}

async fn write_json(dir: &Path, name: &str, value: &impl Serialize) -> Result<(), CommentError> {
    let path = dir.join(name);
    let tmp = dir.join(format!("{name}.{}.tmp", nanoid::nanoid!(8)));
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| CommentError::Store(e.into()))?;
    tokio::fs::write(&tmp, bytes)
        .await
        .map_err(|e| CommentError::Store(StoreError::from(e)))?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(|e| CommentError::Store(StoreError::from(e)))?;
    Ok(())
}

/// Escape `<` so a comment cannot close a `script` element.
pub fn script_json(value: &impl Serialize) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "{}".into())
        .replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn long_prefix_keeps_trailing_context_near_quote() {
        let dir = std::env::temp_dir().join(format!("gist-comments-{}", nanoid::nanoid!(6)));
        let store = Store::new(dir.clone());
        let body = b"First paragraph mentions the target word.\n\nSecond paragraph has lots of leading context words before reaching the unique lead-in phrase for target word.\n";
        let meta = store
            .put(
                "inbox",
                "doc.md",
                "Doc".into(),
                "text/markdown".into(),
                body,
            )
            .await
            .unwrap();
        let long_prefix = "Second paragraph has lots of leading context words before reaching the unique lead-in phrase for ";
        assert!(long_prefix.chars().count() > MAX_CONTEXT);
        let created = create(
            &store,
            &meta,
            body,
            NewNote {
                quote: "target word".into(),
                prefix: long_prefix.into(),
                suffix: String::new(),
                body: "Check this second mention.".into(),
                by: "tester".into(),
                block: None,
            },
            "http://gist.test",
        )
        .await
        .expect("should disambiguate using trailing prefix");
        assert_eq!(created.block.as_deref(), Some("b2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn concurrent_replies_do_not_lose_updates() {
        let dir = std::env::temp_dir().join(format!("gist-comments-{}", nanoid::nanoid!(6)));
        let store = Store::new(dir.clone());
        let body = b"# Doc\n\nA passage worth discussing.\n";
        let meta = store
            .put(
                "inbox",
                "doc.md",
                "Doc".into(),
                "text/markdown".into(),
                body,
            )
            .await
            .unwrap();
        let created = create(
            &store,
            &meta,
            body,
            NewNote {
                quote: "passage".into(),
                prefix: String::new(),
                suffix: String::new(),
                body: "Initial note.".into(),
                by: "you".into(),
                block: None,
            },
            "http://gist.test",
        )
        .await
        .unwrap();
        let mut tasks = Vec::new();
        for i in 0..8 {
            let store = store.clone();
            let meta = meta.clone();
            let id = created.id.clone();
            tasks.push(tokio::spawn(async move {
                reply(
                    &store,
                    &meta,
                    &id,
                    &format!("reply {i}"),
                    "bot",
                    "http://gist.test",
                )
                .await
                .unwrap()
            }));
        }
        for t in tasks {
            t.await.unwrap();
        }
        let all = list_doc(&store, &meta, body, "http://gist.test")
            .await
            .unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].notes.len(), 9);
        let _ = std::fs::remove_dir_all(dir);
    }
}
