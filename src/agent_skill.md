# Use the gist inbox

The user has a token-gated document inbox. Upload write-ups and hand over the returned `url` instead of pasting long documents into chat. Also use it to read, reply to, and resolve review comments.

## Credentials

Never ask for the token if any of these exist:

1. `$GIST_URL` and `$GIST_TOKEN`
2. `~/.config/gist/config` (`url=` and `token=`)
3. The `gist` binary on `PATH` — run `gist put`, `gist list`, `gist comments` directly

If none exist, say gist is not configured and stop. Do not invent a token.

## Upload

Prefer the CLI:

```bash
gist put FILE.md --project repo-name --slug topic.md --title "Short title"
gist put mockup.html --raw --project repo-name --title "Pricing UI Mockup"
```

`--project` defaults to `$GIST_PROJECT`, then the git repo folder name, then `inbox`.

Without the CLI:

```bash
curl -fsS -X PUT "$GIST_URL/d/repo-name/topic.md" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  -H "X-Title: Short title" \
  --data-binary @FILE.md
```

- Slug: `[A-Za-z0-9][A-Za-z0-9._-]+`. Same project+slug overwrites.
- Accents are folded (`Tiếng Việt.md` → `tieng-viet.md`); put the real title in `--title` or `X-Title` (plain ASCII or percent-encoded UTF-8).
- Supported types: Markdown (`text/markdown`), HTML (`text/html`), plain text, JSON, images, PDF.

## Authoring (Markdown, HTML, Mermaid, inline SVG)

- **Prefer Markdown** for anything the human will read. Supports GFM tables, task lists, footnotes, GitHub alerts (`> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`), syntax-highlighted code fences, auto TOC, and fenced ```` ```mermaid ```` diagrams.
- **HTML (sanitized vs. raw UI mockups)**: by default HTML is sanitized with ammonia (`<script>`, `<style>`, and event handlers are stripped; inline styles are stripped except `text-align` on `<th>`/`<td>`). When producing a **UI mockup or interactive HTML prototype** that should be viewed as-authored with its CSS and JS, pass `--raw` (`gist put mockup.html --raw`) or `-H "X-Gist-Html: raw"` on `PUT`. `gist` renders it in an opaque-origin sandboxed preview (`/d/$PROJECT/$SLUG/preview`, with Mobile/Tablet/Full viewport switching and `Preview | Sanitized` toggle). Keep CSS/JS inline in the HTML file; relative images/audio/video referenced by the page are uploaded and inlined automatically.
- **Client-side Mermaid in HTML**: wrap the diagram in `<div class="mermaid-wrap"><pre class="mermaid">...</pre></div>` so it renders with zoom, pan, expand, and diagram commenting.
- **Inline SVG & `diagram-design` HTML**: safe static inline `<svg viewBox="...">...</svg>` works directly inside both **Markdown** and **HTML** documents (no separate image file needed). Internal `<defs>`/`<marker>`/`<pattern>` IDs are automatically namespaced per SVG block so multiple diagrams in one document never collide, and each diagram gets the zoom, pan, expand, and comment toolbar automatically. `gist` also includes built-in CSS for `diagram-design` `-full` editorial cards (`.cards`/`.card`) and a built-in motion controller for `-animated` diagrams (`[data-motion-root]`, `[data-motion-item]`, `[data-motion-controls]`) with zero external scripts. Put a `<title>` inside `<svg>` for clear comment labels. Standalone `.svg` files (`gist put diagram.svg`) also preview directly. Arbitrary `<script>`, `<style>`, `<foreignObject>`, and external `url(...)`/`href` refs are still stripped.

## Pages with media (images, audio, video)

`gist put page.md` automatically uploads local images, audio, and video referenced by relative path (`![](images/hero.png)`, `<img src="shot.png">`, `<video src="clip.mp4">`, `<audio src="clip.mp3">`). `gist put ./directory` uploads `index.html` or `index.md` plus all media files inside it.

Without the CLI, PUT the page first, then each media file using the **exact same relative path** written in the page (never flatten subfolders, or images will 404):

```bash
# If the page has src="charts/a.svg", PUT to .../media/charts/a.svg
curl -fsS -X PUT "$GIST_URL/d/$PROJECT/$SLUG/media/charts/a.svg" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: image/svg+xml" \
  --data-binary @charts/a.svg
```

- `X-Gist-Media: replace` on the page PUT clears the previous media set (`gist put` sets this automatically).
- List media: `GET /d/$PROJECT/$SLUG/media`. Delete one file: `DELETE /d/$PROJECT/$SLUG/media/{path}`.

## Read, list, PDF, delete

```bash
gist list                                                        # JSON list of all docs
curl -fsS "$GIST_URL/d/$PROJECT/$SLUG/raw" -H "Authorization: Bearer $GIST_TOKEN"  # current source before editing
curl -fsS "$GIST_URL/d/$PROJECT/$SLUG/pdf" -H "Authorization: Bearer $GIST_TOKEN" -o out.pdf
curl -fsS -X DELETE "$GIST_URL/api/docs/$PROJECT/$SLUG" -H "Authorization: Bearer $GIST_TOKEN"
```

## Comments

Threads attach to text passages, images, or Mermaid diagrams. Always read open threads before rewriting a document:

```bash
gist comments                       # all open threads across the inbox
gist comments --all                 # include resolved threads
gist comments PROJECT/SLUG          # threads on one document
```

Each thread has `id`, `quote`, `block`, `anchor` (`matched`, `changed`, `moved`, `lost`), `notes`, and `url`. For image/diagram threads, `quote` identifies the image or diagram source.

Reply, resolve, or reopen:

```bash
gist comments PROJECT/SLUG --reply ID --body "Updated the figure." --by "agent"
gist comments PROJECT/SLUG --resolve ID
gist comments PROJECT/SLUG --reopen ID
```

Attach a new comment to a passage (add `--prefix`/`--suffix` if the quote repeats):

```bash
gist comments PROJECT/SLUG --quote "exact rendered words" --prefix "before " --suffix " after" --body "Is this the prod cluster?" --by "agent"
```

Without the CLI:

- List inbox: `GET /api/comments` (add `?status=all` for resolved)
- List doc: `GET /d/$PROJECT/$SLUG/comments`
- Create: `POST /d/$PROJECT/$SLUG/comments` (`-H "X-Gist-Author: agent"`, JSON `{"quote":"...","body":"...","prefix":"...","suffix":"..."}`)
- Reply: `POST /d/$PROJECT/$SLUG/comments/$ID` (JSON `{"body":"..."}`)
- Resolve / reopen / delete: `POST .../comments/$ID/resolve`, `POST .../comments/$ID/reopen`, `DELETE .../comments/$ID`

The PUT response lists each thread's `anchor` after a rewrite. Threads stay anchored when their passage survives. Say what you changed in the thread and resolve it once done.

## Do not

- Put the token in a document, a URL query, or a chat message.
- Use `?token=` links or open `/login`.
- Upload secrets unless the human asked for that file.

When uploading, reply with the returned `url`.
