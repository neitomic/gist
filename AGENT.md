# gist — agent contract

Share documents with the human by uploading them to their gist inbox. Do not use email, chat walls of text, or local-only files when this inbox is configured.

## Credentials

Resolve once, never ask the human if any of these exist:

1. Environment: `GIST_URL` and `GIST_TOKEN`
2. File `~/.config/gist/config` (or `$GIST_CONFIG`, or `$XDG_CONFIG_HOME/gist/config`):

```
url=http://127.0.0.1:8787
token=…
```

3. If the `gist` binary is on `PATH`, run `gist put FILE`, `gist list`, and `gist comments` instead of curl.

If none of those exist, say so and stop. Do not invent a token. Do not open `/login`.

Machine-readable copy of this contract: `GET $GIST_URL/agent` (no auth).

## Upload

```bash
curl -fsS -X PUT "$GIST_URL/d/$PROJECT/$SLUG" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: $TYPE" \
  -H "X-Title: $TITLE" \
  --data-binary @FILE
```

Or: `gist put FILE --project "$PROJECT" --slug "$SLUG" --title "$TITLE"` (add `--raw` for original HTML UI mockups).

- Project: same charset as slug. Group related docs (`gist`, `mdprev`). Default `inbox` if omitted (`PUT /d/$SLUG` or `X-Project`). CLI default is `$GIST_PROJECT`, else the git repo name, else `inbox`.
- Slug: `[A-Za-z0-9][A-Za-z0-9._-]{0,127}`. Prefer `topic.md`. Same project+slug overwrites. A name with accents is folded into that charset (`Tiếng Việt.md` → `tieng-viet.md`); the display title is kept. `X-Title` may be plain ASCII or percent-encoded UTF-8.
- Types: `text/markdown`, `text/html`, `text/plain`, `application/json`, images, PDF.
- Prefer Markdown for anything the human will read: GFM tables, task lists, footnotes, GitHub alerts (`> [!NOTE]`, `> [!WARNING]`, etc.), syntax highlighting, auto TOC, and fenced ```` ```mermaid ```` diagrams all render natively.
- HTML is sanitized with ammonia by default: `<script>`, `<style>`, and event handlers are stripped (inline `style` is stripped except `text-align` on `<th>`/`<td>`). For client-side Mermaid diagrams in sanitized HTML, use `<div class="mermaid-wrap"><pre class="mermaid">...</pre></div>` to enable zoom, pan, expand, and diagram commenting.
- **Raw HTML UI mockups**: when uploading a UI mockup or interactive HTML prototype that needs its original CSS and JavaScript, pass `--raw` (`gist put mockup.html --raw`) or send `-H "X-Gist-Html: raw"` on `PUT`. The page opens directly in a sandboxed opaque-origin preview (`/d/$PROJECT/$SLUG/preview`) with `Preview | Sanitized` toggle, `Mobile / Tablet / Full` viewport switcher, and full-tab `Open` link, while keeping `gist` cookies and APIs isolated (`sandbox allow-scripts ...` without `allow-same-origin`). Inline `<style>` and `<script>` inside the HTML file; attached relative images/audio/video are automatically inlined for the preview. Any HTML upload can also be previewed at `/d/$PROJECT/$SLUG/preview` or `?view=preview`.
- Inline static `<svg viewBox="...">...</svg>` and `diagram-design` HTML (`static`, `-full` editorial cards, and `-animated` `[data-motion-root]`/`[data-motion-controls]` step playback) work directly in both Markdown and HTML documents using `gist`'s built-in motion controller and scoped styles — no external scripts are loaded. Internal `<defs>`/`<marker>`/`<pattern>` IDs are automatically namespaced per SVG block, and each diagram gets zoom, pan, expand, and diagram commenting (using `<title>` as label). Standalone `.svg` uploads also preview directly under a sandboxed CSP. Arbitrary `<script>`, `<style>`, `<foreignObject>`, and external SVG refs are stripped.
- A page can include images, audio, and video. `gist put page.md` uploads files the page references with a relative path (`![](images/hero.png)`, `<img src="shot.png">`, `<video src="clip.mp4">`). `gist put ./directory` uploads `index.html` or `index.md` plus the media files in that directory. The same project+slug replaces the previous media set.

```bash
# without the CLI: put the page, then each file at its EXACT relative path
curl -fsS -X PUT "$GIST_URL/d/$PROJECT/$SLUG/media/images/hero.png" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: image/png" \
  --data-binary @images/hero.png
