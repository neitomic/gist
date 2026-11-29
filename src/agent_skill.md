# Drop a document to gist

The user has a token-gated inbox. Upload the file; give them the `url` from the response. Do not paste long documents into chat when this works.

## Credentials

Never ask for the token if any of these exist:

1. `$GIST_URL` and `$GIST_TOKEN`
2. `~/.config/gist/config` (`url=` and `token=`)
3. The `gist` binary — then run `gist put FILE`

If none exist, say gist is not configured and stop. Do not invent a token.

## Upload

Prefer the CLI:

```bash
gist put FILE.md --project repo-name --slug topic.md --title "Short title"
```

`--project` defaults to `$GIST_PROJECT`, then the git repo folder name, then `inbox`.

Otherwise:

```bash
curl -fsS -X PUT "$GIST_URL/d/repo-name/topic.md" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: text/markdown" \
  -H "X-Title: Short title" \
  --data-binary @FILE.md
```

Slug: `[A-Za-z0-9][A-Za-z0-9._-]+`. Same project+slug overwrites. Prefer `.md`. Accents are folded (`Tiếng Việt.md` → `tieng-viet.md`); put the real title in `X-Title` (plain ASCII, or percent-encoded UTF-8).

## Pages with images

`gist put page.md` also uploads images, audio, and video the page references by a relative path (`![](images/hero.png)`, `<img src="shot.png">`, `<video src="clip.mp4">`). `gist put ./directory` uploads `index.html` or `index.md` plus the media files next to it.

Without the CLI, put the page, then each file:

```bash
curl -fsS -X PUT "$GIST_URL/d/$PROJECT/$SLUG/media/images/hero.png" \
  -H "Authorization: Bearer $GIST_TOKEN" \
  -H "Content-Type: image/png" \
  --data-binary @images/hero.png
```

`X-Gist-Media: replace` on the page PUT clears the previous media set.

## Comments

Threads live on a passage. Before you replace a document, read them:

```bash
gist comments
gist comments PROJECT/SLUG
```

Each thread has `quote`, `anchor` (`matched`, `changed`, `moved`, `lost`), and `url`. The quote is the rendered sentence. After you handle one, reply and resolve it:

```bash
gist comments PROJECT/SLUG --reply ID --body "Updated the figure."
gist comments PROJECT/SLUG --resolve ID
```

To ask about a sentence you just wrote:

```bash
gist comments PROJECT/SLUG --quote "exact rendered words" --body "Is this the prod cluster?" --by "agent"
```

The PUT response lists each thread's `anchor` after the rewrite. A thread stays on a passage you rewrote when that passage survives. Say what you changed in the thread.

## Do not

- Put the token in a document, a URL query, or a chat message.
- Use `?token=` links or open `/login`.
- Upload secrets unless the human asked for that file.

Reply with the returned `url` only.