```

Keep subfolders intact when uploading via curl: if the page references `charts/a.svg`, upload to `/media/charts/a.svg` (flattening to `/media/a.svg` causes 404s). `X-Gist-Media: replace` on the page PUT deletes the previous media files. List media with `GET /d/$PROJECT/$SLUG/media`; delete one with `DELETE /d/$PROJECT/$SLUG/media/{path}`. Relative media paths are rewritten to `/d/$PROJECT/$SLUG/media/...`. Links to other documents (`design.md`) stay as they are.
- Response JSON has `url` — that is what you give the human. It also has `comments`: each existing thread's `id` and `anchor` after this rewrite (`matched`, `changed`, `moved`, or `lost`).

## Read, list, PDF, delete

```bash
# list all docs
curl -fsS "$GIST_URL/api/docs" -H "Authorization: Bearer $GIST_TOKEN"
# fetch original source (useful before editing)
curl -fsS "$GIST_URL/d/$PROJECT/$SLUG/raw" -H "Authorization: Bearer $GIST_TOKEN"
# export PDF (with heading outline and embedded local images)
curl -fsS "$GIST_URL/d/$PROJECT/$SLUG/pdf" -H "Authorization: Bearer $GIST_TOKEN" -o out.pdf
# delete a doc
curl -fsS -X DELETE "$GIST_URL/api/docs/$PROJECT/$SLUG" -H "Authorization: Bearer $GIST_TOKEN"
```

## Comments

A comment is a thread on a text passage, image, or Mermaid diagram. Read the open ones before you replace a document. The quote is the rendered sentence (or image/diagram label/source).

```bash
gist comments                       # open threads across the inbox
gist comments --all                 # include resolved threads
gist comments "$PROJECT/$SLUG"      # threads on one doc
```

Or:

```bash
curl -fsS "$GIST_URL/api/comments" -H "Authorization: Bearer $GIST_TOKEN"
curl -fsS "$GIST_URL/api/comments?status=all" -H "Authorization: Bearer $GIST_TOKEN"
curl -fsS "$GIST_URL/d/$PROJECT/$SLUG/comments" -H "Authorization: Bearer $GIST_TOKEN"
```

Each thread has `id`, `quote`, `block`, `anchor`, `notes`, and `url`. `url` opens the page on that thread.

`matched` means the quote is still in the passage. `changed` means the passage is still there and the quoted words are not. `moved` means the quote now lives on a different passage. `lost` means the passage is gone.

After you do what a thread asks, reply on it and resolve it:

```bash
gist comments "$PROJECT/$SLUG" --reply "$ID" --body "Updated the figure." --by "agent"
gist comments "$PROJECT/$SLUG" --resolve "$ID"
gist comments "$PROJECT/$SLUG" --reopen "$ID"
```

To ask about a sentence you just wrote, attach a comment (`--prefix`/`--suffix` disambiguate repeated quotes). `--by` is the name on the note; `X-Gist-Author` does the same on a POST.

```bash
gist comments "$PROJECT/$SLUG" --quote "exact rendered words" --prefix "before " --suffix " after" --body "Is this the prod cluster?" --by "agent"
```

```bash
curl -fsS -X POST "$GIST_URL/d/$PROJECT/$SLUG/comments" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: application/json" \
  -H "X-Gist-Author: agent" \
  -d '{"quote":"exact rendered words","body":"Is this the prod cluster?"}'
```

Reply: `POST /d/$PROJECT/$SLUG/comments/$ID` with `{"body":"..."}`. Resolve: `POST .../comments/$ID/resolve`. Reopen: `POST .../comments/$ID/reopen`. Delete: `DELETE .../comments/$ID`.

A chat line that points at "the second paragraph" is a worse version of a thread on that paragraph. Say what you changed in the thread.

## Do not

- Put the token in a document, a URL query, or a chat message.
- Use `?token=` links.
- Upload secrets unless the human asked for that file.
