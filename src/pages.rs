use crate::highlight::{self, CODE_THEMES};
use crate::render::{esc, view_kind, Kind, Rendered, TocItem};
use crate::store::Meta;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::OffsetDateTime;

const CSS: &str = r#"
:root {
  --bg: #f6f2ea;
  --paper: #fffdf9;
  --subtle: #eee7da;
  --hover: #f2ece0;
  --ink: #1b1815;
  --ink-2: #474038;
  --muted: #766d63;
  --line: #e4dccf;
  --line-strong: #cfc5b5;
  --accent: #9a3f15;
  --accent-soft: color-mix(in srgb, #9a3f15 11%, transparent);
  --accent-mark: color-mix(in srgb, #d97706 20%, transparent);
  --accent-mark-active: color-mix(in srgb, #d97706 38%, transparent);
  --link: #1c539e;
  --chip: #eee7da;
  --danger: #b42318;
  --danger-soft: color-mix(in srgb, #b42318 10%, transparent);
  --shadow-sm: 0 1px 2px rgba(27, 24, 21, 0.04);
  --shadow-md: 0 10px 28px rgba(27, 24, 21, 0.09);
  --sans: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  --mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  --prose: var(--sans);
  /* Narrow is the reading measure. Medium and Wide are chosen on the page. */
  --page: 40rem;
  --radius-sm: 6px;
  --radius-md: 10px;
  --radius-lg: 14px;
  color-scheme: light dark;
}
html[data-width="m"] { --page: 60rem; }
html[data-width="l"] { --page: 100%; }
html:not([data-width]):has(#width-m:checked) { --page: 60rem; }
html:not([data-width]):has(#width-l:checked) { --page: 100%; }
html[data-theme="light"] { color-scheme: light; }
html[data-theme="dark"] {
  color-scheme: dark;
  --bg: #13110f;
  --paper: #1b1815;
  --subtle: #25211d;
  --hover: #211d19;
  --ink: #f3ede4;
  --ink-2: #cfc6ba;
  --muted: #978c80;
  --line: #2d2823;
  --line-strong: #413a32;
  --accent: #e58e58;
  --accent-soft: color-mix(in srgb, #e58e58 15%, transparent);
  --accent-mark: color-mix(in srgb, #e58e58 22%, transparent);
  --accent-mark-active: color-mix(in srgb, #e58e58 40%, transparent);
  --link: #8fb8f8;
  --chip: #25211d;
  --danger: #f06a5d;
  --danger-soft: color-mix(in srgb, #f06a5d 15%, transparent);
  --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.25);
  --shadow-md: 0 12px 32px rgba(0, 0, 0, 0.45);
}
@media (prefers-color-scheme: dark) {
  html[data-theme="auto"] {
    --bg: #13110f;
    --paper: #1b1815;
    --subtle: #25211d;
    --hover: #211d19;
    --ink: #f3ede4;
    --ink-2: #cfc6ba;
    --muted: #978c80;
    --line: #2d2823;
    --line-strong: #413a32;
    --accent: #e58e58;
    --accent-soft: color-mix(in srgb, #e58e58 15%, transparent);
    --accent-mark: color-mix(in srgb, #e58e58 22%, transparent);
    --accent-mark-active: color-mix(in srgb, #e58e58 40%, transparent);
    --link: #8fb8f8;
    --chip: #25211d;
    --danger: #f06a5d;
    --danger-soft: color-mix(in srgb, #f06a5d 15%, transparent);
    --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.25);
    --shadow-md: 0 12px 32px rgba(0, 0, 0, 0.45);
  }
}
html[data-font="vie"] {
  --sans: "Be Vietnam Pro", ui-sans-serif, system-ui, sans-serif;
  --prose: "Be Vietnam Pro", ui-sans-serif, system-ui, sans-serif;
}
* { box-sizing: border-box; }
html, body { margin: 0; padding: 0; overflow-x: clip; }
body {
  font: 15px/1.55 var(--sans);
  background: var(--bg);
  color: var(--ink);
  -webkit-font-smoothing: antialiased;
}
a { color: var(--link); }
button { font: inherit; color: inherit; cursor: pointer; }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 4px; }
.sr-only {
  position: absolute; width: 1px; height: 1px; overflow: hidden;
  clip: rect(0 0 0 0); clip-path: inset(50%); white-space: nowrap; border: 0; padding: 0;
}

/* Unified sticky top chrome */
header.app {
  position: sticky; top: 0; z-index: 40;
  background: color-mix(in srgb, var(--bg) 88%, transparent);
  backdrop-filter: blur(10px);
  border-bottom: 1px solid var(--line);
}
.topbar-inner {
  max-width: 1320px; margin: 0 auto; min-height: 54px; padding: 8px 24px;
  display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap;
}
.brand-group { display: flex; align-items: center; gap: 10px; min-width: 0; }
header.app h1 { margin: 0; font-size: 1rem; font-weight: 700; letter-spacing: -0.02em; }
.brand {
  display: inline-flex; align-items: center; gap: 7px;
  color: var(--ink); text-decoration: none;
}
.brand-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); display: inline-block; }
.crumb {
  display: inline-flex; align-items: center; gap: 8px;
  color: var(--muted); font-size: 0.86rem; min-width: 0;
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}
.crumb .sep { opacity: 0.45; }
.crumb a { color: var(--muted); text-decoration: none; }
.crumb a:hover { color: var(--ink); }
.crumb .current { color: var(--ink-2); font-family: var(--mono); font-size: 0.8rem; }

header.app .header-end { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
header.app nav { display: flex; align-items: center; gap: 6px; font-size: 0.84rem; }
header.app nav form { display: inline; margin: 0; }
.nav-sep { width: 1px; height: 18px; background: var(--line); flex-shrink: 0; }

/* Segmented pills in header and toolbar */
.seg {
  display: inline-flex; align-items: center; padding: 2px;
  background: var(--subtle); border: 1px solid var(--line); border-radius: 8px;
  gap: 1px;
}
.seg button {
  border: 0; background: transparent; color: var(--muted);
  height: 24px; padding: 0 8px; border-radius: 6px; font-size: 0.76rem; font-weight: 560;
  display: inline-flex; align-items: center; justify-content: center; transition: 120ms ease;
}
.seg button:hover { color: var(--ink); }
.seg button.active, .seg button[aria-pressed="true"] {
  background: var(--paper); color: var(--ink);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}

.nav-btn {
  display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 10px;
  border-radius: 7px; border: 0; background: transparent; color: var(--ink-2);
  font-size: 0.84rem; font-weight: 520; text-decoration: none; transition: 120ms ease;
}
.nav-btn:hover { background: var(--subtle); color: var(--ink); text-decoration: none; }
.nav-btn.primary { background: var(--ink); color: var(--bg); font-weight: 560; }
.nav-btn.primary:hover { opacity: 0.9; background: var(--ink); color: var(--bg); }
.nav-btn.quiet { color: var(--muted); font-size: 0.8rem; padding: 0 8px; }
.nav-btn.quiet:hover { color: var(--ink); }

main { width: min(820px, calc(100% - 32px)); margin: 28px auto 0; min-width: 0; }
footer.app {
  width: min(820px, calc(100% - 32px)); margin: 0 auto;
  color: var(--muted); font-size: 0.78rem; padding: 32px 0 48px; text-align: center;
}
body.doc-page main { width: min(1320px, calc(100% - 32px)); margin: 22px auto 0; }
body.doc-page.is-preview main { width: min(1560px, calc(100% - 32px)); }
body.doc-page.is-preview .doc-head,
body.doc-page.is-preview .pager { max-width: none; }
body.doc-page footer.app { display: none; }

.muted { color: var(--muted); }
.error {
  color: var(--danger); background: var(--danger-soft);
  border: 1px solid color-mix(in srgb, var(--danger) 25%, transparent);
  border-radius: 8px; padding: 9px 12px; font-size: 0.86rem; margin: 0;
}

/* Cards & inputs */
.card {
  background: var(--paper); border: 1px solid var(--line); border-radius: var(--radius-lg);
  box-shadow: var(--shadow-sm); margin: 0 0 16px;
}
.card.pad { padding: 24px; }
.form-stack { display: flex; flex-direction: column; gap: 16px; }
.field-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.field label { display: block; font-size: 0.78rem; font-weight: 560; color: var(--muted); margin-bottom: 5px; }
input[type=password], input[type=text], input[type=search] {
  width: 100%; height: 38px; padding: 0 12px; border: 1px solid var(--line);
  border-radius: 8px; background: var(--bg); color: var(--ink); font: inherit; font-size: 0.9rem;
  transition: border-color 120ms ease;
}
input[type=file] {
  width: 100%; padding: 8px 10px; border: 1px solid var(--line);
  border-radius: 8px; background: var(--bg); color: var(--ink); font: inherit; font-size: 0.86rem;
}
input:focus { border-color: var(--line-strong); outline: none; }

button.solid, .btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  height: 36px; border: 0; border-radius: 8px; padding: 0 16px;
  background: var(--ink); color: var(--bg); font: inherit; font-size: 0.88rem; font-weight: 560;
  text-decoration: none; transition: opacity 120ms ease;
}
button.solid:hover, .btn:hover { opacity: 0.92; text-decoration: none; }
button.ghost, a.ghost, .btn.ghost {
  background: var(--paper); color: var(--ink-2); border: 1px solid var(--line);
}
button.ghost:hover, a.ghost:hover, .btn.ghost:hover { border-color: var(--line-strong); color: var(--ink); opacity: 1; }

/* Login */
.login-wrap { max-width: 380px; margin: 48px auto 0; }
.login-head { text-align: center; margin-bottom: 20px; }
.login-head h2 { margin: 0 0 6px; font-size: 1.25rem; letter-spacing: -0.02em; }
.login-head p { margin: 0; color: var(--muted); font-size: 0.88rem; }
.token-row { position: relative; display: flex; align-items: center; }
.token-row input { padding-right: 58px; }
.token-eye {
  position: absolute; right: 6px; border: 0; background: transparent; color: var(--muted);
  font-size: 0.76rem; font-weight: 540; padding: 4px 8px; border-radius: 6px;
}
.token-eye:hover { color: var(--ink); background: var(--subtle); }
.login-hint { margin: 0; font-size: 0.78rem; color: var(--muted); text-align: center; }

/* Drop form */
.drop-wrap { max-width: 580px; margin: 4px auto 0; }
.drop-wrap h2 { margin: 0 0 4px; font-size: 1.3rem; letter-spacing: -0.02em; }
.drop-sub { margin: 0 0 18px; color: var(--muted); font-size: 0.88rem; }
.dropzone {
  display: block; border: 1.5px dashed var(--line-strong); border-radius: var(--radius-md);
  background: var(--bg); padding: 28px 20px; text-align: center; cursor: pointer;
  transition: 140ms ease;
}
.dropzone:hover, .dropzone.is-dragover { border-color: var(--accent); background: var(--accent-soft); }
.dropzone strong { display: block; font-size: 0.94rem; color: var(--ink); margin-bottom: 4px; }
.dropzone span { font-size: 0.8rem; color: var(--muted); }
.dropzone-name {
  margin-top: 8px; font-family: var(--mono); font-size: 0.8rem; color: var(--accent); font-weight: 600;
}
.form-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
.check-row {
  display: flex; align-items: flex-start; gap: 10px; padding: 11px 13px;
  border: 1px solid var(--line); border-radius: var(--radius-md);
  background: var(--bg); cursor: pointer; margin: 0;
}
.check-row:hover { border-color: var(--line-strong); }
.check-row input[type="checkbox"] {
  width: 16px; height: 16px; margin: 2px 0 0; accent-color: var(--accent); flex: none;
}
.check-row strong { display: block; font-size: 0.86rem; font-weight: 580; color: var(--ink); }
.check-row small { display: block; font-size: 0.78rem; color: var(--muted); margin-top: 2px; }
.raw-pill {
  display: inline-flex; align-items: center; padding: 1px 7px; border-radius: 999px;
  font-size: 0.7rem; font-weight: 580; color: var(--ink-2);
  background: var(--subtle); border: 1px solid var(--line);
}

/* Inbox */
.search-row { display: flex; align-items: center; gap: 10px; margin-bottom: 14px; }
.search-form { position: relative; flex: 1; display: flex; align-items: center; }
.search-icon {
  position: absolute; left: 13px; width: 15px; height: 15px; color: var(--muted); pointer-events: none;
}
.search-form input[type=search] {
  height: 40px; padding: 0 42px 0 38px;
  background: var(--paper); border: 1px solid var(--line); border-radius: var(--radius-md);
  box-shadow: var(--shadow-sm); font-size: 0.92rem;
}
.search-kbd {
  position: absolute; right: 11px; font-family: var(--mono); font-size: 0.72rem;
  color: var(--muted); background: var(--subtle); border: 1px solid var(--line);
  border-radius: 5px; padding: 1px 6px; pointer-events: none;
}
.search-clear {
  position: absolute; right: 9px; width: 22px; height: 22px; border-radius: 50%;
  display: inline-flex; align-items: center; justify-content: center;
  color: var(--muted); text-decoration: none; font-size: 0.95rem;
}
.search-clear:hover { background: var(--subtle); color: var(--ink); text-decoration: none; }

.open-filter-btn {
  height: 40px; padding: 0 13px; border-radius: var(--radius-md);
  border: 1px solid var(--line); background: var(--paper); color: var(--ink-2);
  display: inline-flex; align-items: center; gap: 7px; font-size: 0.84rem; font-weight: 560;
  white-space: nowrap; text-decoration: none; box-shadow: var(--shadow-sm); transition: 120ms ease;
}
.open-filter-btn:hover { border-color: var(--line-strong); color: var(--ink); text-decoration: none; }
.open-filter-btn.on { background: var(--accent-soft); border-color: var(--accent); color: var(--accent); }
.open-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--accent); }

.filter-strip {
  display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;
  margin-bottom: 20px;
}
.projects, .kinds { display: flex; flex-wrap: wrap; gap: 6px; }
.projects a {
  height: 28px; padding: 0 11px; border-radius: 999px;
  background: var(--subtle); color: var(--ink-2); text-decoration: none;
  font-size: 0.8rem; font-weight: 520; display: inline-flex; align-items: center; gap: 6px;
  transition: 120ms ease;
}
.projects a:hover { background: var(--line); text-decoration: none; }
.projects a.on { background: var(--ink); color: var(--bg); }
.projects a .cnt { font-size: 0.72rem; opacity: 0.65; font-variant-numeric: tabular-nums; }

.kinds a {
  height: 26px; padding: 0 10px; border-radius: 999px;
  border: 1px solid var(--line); background: transparent; color: var(--muted);
  text-decoration: none; font-size: 0.76rem; font-weight: 500;
  display: inline-flex; align-items: center; transition: 120ms ease;
}
.kinds a:hover { color: var(--ink); border-color: var(--line-strong); text-decoration: none; }
.kinds a.on { background: var(--paper); color: var(--ink); border-color: var(--ink); }

.count { font-size: 0.8rem; color: var(--muted); margin: 0 0 14px; }
.project-block { margin: 0 0 24px; }
.project-head {
  display: flex; align-items: baseline; justify-content: space-between;
  padding: 0 4px 8px;
}
.project-head h2 {
  margin: 0; font-size: 0.76rem; font-weight: 660; text-transform: uppercase;
  letter-spacing: 0.06em; color: var(--muted);
}
.project-head h2 a { color: inherit; text-decoration: none; }
.project-head h2 a:hover { color: var(--ink); }
.project-head .n { color: var(--muted); font-size: 0.76rem; font-variant-numeric: tabular-nums; }

ul.docs { list-style: none; padding: 0; margin: 0; overflow: hidden; border-radius: var(--radius-lg); }
ul.docs li { border-bottom: 1px solid var(--line); }
ul.docs li:last-child { border-bottom: 0; }
.doc-item {
  display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center;
  transition: background 110ms ease;
}
.doc-item:hover { background: var(--hover); }
ul.docs a.row-link {
  display: grid; grid-template-columns: 44px minmax(0, 1fr); gap: 14px;
  align-items: center; padding: 13px 12px 13px 16px; text-decoration: none; color: inherit;
  min-width: 0;
}
.badge {
  display: inline-flex; align-items: center; justify-content: center;
  width: 42px; height: 24px; border-radius: 6px;
  background: var(--subtle); color: var(--ink-2);
  font-family: var(--mono); font-size: 0.68rem; font-weight: 700; letter-spacing: 0.04em;
}
.badge.k-html { background: color-mix(in srgb, var(--link) 12%, transparent); color: var(--link); }
.badge.k-pdf { background: var(--accent-soft); color: var(--accent); }
.badge.k-image { background: color-mix(in srgb, #15803d 12%, transparent); color: #15803d; }
html[data-theme="dark"] .badge.k-image { color: #6ee7b7; }
@media (prefers-color-scheme: dark) {
  html[data-theme="auto"] .badge.k-image { color: #6ee7b7; }
}

.row-main { min-width: 0; }
.row-title-line { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
ul.docs .title { font-weight: 600; font-size: 0.96rem; letter-spacing: -0.01em; color: var(--ink); }
.open-comments {
  display: inline-flex; align-items: center; padding: 1px 8px; border-radius: 999px;
  font-size: 0.72rem; font-weight: 600; background: var(--accent-soft); color: var(--accent);
}
ul.docs .sub { color: var(--muted); font-size: 0.8rem; margin-top: 2px; }
ul.docs .sub code { font-family: var(--mono); font-size: 0.77rem; }

.row-end {
  display: flex; align-items: center; gap: 10px; padding-right: 16px;
}
.row-quick { display: flex; gap: 4px; opacity: 0; transition: opacity 120ms ease; }
.doc-item:hover .row-quick, .doc-item:focus-within .row-quick { opacity: 1; }
.row-quick a {
  font-size: 0.72rem; padding: 2px 7px; border-radius: 5px;
  border: 1px solid var(--line); background: var(--paper); color: var(--muted); text-decoration: none;
}
.row-quick a:hover { color: var(--ink); border-color: var(--line-strong); text-decoration: none; }
.when { color: var(--muted); font-size: 0.78rem; white-space: nowrap; font-variant-numeric: tabular-nums; }

/* Document utility bar */
.doc-head {
  margin: 0 auto 18px; max-width: var(--page);
  display: flex; flex-direction: column; gap: 10px;
}
.doc-head-row {
  display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap;
}
.doc-head h2 { margin: 0; font-size: 1.3rem; font-weight: 680; letter-spacing: -0.02em; }
.meta-line { font-size: 0.82rem; color: var(--muted); margin: 0; display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.actions { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; }

.tool-btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  height: 30px; padding: 0 10px; border-radius: 7px;
  border: 1px solid var(--line); background: var(--paper); color: var(--ink-2);
  font-size: 0.8rem; font-weight: 520; text-decoration: none;
  box-shadow: var(--shadow-sm); transition: 120ms ease; cursor: pointer;
}
.tool-btn:hover { border-color: var(--line-strong); color: var(--ink); text-decoration: none; }
.tool-btn[aria-pressed="true"], .tool-btn.is-on { background: var(--subtle); border-color: var(--line-strong); color: var(--ink); }
.tool-btn .badge-num {
  background: var(--accent); color: #fff; font-size: 0.68rem; font-weight: 700;
  padding: 0 5px; height: 16px; min-width: 16px; border-radius: 999px;
  display: inline-flex; align-items: center; justify-content: center;
}

.toc-check {
  position: absolute; width: 1px; height: 1px; overflow: hidden;
  clip: rect(0 0 0 0); clip-path: inset(50%); white-space: nowrap; border: 0; padding: 0;
  pointer-events: none;
}
label.toc-toggle-btn { margin: 0; }
#toc-toggle:checked + .toc-toggle-btn { background: var(--subtle); border-color: var(--line-strong); color: var(--ink); }
#toc-toggle:not(:checked) + .toc-toggle-btn { color: var(--muted); background: var(--paper); }
#toc-toggle:focus-visible + .toc-toggle-btn { outline: 2px solid var(--accent); outline-offset: 2px; }

.width-pick {
  display: inline-flex; align-items: center; padding: 2px; height: 30px;
  background: var(--subtle); border: 1px solid var(--line); border-radius: 8px; gap: 1px;
}
.width-pick input {
  position: absolute; width: 1px; height: 1px; overflow: hidden;
  clip: rect(0 0 0 0); clip-path: inset(50%); white-space: nowrap; border: 0; padding: 0;
}
.width-pick label {
  margin: 0; height: 24px; padding: 0 8px; border-radius: 6px;
  font-size: 0.76rem; font-weight: 540; line-height: 24px;
  color: var(--muted); cursor: pointer; transition: 120ms ease;
}
.width-pick label:hover { color: var(--ink); }
html[data-width="s"] .width-pick label[for="width-s"],
html[data-width="m"] .width-pick label[for="width-m"],
html[data-width="l"] .width-pick label[for="width-l"],
html:not([data-width]) .width-pick input:checked + label {
  background: var(--paper); color: var(--ink);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}
.width-pick input:focus-visible + label { outline: 2px solid var(--accent); outline-offset: -2px; }
.mode-pick, .viewport-pick {
  display: inline-flex; align-items: center; padding: 2px; height: 30px;
  background: var(--subtle); border: 1px solid var(--line); border-radius: 8px; gap: 1px;
}
.mode-opt, .viewport-pick button {
  display: inline-flex; align-items: center; gap: 5px; height: 24px; padding: 0 9px;
  border: 0; border-radius: 6px; background: transparent; font: inherit;
  font-size: 0.76rem; font-weight: 540; line-height: 24px;
  color: var(--muted); text-decoration: none; cursor: pointer; transition: 120ms ease;
}
.mode-opt:hover, .viewport-pick button:hover { color: var(--ink); text-decoration: none; }
.mode-opt.active, .viewport-pick button.active {
  background: var(--paper); color: var(--ink);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}
.preview-stage {
  display: flex; justify-content: center; width: 100%;
  background: var(--subtle); border: 1px solid var(--line); border-radius: var(--radius-lg);
  padding: 0; overflow: hidden; box-shadow: var(--shadow-sm);
}
.preview-stage[data-viewport="tablet"],
.preview-stage[data-viewport="mobile"] {
  padding: 18px 16px;
}
.preview-frame {
  display: block; width: 100%; height: calc(100vh - 11.5rem); min-height: 640px;
  border: 0; background: #ffffff; transition: width 160ms ease;
}
.preview-stage[data-viewport="tablet"] .preview-frame {
  width: min(768px, 100%); border-radius: var(--radius-md);
  box-shadow: var(--shadow-md); border: 1px solid var(--line);
}
.preview-stage[data-viewport="mobile"] .preview-frame {
  width: min(390px, 100%); border-radius: var(--radius-md);
  box-shadow: var(--shadow-md); border: 1px solid var(--line);
}

/* Overflow menu (Code theme, Print, Delete with confirmation) */
.more-wrap { position: relative; }
.more-menu {
  position: absolute; right: 0; top: calc(100% + 6px); z-index: 50; width: 224px;
  background: var(--paper); border: 1px solid var(--line); border-radius: var(--radius-md);
  box-shadow: var(--shadow-md); padding: 6px;
}
.more-menu[hidden] { display: none; }
.more-label {
  font-size: 0.7rem; font-weight: 650; text-transform: uppercase; letter-spacing: 0.06em;
  color: var(--muted); padding: 6px 8px 4px; display: block; margin: 0;
}
.more-menu select {
  width: calc(100% - 12px); margin: 2px 6px 6px; height: 30px; padding: 0 8px;
  border: 1px solid var(--line); border-radius: 6px; background: var(--bg); color: var(--ink);
  font: inherit; font-size: 0.8rem;
}
.more-item {
  width: 100%; text-align: left; border: 0; background: transparent; color: var(--ink-2);
  padding: 7px 8px; border-radius: 6px; font-size: 0.82rem;
  display: flex; justify-content: space-between; align-items: center;
}
.more-item:hover { background: var(--subtle); color: var(--ink); }
.more-item.danger { color: var(--danger); }
.more-item.danger:hover { background: var(--danger-soft); }
.more-div { height: 1px; background: var(--line); margin: 5px 0; }
.more-menu form { margin: 0; }

/* Article paper sheet */
article.doc {
  /* The card is the measure, so headings, prose, code, and tables share
     one left edge. Narrow is 40rem, about 70 characters at 16px. */
  background: var(--paper);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  padding: 36px 44px 48px;
  box-shadow: var(--shadow-sm);
  font-family: var(--prose);
  font-size: 1rem; line-height: 1.65;
  max-width: var(--page);
  min-width: 0;
}
article.doc h1, article.doc h2, article.doc h3, article.doc h4 {
  line-height: 1.28; font-weight: 660; letter-spacing: -0.02em; scroll-margin-top: 72px;
}
/* Tone marks sit above the cap height; the English line-heights clip them. */
html[data-font="vie"] article.doc { line-height: 1.75; }
html[data-font="vie"] article.doc :is(h1, h2, h3, h4),
html[data-font="vie"] .doc-head h2 { line-height: 1.4; letter-spacing: 0; }
article.doc h1 { font-size: 1.7rem; margin: 0 0 0.55em; }
article.doc h2 { font-size: 1.28rem; margin: 1.7em 0 0.45em; }
article.doc h3 { font-size: 1.1rem; margin: 1.45em 0 0.35em; }
article.doc h4 { font-size: 1.02rem; margin: 1.25em 0 0.3em; letter-spacing: -0.01em; }
article.doc :is(h1, h2, h3, h4) + :is(p, ul, ol, blockquote, .table-wrap, pre) { margin-top: 0.45em; }
article.doc p { margin: 0.8em 0; overflow-wrap: break-word; text-wrap: pretty; }
article.doc ul, article.doc ol { margin: 0.7em 0; padding-left: 1.4em; }
article.doc li { margin: 0.28em 0; }
article.doc li > ul, article.doc li > ol { margin: 0.25em 0; }
article.doc li > p { margin: 0.35em 0; }
article.doc li, article.doc dd { overflow-wrap: break-word; text-wrap: pretty; }
article.doc a {
  color: var(--link); text-underline-offset: 0.15em; text-decoration-thickness: 1px;
  overflow-wrap: break-word;
}
article.doc hr { border: 0; border-top: 1px solid var(--line); margin: 2.4em 0; }
article.doc pre, article.doc code, pre.plain, .code-meta { font-family: var(--mono); font-size: 0.86rem; }
article.doc :not(pre) > code {
  background: var(--subtle); border-radius: 5px; padding: 0.12em 0.38em; font-size: 0.85em;
  overflow-wrap: anywhere; word-break: break-word; white-space: pre-wrap;
}
article.doc pre, pre.plain {
  background: var(--bg); border: 1px solid var(--line); border-radius: var(--radius-md);
  padding: 12px 14px; overflow: auto; -webkit-overflow-scrolling: touch;
  max-width: 100%;
}
article.doc .code-block {
  margin: 1.5em 0; border: 1px solid var(--line); border-radius: var(--radius-md); overflow: hidden;
  background: var(--bg);
}
article.doc .code-meta {
  display: flex; justify-content: space-between; align-items: center;
  padding: 6px 12px; border-bottom: 1px solid var(--line); background: transparent;
  color: var(--muted); font-size: 0.72rem; letter-spacing: 0.04em; text-transform: uppercase;
}
article.doc .code-block pre.syn-code {
  margin: 0; border: 0; border-radius: 0; padding: 14px 16px; overflow: auto;
  font-size: 0.85rem; line-height: 1.55;
}
article.doc .code-block pre.syn-code code { font: inherit; background: none; padding: 0; }
article.doc .copy-btn {
  border: 1px solid var(--line); background: var(--paper); color: var(--muted);
  border-radius: 5px; padding: 2px 8px; font-size: 0.72rem; cursor: pointer;
  text-transform: none; letter-spacing: 0;
}
article.doc .copy-btn:hover { color: var(--ink); border-color: var(--line-strong); }
article.doc .mermaid-wrap,
article.doc .diagram-wrap {
  position: relative;
  margin: 1.5em 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius-md);
  background: var(--bg); overflow: hidden; text-align: center; max-width: 100%;
}
article.doc .diagram-wrap {
  background: transparent;
}
article.doc .mermaid-wrap svg,
article.doc .diagram-wrap svg { max-width: 100%; height: auto; }
article.doc .eyebrow, article.doc .header-eyebrow {
  font-family: var(--mono); font-size: 0.72rem; letter-spacing: 0.14em;
  text-transform: uppercase; color: var(--muted); margin: 0 0 0.45em;
}
/* Built-in diagram-design editorial cards (-full) and declarative motion (-animated) */
article.doc .subtitle {
  font-size: 1rem; line-height: 1.55; color: var(--muted); max-width: 60ch; margin: 0 0 1.4em;
}
article.doc .cards {
  display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 12px; margin: 1.4em 0;
}
article.doc .cards .card {
  background: var(--paper); border: 1px solid var(--line); border-radius: var(--radius-md);
  padding: 14px 16px;
}
article.doc .cards .card-header {
  display: flex; align-items: center; gap: 8px; margin-bottom: 10px; padding-bottom: 10px;
  border-bottom: 1px solid var(--line);
}
article.doc .cards .card-dot {
  width: 7px; height: 7px; border-radius: 50%; flex: none; background: var(--muted);
}
article.doc .cards .card-dot.ink { background: var(--ink); }
article.doc .cards .card-dot.coral { background: var(--accent); }
article.doc .cards .card h3 { font-size: 0.9rem; font-weight: 600; margin: 0; }
article.doc .cards .card p, article.doc .cards .card ul {
  font-size: 0.84rem; line-height: 1.55; color: var(--muted); margin: 0;
}
article.doc .cards .card ul { padding-left: 1.1em; }
article.doc .cards .card li { margin: 0.25em 0; }
article.doc .footer {
  margin-top: 1.6em; padding-top: 1em; border-top: 1px solid var(--line);
  font-family: var(--mono); font-size: 0.74rem; color: var(--muted);
  display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px;
}
article.doc [data-motion-root] {
  --motion-step: 480ms; --motion-hold: 720ms; --motion-ease: cubic-bezier(.2,.8,.2,1);
}
article.doc .motion-ready [data-motion-item] {
  opacity: 0.14; transform: translateY(6px);
  transform-box: fill-box; transform-origin: center;
  transition: opacity var(--motion-step) var(--motion-ease),
              transform var(--motion-step) var(--motion-ease);
}
article.doc .motion-ready [data-motion-item].is-visible,
article.doc .motion-ready[data-frame="end"] [data-motion-item],
article.doc .motion-ready[data-frame="static"] [data-motion-item] {
  opacity: 1; transform: none;
}
article.doc .draw-path {
  fill: none; stroke: var(--accent); stroke-width: 2.5;
  stroke-dasharray: 1; stroke-dashoffset: 1; pointer-events: none;
}
article.doc .motion-ready .draw-path.is-visible {
  animation: gist-draw-path var(--motion-step) linear forwards;
}
article.doc .flow-token { opacity: 0; pointer-events: none; }
article.doc .motion-ready.is-playing .flow-token.is-visible {
  opacity: 1; animation: gist-token-flow 3.2s linear 1 forwards;
}
article.doc .motion-ready[data-motion-mode="loop"].is-playing .flow-token.is-visible {
  animation-iteration-count: infinite;
}
@keyframes gist-draw-path { to { stroke-dashoffset: 0; } }
@keyframes gist-token-flow {
  0% { transform: translateX(0); }
  100% { transform: translateX(240px); }
}
article.doc [data-motion-controls] {
  display: none; align-items: center; flex-wrap: wrap; gap: 4px;
  margin: -0.6em 0 1.5em; padding: 6px 2px 0;
  background: transparent; border: 0;
}
article.doc .motion-ready [data-motion-controls] { display: flex; }
article.doc [data-motion-controls][hidden] { display: none !important; }
article.doc [data-motion-controls] button {
  height: 26px; padding: 0 10px;
  border: 1px solid var(--line); border-radius: 999px;
  background: var(--paper); color: var(--muted);
  font: 500 0.74rem/1 var(--sans); cursor: pointer;
  transition: color 120ms ease, border-color 120ms ease, background 120ms ease;
}
article.doc [data-motion-controls] button:hover:not(:disabled) {
  border-color: var(--line-strong); color: var(--ink); background: var(--subtle);
}
article.doc [data-motion-controls] button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--accent) 12%, var(--paper));
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  color: var(--accent);
}
article.doc [data-motion-controls] button:disabled { opacity: 0.35; cursor: not-allowed; }
article.doc [data-motion-controls] .keyboard-help {
  color: var(--muted); opacity: 0.65; font: 400 0.68rem/1.3 var(--mono); margin-left: 6px;
}
article.doc [data-motion-controls] [data-motion-status-visible] {
  margin-left: auto; color: var(--muted); font: 500 0.72rem/1.3 var(--mono);
  font-variant-numeric: tabular-nums;
}
article.doc .sr-only {
  position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px;
  overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0;
}
@media (prefers-reduced-motion: reduce) {
  article.doc .motion-ready [data-motion-item] { transition: none; transform: none; }
  article.doc .motion-ready .draw-path.is-visible,
  article.doc .motion-ready.is-playing .flow-token.is-visible { animation: none; stroke-dashoffset: 0; }
}
article.doc pre.mermaid {
  background: transparent; border: 0; padding: 16px; margin: 0; overflow: visible; text-align: left;
}
article.doc img, article.doc video, article.doc audio, article.doc svg { max-width: 100%; height: auto; border-radius: 8px; }
article.doc img { cursor: zoom-in; }
article.doc figure { margin: 1.5em 0; }
article.doc figcaption { font-size: 0.84rem; color: var(--muted); margin-top: 8px; line-height: 1.45; }
.img-wrap { position: relative; display: inline-block; max-width: 100%; line-height: 0; }
.img-wrap img { display: block; }
.img-comment-btn {
  position: absolute; top: 10px; right: 10px; z-index: 4;
  border: 1px solid var(--line); background: color-mix(in srgb, var(--paper) 92%, transparent);
  backdrop-filter: blur(6px); color: var(--ink); border-radius: 999px;
  padding: 4px 10px; font: 550 0.74rem/1.3 var(--sans); box-shadow: var(--shadow-sm);
  opacity: 0; pointer-events: none;
  transition: opacity 140ms ease, border-color 140ms ease;
}
@media (hover: hover) {
  .img-wrap:hover .img-comment-btn { opacity: 1; pointer-events: auto; }
}
.img-comment-btn:focus-visible { opacity: 1; pointer-events: auto; }
.img-comment-btn:hover { border-color: var(--accent); color: var(--accent); }
html[data-comments="off"] .img-comment-btn,
html[data-comments="off"] .mermaid-btn[data-act="comment"] { display: none; }
.img-zoom-actions {
  position: fixed; z-index: 92; top: 16px; right: 16px; display: flex; gap: 8px;
}
.img-zoom-close {
  border: 1px solid var(--line); background: var(--paper); color: var(--ink);
  border-radius: 8px; padding: 6px 12px; cursor: pointer;
  font: inherit; font-size: 0.85rem;
}
.img-backdrop {
  position: fixed; inset: 0; z-index: 90;
  background: color-mix(in srgb, var(--ink) 55%, transparent);
}
.img-stage {
  position: fixed; inset: 0; z-index: 91; overflow: auto;
  padding: 4vh 4vw; box-sizing: border-box;
}
.img-stage img {
  display: block; margin: 0 auto; max-width: 100%; height: auto;
  border-radius: 8px; cursor: zoom-in;
  box-shadow: 0 12px 40px color-mix(in srgb, var(--ink) 28%, transparent);
}
.img-stage img.is-zoomed { max-width: none; cursor: zoom-out; }
body.has-img-overlay { overflow: hidden; }
article.doc audio { width: 100%; }
.mermaid-toolbar {
  position: absolute; top: 10px; right: 10px; z-index: 4;
  display: inline-flex; align-items: center; gap: 2px;
  max-width: calc(100% - 20px); overflow-x: auto; scrollbar-width: none;
  padding: 3px 4px;
  border: 1px solid var(--line); border-radius: 999px;
  background: color-mix(in srgb, var(--paper) 90%, transparent);
  backdrop-filter: blur(8px);
  box-shadow: var(--shadow-sm);
  font-family: var(--sans);
  opacity: 0; pointer-events: none;
  transform: translateY(-3px);
  transition: opacity 180ms ease, transform 180ms ease;
}
.mermaid-toolbar::-webkit-scrollbar { display: none; }
.mermaid-wrap.is-controls-visible .mermaid-toolbar,
.diagram-wrap.is-controls-visible .mermaid-toolbar,
.mermaid-toolbar:has(:focus-visible) {
  opacity: 1; pointer-events: auto; transform: translateY(0);
}
@media (prefers-reduced-motion: reduce) {
  .mermaid-toolbar { transform: none; transition: opacity 120ms ease; }
}
.mermaid-toolbar .mermaid-zoom-label {
  flex: none; min-width: 2.9em; text-align: center; font-size: 0.7rem; color: var(--muted);
  font-variant-numeric: tabular-nums; user-select: none;
}
.mermaid-btn {
  flex: none; border: 0; background: transparent;
  color: var(--muted); border-radius: 999px; padding: 3px 7px;
  font: 500 0.72rem/1.2 var(--sans); white-space: nowrap; cursor: pointer;
  transition: color 120ms ease, background 120ms ease;
}
.mermaid-btn:hover, .mermaid-btn:focus-visible {
  color: var(--ink); background: var(--subtle); outline: none;
}
.mermaid-btn[data-act="comment"] {
  color: var(--ink);
  border-right: 1px solid var(--line); border-radius: 999px 0 0 999px;
  padding: 3px 9px 3px 8px; margin-right: 2px;
}
.mermaid-btn[data-act="comment"]:hover { color: var(--accent); background: var(--subtle); }
.mermaid-viewport {
  overflow: auto; max-height: min(70vh, 52rem); padding: 16px;
  cursor: grab; touch-action: none; overscroll-behavior: contain;
  text-align: center; -webkit-overflow-scrolling: touch;
}
.diagram-wrap:not(.is-expanded) .mermaid-viewport {
  padding: 0; max-height: none;
}
.mermaid-viewport.is-panning { cursor: grabbing; }
.mermaid-stage { display: inline-block; position: relative; text-align: left; vertical-align: top; }
.diagram-wrap.is-zoomable svg,
.mermaid-wrap.is-zoomable svg {
  max-width: none !important; max-height: none !important;
  height: auto; border-radius: 0; display: block;
}
.mermaid-backdrop {
  position: fixed; inset: 0; z-index: 90;
  background: color-mix(in srgb, var(--ink) 50%, transparent);
}
.diagram-wrap.is-expanded,
.mermaid-wrap.is-expanded {
  position: fixed; inset: 4vh 4vw; z-index: 91; margin: 0; max-width: none;
  display: flex; flex-direction: column; background: var(--paper);
  border: 1px solid var(--line); border-radius: 12px; overflow: hidden;
  box-shadow: 0 12px 40px color-mix(in srgb, var(--ink) 25%, transparent);
}
.diagram-wrap.is-expanded .mermaid-viewport,
.mermaid-wrap.is-expanded .mermaid-viewport { flex: 1; max-height: none; min-height: 0; }
body.has-mermaid-overlay { overflow: hidden; }
.table-wrap {
  width: 100%; max-width: 100%; overflow-x: auto; -webkit-overflow-scrolling: touch;
  overscroll-behavior-x: contain; margin: 1.25em 0;
}
article.doc table {
  border-collapse: collapse; width: 100%; margin: 0;
  font-size: 0.92rem; line-height: 1.5; font-family: var(--prose);
}
article.doc th, article.doc td {
  border: 0; border-bottom: 1px solid var(--line); padding: 9px 14px 9px 0;
  vertical-align: top; overflow-wrap: break-word;
}
article.doc th:last-child, article.doc td:last-child { padding-right: 0; }
article.doc th {
  background: transparent; text-align: left; font-weight: 650; color: var(--muted);
  font-size: 0.74rem; text-transform: uppercase; letter-spacing: 0.04em;
  border-bottom: 1px solid var(--line-strong);
}
article.doc blockquote {
  margin: 1.2em 0; padding: 0.15em 0 0.15em 0.95em; border-left: 3px solid var(--line-strong);
  color: var(--muted); min-width: 0; overflow-wrap: break-word;
}
article.doc blockquote.markdown-alert-note,
article.doc blockquote.markdown-alert-tip,
article.doc blockquote.markdown-alert-important,
article.doc blockquote.markdown-alert-warning,
article.doc blockquote.markdown-alert-caution {
  border-radius: 0 var(--radius-md) var(--radius-md) 0; padding: 0.65em 1em; color: var(--ink);
}
article.doc blockquote.markdown-alert-note { border-left-color: #3b82f6; background: color-mix(in srgb, #3b82f6 9%, var(--paper)); }
article.doc blockquote.markdown-alert-tip { border-left-color: #16a34a; background: color-mix(in srgb, #16a34a 9%, var(--paper)); }
article.doc blockquote.markdown-alert-important { border-left-color: #8b5cf6; background: color-mix(in srgb, #8b5cf6 9%, var(--paper)); }
article.doc blockquote.markdown-alert-warning { border-left-color: #d97706; background: color-mix(in srgb, #d97706 11%, var(--paper)); }
article.doc blockquote.markdown-alert-caution { border-left-color: #dc2626; background: color-mix(in srgb, #dc2626 9%, var(--paper)); }
article.doc ul.contains-task-list { list-style: none; padding-left: 0.4em; }
article.doc input[type=checkbox] { margin-right: 0.45em; }
article.doc kbd {
  font-family: var(--mono); font-size: 0.78em;
  border: 1px solid var(--line); border-bottom-width: 2px; border-radius: 5px;
  padding: 0.05em 0.4em; background: var(--subtle);
}
article.doc dt { font-weight: 650; margin-top: 0.8em; }
article.doc dd { margin-left: 1.2em; color: var(--muted); }
article.doc .footnotes { margin-top: 2.2em; padding-top: 0.8em; border-top: 1px solid var(--line); font-size: 0.9em; color: var(--muted); }
article.doc > :first-child { margin-top: 0; }

/* Balanced 3-column layout with borderless floating TOC & editorial comment rail */
.doc-layout {
  display: grid; grid-template-columns: minmax(0, var(--page));
  justify-content: center; gap: 26px; align-items: start;
}
.doc-layout > nav.toc {
  font-family: var(--sans); font-size: 0.82rem; padding: 4px 0;
}
.doc-layout > nav.toc summary {
  cursor: pointer; list-style: none; color: var(--muted);
  font-size: 0.7rem; font-weight: 660; text-transform: uppercase; letter-spacing: 0.08em;
  margin-bottom: 10px;
}
.doc-layout > nav.toc summary::-webkit-details-marker { display: none; }
.doc-layout > nav.toc ol {
  list-style: none; padding: 0; margin: 0; border-left: 1px solid var(--line);
}
.doc-layout > nav.toc li { margin: 0; }
.doc-layout > nav.toc a {
  display: block; color: var(--muted); text-decoration: none;
  padding: 5px 8px 5px 12px; border-left: 2px solid transparent; margin-left: -1px;
  line-height: 1.35; transition: 120ms ease;
}
.doc-layout > nav.toc a:hover { color: var(--ink); }
.doc-layout > nav.toc a.active { color: var(--ink); font-weight: 560; border-left-color: var(--accent); }
.doc-layout > nav.toc li.l3 a { padding-left: 20px; font-size: 0.79rem; }
.doc-layout > nav.toc li.l4 a, .doc-layout > nav.toc li.l5 a, .doc-layout > nav.toc li.l6 a { padding-left: 28px; font-size: 0.77rem; }

@media (min-width: 960px) {
  .doc-layout.has-toc { grid-template-columns: 200px minmax(0, var(--page)); }
  .doc-head:has(+ .doc-layout.has-toc) { max-width: calc(200px + var(--page) + 26px); }
  html[data-width="l"] .doc-layout.has-toc,
  html:not([data-width]):has(#width-l:checked) .doc-layout.has-toc {
    grid-template-columns: 200px minmax(0, 1fr);
  }
  html[data-width="l"] .doc-head,
  html:not([data-width]):has(#width-l:checked) .doc-head { max-width: 100%; }
  .doc-layout > nav.toc { position: sticky; top: 76px; max-height: calc(100vh - 96px); overflow: auto; }
  .doc-layout > nav.toc summary { pointer-events: none; }
}
.doc-layout.has-toc article.doc nav.toc,
.doc-layout.has-toc article.doc .toc { display: none; }

html[data-toc="off"] .doc-layout > nav.toc,
.doc-head:has(#toc-toggle:not(:checked)) + .doc-layout > nav.toc { display: none; }
html[data-toc="off"] .doc-layout.has-toc,
.doc-head:has(#toc-toggle:not(:checked)) + .doc-layout.has-toc { grid-template-columns: minmax(0, var(--page)); }
html[data-toc="off"][data-width="l"] .doc-layout.has-toc,
html[data-width="l"] .doc-head:has(#toc-toggle:not(:checked)) + .doc-layout.has-toc {
  grid-template-columns: minmax(0, 1fr);
}
html[data-toc="off"] .doc-head,
.doc-head:has(#toc-toggle:not(:checked)) { max-width: var(--page); }

/* Editorial comments */
html[data-comments="off"] .comment-rail,
html[data-comments="off"] .comment-compose,
html[data-comments="off"] .comment-popover,
html[data-comments="off"] .comment-hint,
html[data-comments="off"] .comment-lost { display: none !important; }
html[data-comments="off"] mark.gist-comment { background: transparent; box-shadow: none; }
mark.gist-comment {
  background: var(--accent-mark); color: inherit; border-radius: 3px; padding: 1px 2px;
  cursor: pointer; transition: background 140ms ease;
}
mark.gist-comment:hover, mark.gist-comment.is-active { background: var(--accent-mark-active); }
.g-block.has-comment-changed { box-shadow: inset 3px 0 0 var(--accent); padding-left: 10px; }
.g-block.has-comment-media img,
.g-block.has-comment-media.mermaid-wrap,
.g-block.has-comment-media.diagram-wrap,
.g-block.has-comment-media .diagram-wrap {
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 40%, transparent);
  transition: box-shadow 140ms ease;
}
.g-block.has-comment-media.is-active img,
.g-block.has-comment-media.mermaid-wrap.is-active,
.g-block.has-comment-media.diagram-wrap.is-active,
.g-block.has-comment-media.is-active .diagram-wrap {
  box-shadow: 0 0 0 2.5px var(--accent);
}
html[data-comments="off"] .g-block.has-comment-media img,
html[data-comments="off"] .g-block.has-comment-media.mermaid-wrap,
html[data-comments="off"] .g-block.has-comment-media.diagram-wrap,
html[data-comments="off"] .g-block.has-comment-media .diagram-wrap { box-shadow: none; }

.comment-rail { position: relative; min-width: 0; }
.comment-rail-cards { position: relative; }
.comment-rail-tools {
  display: flex; align-items: center; justify-content: space-between;
  margin: 0 0 10px; padding: 0 2px;
}
.comment-rail-title {
  font-size: 0.7rem; font-weight: 660; text-transform: uppercase; letter-spacing: 0.08em;
  color: var(--muted);
}
.comment-rail-tools button {
  background: transparent; color: var(--muted); border: 0; padding: 2px 4px;
  font-size: 0.75rem;
}
.comment-rail-tools button:hover { color: var(--ink); }

.comment-card, .comment-compose, .comment-hint, .comment-popover {
  font-family: var(--sans); font-size: 0.82rem; line-height: 1.45;
  background: var(--paper); color: var(--ink);
  border: 1px solid var(--line); border-radius: var(--radius-md);
  box-shadow: var(--shadow-sm);
}
.comment-card {
  position: absolute; left: 0; right: 0; padding: 11px 12px;
  border-left: 2.5px solid var(--accent); transition: border-color 140ms ease, box-shadow 140ms ease;
}
.comment-card:hover, .comment-card.is-active {
  border-color: var(--line-strong); border-left-color: var(--accent);
  box-shadow: var(--shadow-md);
}
.comment-card.is-resolved { opacity: 0.65; border-left-color: var(--muted); }
.comment-card header, .comment-compose header {
  display: flex; justify-content: space-between; gap: 6px; align-items: center;
  color: var(--muted); font-size: 0.72rem; margin-bottom: 6px;
}
.comment-head-actions {
  display: inline-flex; align-items: center; gap: 2px; flex-shrink: 0;
}
.comment-head-actions button {
  border: 0; background: transparent; color: var(--muted);
  font-size: 0.72rem; font-weight: 560; padding: 2px 6px; border-radius: 5px;
  line-height: 1.3; transition: 120ms ease;
}
.comment-head-actions button:hover { background: var(--subtle); color: var(--ink); }
.comment-head-actions button.danger:hover { color: var(--danger); background: var(--danger-soft); }
.comment-card blockquote, .comment-compose blockquote {
  margin: 0 0 8px; padding: 0 0 0 8px; border-left: 2px solid var(--line);
  color: var(--muted); font-size: 0.76rem;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
}
.comment-note { margin: 0 0 8px; }
.comment-note .who-row {
  display: flex; justify-content: space-between; align-items: baseline; gap: 6px;
  margin-bottom: 2px;
}
.comment-note .who { color: var(--ink); font-size: 0.74rem; font-weight: 650; }
.comment-note .at { color: var(--muted); font-size: 0.7rem; font-variant-numeric: tabular-nums; }
.comment-note .note-body { color: var(--ink-2); white-space: pre-wrap; overflow-wrap: break-word; }

.comment-reply-trigger {
  width: 100%; text-align: left; border: 1px solid var(--line); background: var(--bg);
  color: var(--muted); border-radius: 6px; padding: 5px 8px; font-size: 0.78rem;
  margin-top: 2px; transition: 120ms ease;
}
.comment-reply-trigger:hover { border-color: var(--line-strong); color: var(--ink); }
.comment-card textarea, .comment-compose textarea {
  width: 100%; min-height: 58px; resize: vertical; padding: 7px 8px;
  border: 1px solid var(--line-strong); border-radius: 6px; background: var(--bg);
  color: var(--ink); font: inherit; font-size: 0.8rem;
}
.comment-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 8px; }
.comment-actions button {
  border: 0; background: transparent; color: var(--muted); font-size: 0.74rem; font-weight: 560;
  padding: 4px 8px; border-radius: 5px;
}
.comment-actions button:hover { background: var(--subtle); color: var(--ink); }
.comment-actions button.primary { background: var(--ink); color: var(--bg); }
.comment-actions button.primary:hover { opacity: 0.9; background: var(--ink); color: var(--bg); }
.comment-actions button.danger:hover { color: var(--danger); background: var(--danger-soft); }

.comment-changed { color: var(--accent); font-size: 0.74rem; margin: 0 0 6px; }
.comment-compose, .comment-popover {
  position: fixed; z-index: 50; width: min(320px, calc(100vw - 24px)); padding: 12px;
  box-shadow: var(--shadow-md);
}
.comment-popover .comment-card {
  position: static; border: 0; border-left: 2.5px solid var(--accent);
  border-radius: 0; box-shadow: none; padding: 0 0 0 10px; background: transparent;
}
.comment-popover .comment-card:hover { box-shadow: none; }
.comment-popover .comment-card.is-resolved { border-left-color: var(--muted); }
.comment-hint {
  position: fixed; z-index: 50; padding: 5px 12px; cursor: pointer;
  border-radius: 999px; font-size: 0.78rem; font-weight: 580;
  background: var(--ink); color: var(--bg); border-color: var(--ink); box-shadow: var(--shadow-md);
}
.comment-lost { margin: 4px 0 0; }
.comment-lost .comment-card { position: static; margin: 0 0 8px; }

@media (min-width: 1120px) {
  html[data-comments="on"]:not([data-width="l"]) .doc-layout:has(#comment-rail:not([hidden])) {
    grid-template-columns: minmax(0, var(--page)) 264px;
  }
  html[data-comments="on"]:not([data-width="l"]) body.doc-page:has(#comment-rail:not([hidden])) .doc-head {
    max-width: calc(var(--page) + 264px + 26px);
  }
  html[data-comments="on"]:not([data-width="l"]) .doc-layout.has-toc:has(#comment-rail:not([hidden])) {
    grid-template-columns: 200px minmax(0, var(--page)) 264px;
  }
  html[data-comments="on"]:not([data-width="l"]) body.doc-page:has(.doc-layout.has-toc):has(#comment-rail:not([hidden])) .doc-head {
    max-width: calc(200px + var(--page) + 264px + 52px);
  }
  html[data-comments="on"][data-toc="off"]:not([data-width="l"]) .doc-layout.has-toc:has(#comment-rail:not([hidden])),
  html[data-comments="on"]:not([data-width="l"]) .doc-head:has(#toc-toggle:not(:checked)) + .doc-layout.has-toc:has(#comment-rail:not([hidden])) {
    grid-template-columns: minmax(0, var(--page)) 264px;
  }
  html[data-comments="on"][data-toc="off"]:not([data-width="l"]) body.doc-page:has(.doc-layout.has-toc):has(#comment-rail:not([hidden])) .doc-head,
  html[data-comments="on"]:not([data-width="l"]) body.doc-page:has(#toc-toggle:not(:checked)):has(#comment-rail:not([hidden])) .doc-head {
    max-width: calc(var(--page) + 264px + 26px);
  }
}

.pager {
  max-width: var(--page); margin: 24px auto 48px;
  display: flex; justify-content: space-between; gap: 12px; font-size: 0.84rem;
}
.pager a { color: var(--muted); text-decoration: none; }
.pager a:hover { color: var(--ink); }
.pager .spacer { flex: 1; }
embed.pdf, iframe.pdf { width: 100%; height: 80vh; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--paper); }
img.preview { max-width: 100%; border-radius: var(--radius-lg); border: 1px solid var(--line); }
.empty { padding: 40px 16px; color: var(--muted); text-align: center; }
code.inline { font-family: var(--mono); font-size: 0.84em; background: var(--subtle); padding: 0.1em 0.35em; border-radius: 5px; }

@media print {
  html, body {
    background: var(--paper); color: var(--ink);
    -webkit-print-color-adjust: exact; print-color-adjust: exact;
  }
  header.app, footer.app, .actions, .pager, .copy-btn, .mermaid-toolbar, .mermaid-backdrop,
  .img-backdrop, .img-stage, .img-zoom-close, .img-zoom-actions, .img-comment-btn,
  .comment-rail, .comment-compose, .comment-hint, .comment-popover, .comment-lost,
  nav.toc {
    display: none !important;
  }
  main, body.doc-page main { width: auto; margin: 0; }
  .doc-layout, .doc-layout.has-toc { display: block; }
  .doc-head { margin: 0 0 10px; max-width: none !important; }
  .doc-head h2 { font-size: 1.35rem; margin: 0 0 4px; }
  article.doc {
    border: 0; border-radius: 0; padding: 0; background: transparent;
    max-width: none; box-shadow: none;
  }
  article.doc > * { max-width: none; }
  article.doc pre, pre.plain, article.doc .code-block pre.syn-code {
    overflow: visible; white-space: pre-wrap;
  }
  .table-wrap { overflow: visible; border: 0; }
  article.doc .code-block, article.doc .mermaid-wrap, article.doc .diagram-wrap, article.doc img,
  article.doc table, img.preview { break-inside: avoid; }
  .mermaid-viewport { max-height: none; overflow: visible; padding: 0; cursor: default; }
  article.doc .mermaid-wrap, .mermaid-wrap.is-expanded,
  article.doc .diagram-wrap, .diagram-wrap.is-expanded {
    position: static; inset: auto; box-shadow: none; overflow: visible;
  }
  .diagram-wrap.is-zoomable svg,
  .mermaid-wrap.is-zoomable svg { max-width: 100% !important; transform: none !important; }
  embed.pdf, iframe.pdf { display: none; }
  @page { margin: 14mm; }
}
@media (max-width: 720px) {
  .topbar-inner { padding: 8px 14px; gap: 10px; }
  main, body.doc-page main, footer.app { width: calc(100% - 16px); }
  article.doc { padding: 22px 18px 30px; font-size: 1rem; border-radius: var(--radius-md); }
  article.doc h1 { font-size: 1.42rem; }
  article.doc h2 { font-size: 1.18rem; }
  article.doc h3 { font-size: 1.05rem; }
  article.doc th, article.doc td { padding: 7px 10px 7px 0; font-size: 0.88rem; }
  .field-grid { grid-template-columns: 1fr; }
  .search-row { flex-direction: column; align-items: stretch; }
  .row-quick { display: none; }
  .row-end { padding-right: 12px; }
  .crumb { display: none; }
  .pager { flex-wrap: wrap; }
  .diagram-wrap.is-expanded,
  .mermaid-wrap.is-expanded { inset: 8px; border-radius: 10px; }
  .mermaid-toolbar { top: 8px; right: 8px; max-width: calc(100% - 16px); }
  .mermaid-btn { padding: 4px 6px; }
  .mermaid-btn[data-act="comment"] { padding: 4px 8px 4px 7px; }
}
"#;

fn shell(title: &str, signed_in: bool, body: &str) -> String {
    shell_ex(title, signed_in, body, "", "", "", "")
}

fn shell_ex(
    title: &str,
    signed_in: bool,
    body: &str,
    body_class: &str,
    extra_css: &str,
    extra_head: &str,
    crumb: &str,
) -> String {
    let nav = if signed_in {
        r#"<span class="nav-sep" aria-hidden="true"></span>
    <nav aria-label="Primary">
      <a class="nav-btn" href="/">Inbox</a>
      <a class="nav-btn primary" href="/new">+ Drop</a>
      <form method="post" action="/logout"><button type="submit" class="nav-btn quiet">Sign out</button></form>
    </nav>"#
    } else {
        ""
    };
    let body_attr = if body_class.is_empty() {
        String::new()
    } else {
        format!(" class=\"{}\"", esc(body_class))
    };
    let theme_rev = asset_rev(include_str!("../static/theme.js"));
    let font_css = font_faces_css();
    format!(
        r#"<!doctype html>
<html lang="en" data-theme="auto" data-code-theme="auto" data-font="eng">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>{title}</title>
<style>{font_css}{CSS}{extra_css}</style>
<script src="/static/theme.js?v={theme_rev}"></script>
{extra_head}
</head>
<body{body_attr}>
<header class="app">
  <div class="topbar-inner">
    <div class="brand-group">
      <h1><a class="brand" href="/"><span class="brand-dot" aria-hidden="true"></span>gist</a></h1>
      {crumb}
    </div>
    <div class="header-end">
      <div class="seg" id="font-face" role="group" aria-label="Reading font">
        <button type="button" data-font-val="eng" title="English" aria-pressed="true">EN</button>
        <button type="button" data-font-val="vie" title="Tiếng Việt" aria-pressed="false">VI</button>
      </div>
      <div class="seg" id="color-scheme" role="group" aria-label="Color scheme">
        <button type="button" data-theme-val="auto" title="Match system" aria-pressed="true">Auto</button>
        <button type="button" data-theme-val="light" title="Light" aria-pressed="false">☀</button>
        <button type="button" data-theme-val="dark" title="Dark" aria-pressed="false">☾</button>
      </div>
      {nav}
    </div>
  </div>
</header>
<main>
{body}
</main>
<footer class="app">Private inbox. Agents write with <code class="inline">Authorization: Bearer</code>.</footer>
</body>
</html>"#,
        title = esc(title),
        font_css = font_css,
        CSS = CSS,
        extra_css = extra_css,
        extra_head = extra_head,
        theme_rev = theme_rev,
        crumb = crumb,
        nav = nav,
        body_attr = body_attr,
        body = body
    )
}

pub fn login(error: Option<&str>, next: Option<&str>) -> String {
    let err = error
        .map(|e| format!("<p class=\"error\" role=\"alert\">{}</p>", esc(e)))
        .unwrap_or_default();
    let next_field = next
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "/")
        .map(|s| format!(r#"<input type="hidden" name="next" value="{}">"#, esc(s)))
        .unwrap_or_default();
    shell(
        "gist — sign in",
        false,
        &format!(
            r#"
<div class="login-wrap">
  <div class="login-head">
    <h2>Sign in</h2>
    <p>Private inbox. Use the same token agents use to write.</p>
  </div>
  <div class="card pad">
    <form method="post" action="/login" autocomplete="on" class="form-stack">
      {next_field}
      {err}
      <input class="sr-only" id="username" name="username" type="text" value="gist" autocomplete="username" tabindex="-1">
      <div class="field">
        <label for="token">Token</label>
        <div class="token-row">
          <input id="token" name="token" type="password" autocomplete="current-password" placeholder="gst_…" autofocus required>
          <button type="button" class="token-eye" id="toggle-token" aria-label="Show token">Show</button>
        </div>
      </div>
      <button type="submit" class="solid" style="width:100%">Sign in</button>
      <p class="login-hint">Your browser can save this like any other site password.</p>
    </form>
  </div>
</div>
"#
        ),
    )
}

pub struct IndexView<'a> {
    pub docs: &'a [Meta],
    pub q: &'a str,
    pub kind: Option<Kind>,
    pub project: Option<&'a str>,
    pub projects: &'a [(String, usize)],
    pub kinds: &'a [Kind],
    pub total: usize,
    pub open_comments: &'a [usize],
    pub total_open_comments: usize,
    pub open_only: bool,
}

fn index_href(q: &str, project: Option<&str>, kind: Option<Kind>, open_only: bool) -> String {
    let mut params = Vec::new();
    if !q.is_empty() {
        params.push(format!("q={}", qenc(q)));
    }
    if let Some(p) = project {
        if !p.is_empty() {
            params.push(format!("project={}", qenc(p)));
        }
    }
    if let Some(k) = kind {
        params.push(format!("kind={}", k.filter_key()));
    }
    if open_only {
        params.push("comments=open".into());
    }
    if params.is_empty() {
        "/".into()
    } else {
        format!("/?{}", params.join("&"))
    }
}

pub fn index(view: &IndexView<'_>) -> String {
    let kind_pills = if view.kinds.len() <= 1 && view.kind.is_none() {
        String::new()
    } else {
        let all_on = if view.kind.is_none() { " on" } else { "" };
        let filters: String = view
            .kinds
            .iter()
            .map(|k| {
                let on = if view.kind == Some(*k) { " on" } else { "" };
                format!(
                    r#"<a class="{on}" href="{href}">{label}</a>"#,
                    on = on.trim(),
                    href = esc(&index_href(view.q, view.project, Some(*k), view.open_only)),
                    label = esc(k.label()),
                )
            })
            .collect();
        format!(
            r#"<nav class="kinds" aria-label="Filter by type">
    <a class="{all_on}" href="{all_href}">All types</a>
    {filters}
  </nav>"#,
            all_on = all_on.trim(),
            all_href = esc(&index_href(view.q, view.project, None, view.open_only)),
            filters = filters,
        )
    };

    let project_chips = if view.projects.is_empty() {
        String::new()
    } else {
        let chips: String = view
            .projects
            .iter()
            .map(|(p, n)| {
                let on = if view.project == Some(p.as_str()) {
                    " on"
                } else {
                    ""
                };
                format!(
                    r#"<a class="{on}" href="{href}">{label}<span class="cnt">{n}</span></a>"#,
                    on = on.trim(),
                    href = esc(&index_href(view.q, Some(p), view.kind, view.open_only)),
                    label = esc(p),
                    n = n,
                )
            })
            .collect();
        let all_p = if view.project.is_none() { " on" } else { "" };
        format!(
            r#"<nav class="projects" aria-label="Filter by project">
    <a class="{all_p}" href="{all_href}">All<span class="cnt">{total}</span></a>
    {chips}
  </nav>"#,
            all_p = all_p.trim(),
            all_href = esc(&index_href(view.q, None, view.kind, view.open_only)),
            total = view.total,
            chips = chips,
        )
    };

    let open_btn = if view.total_open_comments > 0 || view.open_only {
        let on = if view.open_only { " on" } else { "" };
        format!(
            r#"<a class="open-filter-btn{on}" href="{href}"><span class="open-dot" aria-hidden="true"></span>Open comments ({n})</a>"#,
            on = on,
            href = esc(&index_href(
                view.q,
                view.project,
                view.kind,
                !view.open_only
            )),
            n = view.total_open_comments,
        )
    } else {
        String::new()
    };

    let search_tail = if view.q.is_empty() {
        r#"<kbd class="search-kbd">/</kbd>"#.to_string()
    } else {
        format!(
            r#"<a class="search-clear" href="{}" aria-label="Clear search">×</a>"#,
            esc(&index_href("", view.project, view.kind, view.open_only))
        )
    };

    let list = if view.docs.is_empty() {
        if view.total == 0 {
            "<div class=\"card\"><p class=\"empty\">Nothing here yet. Agents can drop files with <code class=\"inline\">PUT /d/&lt;project&gt;/&lt;slug&gt;</code>, or use <a href=\"/new\">+ Drop</a>.</p></div>".to_string()
        } else {
            "<div class=\"card\"><p class=\"empty\">No documents match this filter. <a href=\"/\">Reset filters</a>.</p></div>".to_string()
        }
    } else {
        grouped_lists(view.docs, view.open_comments)
    };

    let filter_strip = if project_chips.is_empty() && kind_pills.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="filter-strip">{project_chips}{kind_pills}</div>"#)
    };

    let count_line = if view.docs.len() != view.total && view.total > 0 {
        format!(
            r#"<p class="count">Showing {} of {} documents</p>"#,
            view.docs.len(),
            view.total
        )
    } else {
        String::new()
    };

    shell(
        "gist",
        true,
        &format!(
            r#"
<div class="search-row">
  <form method="get" action="/" class="search-form">
    <svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
    <input id="inbox-search" type="search" name="q" value="{q}" placeholder="Search title, slug, or project…" aria-label="Search">
    {kind_hidden}
    {project_hidden}
    {comments_hidden}
    {search_tail}
  </form>
  {open_btn}
</div>
{filter_strip}
{count_line}
{list}
"#,
            q = esc(view.q),
            kind_hidden = view
                .kind
                .map(|k| format!(
                    r#"<input type="hidden" name="kind" value="{}">"#,
                    k.filter_key()
                ))
                .unwrap_or_default(),
            project_hidden = view
                .project
                .map(|p| format!(r#"<input type="hidden" name="project" value="{}">"#, esc(p)))
                .unwrap_or_default(),
            comments_hidden = if view.open_only {
                r#"<input type="hidden" name="comments" value="open">"#
            } else {
                ""
            },
            search_tail = search_tail,
            open_btn = open_btn,
            filter_strip = filter_strip,
            count_line = count_line,
            list = list,
        ),
    )
}

fn grouped_lists(docs: &[Meta], open_comments: &[usize]) -> String {
    let mut order: Vec<String> = Vec::new();
    for d in docs {
        if !order.iter().any(|p| p == &d.project) {
            order.push(d.project.clone());
        }
    }
    let zero = 0usize;
    order
        .iter()
        .map(|project| {
            let rows: Vec<String> = docs
                .iter()
                .zip(open_comments.iter().chain(std::iter::repeat(&zero)))
                .filter(|(d, _)| &d.project == project)
                .map(|(d, n)| doc_row(d, *n))
                .collect();
            let n = rows.len();
            let rows: String = rows.concat();
            format!(
                r#"<section class="project-block">
  <div class="project-head">
    <h2><a href="/?project={p}">{label}</a></h2>
    <span class="n">{n} document{plural}</span>
  </div>
  <div class="card"><ul class="docs">{rows}</ul></div>
</section>"#,
                p = qenc(project),
                label = esc(project),
                n = n,
                plural = if n == 1 { "" } else { "s" },
                rows = rows,
            )
        })
        .collect()
}

fn doc_row(d: &Meta, open_comments: usize) -> String {
    let k = view_kind(&d.content_type, &d.slug);
    let badge_cls = format!("badge k-{}", k.filter_key());
    let notes = if open_comments == 0 {
        String::new()
    } else {
        format!(r#"<span class="open-comments">{open_comments} open</span>"#)
    };
    let raw_badge = if matches!(k, Kind::Html) && d.raw_html {
        r#"<span class="raw-pill">preview</span>"#
    } else {
        ""
    };
    let pdf_quick = if matches!(k, Kind::File) {
        String::new()
    } else {
        format!(r#"<a href="{}/pdf">PDF</a>"#, esc(&d.href()))
    };
    format!(
        r#"<li class="doc-item">
  <a class="row-link" href="{href}">
    <span class="{badge_cls}">{badge}</span>
    <span class="row-main">
      <span class="row-title-line">
        <span class="title">{title}</span>
        {raw_badge}
        {notes}
      </span>
      <div class="sub"><code>{slug}</code> · {size}</div>
    </span>
  </a>
  <span class="row-end">
    <span class="row-quick"><a href="{href}/raw">Raw</a>{pdf_quick}</span>
    <span class="when">{when}</span>
  </span>
</li>"#,
        href = esc(&d.href()),
        badge_cls = badge_cls,
        badge = esc(k.short()),
        title = esc(&d.title),
        raw_badge = raw_badge,
        notes = notes,
        slug = esc(&d.slug),
        size = esc(&human_size(d.bytes)),
        pdf_quick = pdf_quick,
        when = time_el(&d.updated),
    )
}

pub fn drop_form() -> String {
    shell(
        "gist — drop",
        true,
        r#"
<div class="drop-wrap">
  <h2>Drop a document</h2>
  <p class="drop-sub">Upload a Markdown, HTML, text, image, or PDF file. For agents, prefer <code class="inline">gist put</code>.</p>
  <div class="card pad">
    <form method="post" action="/d" enctype="multipart/form-data" class="form-stack">
      <label class="dropzone" id="file-dropzone" for="file">
        <strong>Choose a page or drop it here</strong>
        <span>Markdown, HTML, text, image, or PDF</span>
        <div class="dropzone-name" id="file-dropzone-name"></div>
        <input id="file" name="file" type="file" class="sr-only" required>
      </label>
      <div class="field-grid">
        <div class="field">
          <label for="project">Project</label>
          <input id="project" name="project" type="text" value="inbox" placeholder="inbox">
        </div>
        <div class="field">
          <label for="slug">Slug (optional)</label>
          <input id="slug" name="slug" type="text" placeholder="auto-generated if empty">
        </div>
      </div>
      <div class="field">
        <label for="title">Title (optional)</label>
        <input id="title" name="title" type="text" placeholder="Inferred from first heading if empty">
      </div>
      <div class="field">
        <label for="media">Attached images, audio, or video (optional)</label>
        <input id="media" name="media" type="file" multiple accept="image/*,audio/*,video/*">
      </div>
      <label class="check-row" for="raw_html">
        <input id="raw_html" name="raw_html" type="checkbox" value="1">
        <span>
          <strong>Render original HTML</strong>
          <small>Open HTML files as a sandboxed live preview (preserves CSS &amp; JS for UI mockups)</small>
        </span>
      </label>
      <div class="form-actions">
        <a class="btn ghost" href="/">Cancel</a>
        <button type="submit" class="solid">Save document</button>
      </div>
    </form>
  </div>
</div>
"#,
    )
}

pub struct NotesEmbed<'a> {
    pub json: &'a str,
    pub open: usize,
}

fn article_has_matching_h1(meta: &Meta, rendered: &Rendered) -> bool {
    rendered
        .toc
        .first()
        .is_some_and(|t| t.level == 1 && t.text.trim().eq_ignore_ascii_case(meta.title.trim()))
}

#[allow(clippy::too_many_arguments)]
pub fn document(
    meta: &Meta,
    kind: Kind,
    rendered: &Rendered,
    newer: Option<&Meta>,
    older: Option<&Meta>,
    notes: Option<NotesEmbed<'_>>,
    html_preview: bool,
    open_comments: usize,
) -> String {
    let preview_mode = matches!(kind, Kind::Html) && html_preview;
    let extra = if preview_mode {
        format!(
            r#"<div class="preview-stage" id="preview-stage" data-viewport="full">
  <iframe class="preview-frame" src="{href}/preview" title="{title}" sandbox="allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox" referrerpolicy="no-referrer"></iframe>
</div>"#,
            href = esc(&meta.href()),
            title = esc(&meta.title),
        )
    } else {
        match kind {
            Kind::Image => format!(
                r#"<p><img class="preview" src="{href}/raw" alt="{title}"></p>"#,
                href = esc(&meta.href()),
                title = esc(&meta.title)
            ),
            Kind::Pdf => format!(
                r#"<embed class="pdf" src="{href}/raw" type="application/pdf">"#,
                href = esc(&meta.href())
            ),
            Kind::File => format!(
                r#"<div class="card pad"><p>Binary file ({ct}, {size}).</p>
               <p><a class="btn" href="{href}/raw">Download</a></p></div>"#,
                ct = esc(&meta.content_type),
                size = esc(&human_size(meta.bytes)),
                href = esc(&meta.href())
            ),
            _ => rendered.html.clone(),
        }
    };

    let toc_html = if preview_mode {
        String::new()
    } else {
        toc_nav(&rendered.toc)
    };
    let has_toc = !toc_html.is_empty();
    let commentable = !preview_mode && notes.is_some();
    let comments_url = format!("{}/comments", meta.href());
    let article = if !preview_mode && matches!(kind, Kind::Markdown | Kind::Html | Kind::Text) {
        let url_attr = if commentable {
            format!(" data-comments-url=\"{}\"", esc(&comments_url))
        } else {
            String::new()
        };
        format!(
            "<article class=\"doc\"{url}>{body}</article>",
            url = url_attr,
            body = rendered.html
        )
    } else {
        extra
    };
    let rail = if commentable {
        r#"<div class="comment-rail" id="comment-rail" hidden></div>"#
    } else {
        ""
    };
    let body_html = if has_toc {
        format!(
            r#"<div class="doc-layout has-toc">{toc}{article}{rail}</div>"#,
            toc = toc_html,
            article = article,
            rail = rail
        )
    } else if !preview_mode && matches!(kind, Kind::Markdown | Kind::Html | Kind::Text) {
        format!(
            r#"<div class="doc-layout">{article}{rail}</div>"#,
            article = article,
            rail = rail
        )
    } else {
        article
    };

    let theme_pick = if matches!(kind, Kind::Markdown) && rendered.has_code {
        let opts: String = CODE_THEMES
            .iter()
            .map(|t| {
                format!(
                    r#"<option value="{id}">{label}</option>"#,
                    id = esc(t.id),
                    label = esc(t.label)
                )
            })
            .collect();
        format!(
            r#"<label class="more-label" for="code-theme">Code theme</label>
        <select id="code-theme" aria-label="Code theme">{opts}</select>
        <div class="more-div"></div>"#
        )
    } else {
        String::new()
    };

    let newer_link = newer
        .map(|d| {
            format!(
                r#"<a href="{href}">← {title}</a>"#,
                href = esc(&d.href()),
                title = esc(&d.title)
            )
        })
        .unwrap_or_else(|| r#"<span class="muted">Newest</span>"#.into());
    let older_link = older
        .map(|d| {
            format!(
                r#"<a href="{href}">{title} →</a>"#,
                href = esc(&d.href()),
                title = esc(&d.title)
            )
        })
        .unwrap_or_else(|| r#"<span class="muted">Oldest</span>"#.into());

    let extra_css = if matches!(kind, Kind::Markdown) && rendered.has_code {
        highlight::theme_css()
    } else {
        ""
    };
    let extra_head = format!(
        r#"<script src="/static/doc.js?v={}"></script>"#,
        asset_rev(include_str!("../static/doc.js"))
    );
    let pdf_btn = if preview_mode {
        String::new()
    } else {
        pdf_action(kind, meta)
    };
    let html_mode_pick = if matches!(kind, Kind::Html) {
        let p_cls = if preview_mode {
            "mode-opt active"
        } else {
            "mode-opt"
        };
        let s_cls = if preview_mode {
            "mode-opt"
        } else {
            "mode-opt active"
        };
        let badge = if preview_mode && open_comments > 0 {
            format!(r#" <span class="badge-num">{open_comments}</span>"#)
        } else {
            String::new()
        };
        format!(
            r#"<div class="mode-pick" role="group" aria-label="HTML view">
      <a class="{p_cls}" href="{href}?view=preview"{p_cur}>Preview</a>
      <a class="{s_cls}" href="{href}?view=sanitized"{s_cur}>Sanitized{badge}</a>
    </div>"#,
            p_cls = p_cls,
            s_cls = s_cls,
            href = esc(&meta.href()),
            p_cur = if preview_mode {
                r#" aria-current="page""#
            } else {
                ""
            },
            s_cur = if preview_mode {
                ""
            } else {
                r#" aria-current="page""#
            },
            badge = badge,
        )
    } else {
        String::new()
    };
    let size_control = if preview_mode {
        viewport_pick()
    } else {
        width_pick()
    };
    let open_preview_btn = if preview_mode {
        format!(
            r#"<a class="tool-btn" href="{href}/preview" target="_blank" rel="noopener">Open ↗</a>"#,
            href = esc(&meta.href())
        )
    } else {
        String::new()
    };
    let (comments_btn, comments_json) = if let Some(notes) = notes {
        let badge = if notes.open == 0 {
            String::new()
        } else {
            format!(r#" <span class="badge-num">{}</span>"#, notes.open)
        };
        (
            format!(
                r#"<button type="button" class="tool-btn" id="comments-toggle" aria-pressed="true">Comments{badge}</button>"#,
            ),
            format!(
                r#"<script type="application/json" id="doc-comments">{json}</script>"#,
                json = notes.json
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let lost_tray = if commentable {
        r#"<div id="comment-lost" class="comment-lost" hidden></div>"#
    } else {
        ""
    };
    let toc_btn = if has_toc {
        r#"<input type="checkbox" class="toc-check" id="toc-toggle" checked aria-controls="doc-toc">
    <label class="tool-btn toc-toggle-btn" for="toc-toggle">Contents</label>"#
    } else {
        ""
    };
    let title_heading = if !preview_mode && article_has_matching_h1(meta, rendered) {
        String::new()
    } else {
        format!("<h2>{}</h2>", esc(&meta.title))
    };
    let crumb = format!(
        r#"<span class="crumb"><span class="sep">/</span><a href="/?project={p}">{pl}</a><span class="sep">/</span><span class="current">{slug}</span></span>"#,
        p = qenc(&meta.project),
        pl = esc(&meta.project),
        slug = esc(&meta.slug),
    );
    let mut body_class = "doc-page".to_string();
    if preview_mode {
        body_class.push_str(" is-preview");
    }
    if rendered.has_code {
        body_class.push_str(" has-code");
    }
    if rendered.has_mermaid {
        body_class.push_str(" has-mermaid");
    }
    let kind_label = if preview_mode {
        "HTML (sandboxed preview)"
    } else {
        kind.label()
    };

    shell_ex(
        &meta.title,
        true,
        &format!(
            r#"
<div class="doc-head">
  {title_heading}
  <div class="doc-head-row">
    <p class="meta-line">{kind} · {size} · {when}</p>
    <div class="actions">
      {html_mode_pick}
      {toc_btn}
      {size_control}
      {comments_btn}
      <span class="nav-sep" aria-hidden="true"></span>
      {open_preview_btn}
      <a class="tool-btn" href="{href}/raw">Raw</a>
      {pdf_btn}
      <div class="more-wrap">
        <button type="button" class="tool-btn" id="doc-more-btn" aria-haspopup="true" aria-expanded="false" aria-label="More options">···</button>
        <div class="more-menu" id="doc-more-menu" hidden>
          {theme_pick}
          <button type="button" class="more-item" id="doc-print-btn">Print page</button>
          <div class="more-div"></div>
          <form method="post" action="{href}/delete" id="doc-delete-form">
            <button class="more-item danger" id="doc-delete-btn" type="submit">Delete document</button>
          </form>
        </div>
      </div>
    </div>
  </div>
  {lost_tray}
  {comments_json}
</div>
{body_html}
<nav class="pager">
  {newer}
  <span class="spacer"></span>
  {older}
</nav>
"#,
            title_heading = title_heading,
            kind = esc(kind_label),
            href = esc(&meta.href()),
            size = esc(&human_size(meta.bytes)),
            when = time_el(&meta.updated),
            html_mode_pick = html_mode_pick,
            pdf_btn = pdf_btn,
            open_preview_btn = open_preview_btn,
            toc_btn = toc_btn,
            comments_btn = comments_btn,
            lost_tray = lost_tray,
            comments_json = comments_json,
            size_control = size_control,
            theme_pick = theme_pick,
            body_html = body_html,
            newer = newer_link,
            older = older_link,
        ),
        &body_class,
        extra_css,
        &extra_head,
        &crumb,
    )
}

fn asset_rev(body: &str) -> String {
    asset_rev_bytes(body.as_bytes())
}

fn asset_rev_bytes(body: &[u8]) -> String {
    let mut h: u32 = 2166136261;
    for b in body {
        h ^= u32::from(*b);
        h = h.wrapping_mul(16777619);
    }
    format!("{h:08x}")
}

struct FontFile {
    name: &'static str,
    bytes: &'static [u8],
    style: &'static str,
    weight: u16,
    unicode_range: &'static str,
}

const VI_RANGE: &str = "U+0102-0103, U+0110-0111, U+0128-0129, U+0168-0169, U+01A0-01A1, U+01AF-01B0, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1EA0-1EF9, U+20AB";
const LAT_RANGE: &str = "U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD";

static FONT_FILES: &[FontFile] = &[
    FontFile {
        name: "bevietnampro-400-vi.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-400-vi.woff2"),
        style: "normal",
        weight: 400,
        unicode_range: VI_RANGE,
    },
    FontFile {
        name: "bevietnampro-400.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-400.woff2"),
        style: "normal",
        weight: 400,
        unicode_range: LAT_RANGE,
    },
    FontFile {
        name: "bevietnampro-700-vi.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-700-vi.woff2"),
        style: "normal",
        weight: 700,
        unicode_range: VI_RANGE,
    },
    FontFile {
        name: "bevietnampro-700.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-700.woff2"),
        style: "normal",
        weight: 700,
        unicode_range: LAT_RANGE,
    },
    FontFile {
        name: "bevietnampro-400i-vi.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-400i-vi.woff2"),
        style: "italic",
        weight: 400,
        unicode_range: VI_RANGE,
    },
    FontFile {
        name: "bevietnampro-400i.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-400i.woff2"),
        style: "italic",
        weight: 400,
        unicode_range: LAT_RANGE,
    },
    FontFile {
        name: "bevietnampro-700i-vi.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-700i-vi.woff2"),
        style: "italic",
        weight: 700,
        unicode_range: VI_RANGE,
    },
    FontFile {
        name: "bevietnampro-700i.woff2",
        bytes: include_bytes!("../static/fonts/bevietnampro-700i.woff2"),
        style: "italic",
        weight: 700,
        unicode_range: LAT_RANGE,
    },
];

pub fn font(name: &str) -> Option<&'static [u8]> {
    FONT_FILES.iter().find(|f| f.name == name).map(|f| f.bytes)
}

pub fn font_license() -> &'static str {
    include_str!("../static/fonts/OFL.txt")
}

fn font_faces_css() -> String {
    let mut hash: u32 = 2166136261;
    for file in FONT_FILES {
        for b in file.bytes {
            hash ^= u32::from(*b);
            hash = hash.wrapping_mul(16777619);
        }
    }
    let rev = format!("{hash:08x}");
    let mut css = String::new();
    for file in FONT_FILES {
        css.push_str(&format!(
            r#"@font-face {{
  font-family: "Be Vietnam Pro";
  font-style: {style};
  font-weight: {weight};
  font-display: swap;
  src: url("/static/fonts/{name}?v={rev}") format("woff2");
  unicode-range: {range};
}}
"#,
            style = file.style,
            weight = file.weight,
            name = file.name,
            rev = rev,
            range = file.unicode_range,
        ));
    }
    css
}

fn width_pick() -> &'static str {
    r#"<div class="width-pick" role="radiogroup" aria-label="Page width">
    <input type="radio" name="page-width" id="width-s" value="s" checked>
    <label for="width-s">Narrow</label>
    <input type="radio" name="page-width" id="width-m" value="m">
    <label for="width-m">Medium</label>
    <input type="radio" name="page-width" id="width-l" value="l">
    <label for="width-l">Wide</label>
  </div>"#
}

fn viewport_pick() -> &'static str {
    r#"<div class="viewport-pick" id="preview-viewport" role="group" aria-label="Preview viewport">
    <button type="button" data-viewport="mobile" aria-pressed="false">Mobile</button>
    <button type="button" data-viewport="tablet" aria-pressed="false">Tablet</button>
    <button type="button" data-viewport="full" class="active" aria-pressed="true">Full</button>
  </div>"#
}

fn pdf_action(kind: Kind, meta: &Meta) -> String {
    if matches!(kind, Kind::File) {
        return String::new();
    }
    let name = crate::pdf::filename(&meta.slug);
    format!(
        r#"<a class="tool-btn" href="{href}/pdf" download="{name}" aria-label="Export PDF">PDF</a>"#,
        href = esc(&meta.href()),
        name = esc(&name),
    )
}

fn toc_nav(toc: &[TocItem]) -> String {
    // Skip a lone document title (h1) when there are real sections under it.
    let skip_h1 = toc.iter().any(|t| t.level == 1) && toc.iter().any(|t| t.level > 1);
    let items: Vec<&TocItem> = toc
        .iter()
        .filter(|t| t.level <= 4 && !(skip_h1 && t.level == 1))
        .collect();
    if items.len() < 2 {
        return String::new();
    }
    let lis: String = items
        .iter()
        .map(|t| {
            format!(
                r##"<li class="l{level}"><a href="#{id}">{text}</a></li>"##,
                level = t.level,
                id = esc(&t.id),
                text = esc(&t.text),
            )
        })
        .collect();
    format!(
        r#"<nav class="toc" id="doc-toc" aria-label="On this page">
  <details open>
    <summary>On this page</summary>
    <ol>{lis}</ol>
  </details>
</nav>"#
    )
}

pub fn not_found() -> String {
    shell(
        "gist — missing",
        true,
        "<div class=\"card pad\"><h2>Not found</h2><p class=\"muted\">No document with that slug. <a href=\"/\">Back to inbox</a>.</p></div>",
    )
}

fn human_size(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    if n >= MB {
        format!("{:.1} MB", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1} KB", n as f64 / KB as f64)
    } else {
        format!("{n} B")
    }
}

/// UTC label for when script is off. The instant in `datetime` is what the
/// browser turns into the viewer's local clock.
fn time_el(t: &OffsetDateTime) -> String {
    let iso = t.format(&Rfc3339).unwrap_or_default();
    format!(
        r#"<time datetime="{iso}">{label}</time>"#,
        iso = esc(&iso),
        label = esc(&human_time(t)),
    )
}

fn human_time(t: &OffsetDateTime) -> String {
    let now = OffsetDateTime::now_utc();
    let hm = format_description!("[hour]:[minute]");
    let day = format_description!("[day padding:none] [month repr:short] [year]");
    let clock = t.format(hm).unwrap_or_default();
    if t.date() == now.date() {
        format!("today {clock}")
    } else if now.date().previous_day() == Some(t.date()) {
        format!("yesterday {clock}")
    } else {
        t.format(day)
            .unwrap_or_else(|_| t.format(&Rfc3339).unwrap_or_else(|_| t.to_string()))
    }
}

fn qenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push('+'),
            c => out.push_str(&format!("%{c:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_include_appearance_switch() {
        let html = login(None, None);
        assert!(html.contains("/static/theme.js"));
        assert!(html.contains("id=\"color-scheme\""));
        assert!(html.contains("id=\"font-face\""));
        assert!(html.contains("Tiếng Việt"));
        assert!(html.contains("data-font=\"eng\""));
        assert!(html.contains("html[data-font=\"vie\"]"));
        assert!(html.contains("Be Vietnam Pro"));
        assert!(html.contains("/static/fonts/bevietnampro-400-vi.woff2"));
        assert!(html.contains("html[data-theme=\"dark\"]"));
        assert!(html.contains("html[data-theme=\"auto\"]"));
    }

    #[test]
    fn toc_sticky_styles_are_scoped_to_sidebar() {
        let html = login(None, None);
        assert!(html.contains(".doc-layout > nav.toc { position: sticky;"));
        assert!(!html.contains("\n.toc { position: sticky;"));
        assert!(html.contains(".doc-layout.has-toc article.doc .toc { display: none; }"));
    }

    #[test]
    fn html_document_uses_sidebar_toc() {
        let meta = Meta {
            project: "inbox".into(),
            slug: "cutover.html".into(),
            title: "Cutover".into(),
            content_type: "text/html".into(),
            bytes: 200,
            raw_html: false,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let rendered = crate::render::Rendered {
            html: r##"<nav class="toc"><a href="#s1">Problem</a></nav><h1 id="cutover">Cutover</h1><h2 id="s1">Problem</h2><h2 id="s2">Plan</h2>"##.into(),
            toc: vec![
                TocItem {
                    level: 1,
                    id: "cutover".into(),
                    text: "Cutover".into(),
                },
                TocItem {
                    level: 2,
                    id: "s1".into(),
                    text: "Problem".into(),
                },
                TocItem {
                    level: 2,
                    id: "s2".into(),
                    text: "Plan".into(),
                },
            ],
            has_mermaid: false,
            has_code: false,
        };
        let html = document(&meta, Kind::Html, &rendered, None, None, None, false, 0);
        assert!(html.contains("class=\"doc-layout has-toc\""));
        assert!(html.contains("On this page"));
        assert!(html.contains("/static/doc.js"));
        assert!(html.contains("<article class=\"doc\">"));
        assert!(html.contains("nav class=\"toc\""));
        assert!(html.contains("/d/inbox/cutover.html/pdf"));
        assert!(html.contains("@media print"));
        // The sidebar can be hidden, and the collapsed state has a style rule.
        assert!(html.contains("id=\"toc-toggle\""));
        assert!(html.contains("for=\"toc-toggle\""));
        assert!(html.contains("html[data-toc=\"off\"] .doc-layout > nav.toc,"));
        assert!(html.contains(".doc-head:has(#toc-toggle:not(:checked)) + .doc-layout > nav.toc"));
        assert!(html.contains("href=\"/d/inbox/cutover.html?view=preview\""));
    }

    #[test]
    fn raw_html_preview_renders_sandboxed_iframe_and_viewport_controls() {
        let meta = Meta {
            project: "ui".into(),
            slug: "mockup.html".into(),
            title: "Pricing Mockup".into(),
            content_type: "text/html".into(),
            bytes: 1200,
            raw_html: true,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let html = document(
            &meta,
            Kind::Html,
            &Rendered::default(),
            None,
            None,
            None,
            true,
            2,
        );
        assert!(html.contains("class=\"doc-page is-preview\""));
        assert!(html.contains("class=\"preview-frame\""));
        assert!(html.contains("src=\"/d/ui/mockup.html/preview\""));
        assert!(html.contains("sandbox=\"allow-scripts allow-forms allow-modals allow-popups allow-popups-to-escape-sandbox\""));
        assert!(!html.contains("allow-same-origin"));
        assert!(html.contains("id=\"preview-viewport\""));
        assert!(html.contains("href=\"/d/ui/mockup.html?view=sanitized\""));
        assert!(html.contains("badge-num\">2</span>"));
    }

    #[test]
    fn document_without_toc_has_no_toggle() {
        let meta = Meta {
            project: "inbox".into(),
            slug: "notes.md".into(),
            title: "Notes".into(),
            content_type: "text/markdown".into(),
            bytes: 12,
            raw_html: false,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let html = document(
            &meta,
            Kind::Markdown,
            &Rendered::default(),
            None,
            None,
            None,
            false,
            0,
        );
        assert!(!html.contains("id=\"toc-toggle\""));
    }

    #[test]
    fn mermaid_diagrams_have_zoom_styles() {
        let html = login(None, None);
        assert!(html.contains(".mermaid-toolbar"));
        assert!(html.contains(".mermaid-wrap.is-controls-visible .mermaid-toolbar"));
        assert!(html.contains(".diagram-wrap.is-controls-visible .mermaid-toolbar"));
        assert!(html.contains(".mermaid-toolbar:has(:focus-visible)"));
        assert!(!html.contains("@media (hover: none)"));
        assert!(html.contains(".mermaid-viewport"));
        assert!(html.contains(".mermaid-wrap.is-zoomable svg {"));
        assert!(html.contains(".mermaid-wrap.is-expanded"));
        assert!(html.contains(".mermaid-backdrop"));
        assert!(html.contains("body.has-mermaid-overlay { overflow: hidden; }"));
        assert!(html.contains("touch-action: none"));
        assert!(html.contains("article.doc img { cursor: zoom-in; }"));
        assert!(html.contains(".img-stage img.is-zoomed"));
        assert!(html.contains("body.has-img-overlay { overflow: hidden; }"));
    }

    #[test]
    fn prose_column_is_one_measure() {
        let html = login(None, None);
        assert!(html.contains("font-size: 1rem; line-height: 1.65;"));
        assert!(html.contains("--page: 40rem;"));
        assert!(html.contains("html[data-width=\"m\"] { --page: 60rem; }"));
        assert!(html.contains("html[data-width=\"l\"] { --page: 100%; }"));
        assert!(html.contains("max-width: var(--page);"));
        assert!(html.contains("article.doc h2 { font-size: 1.28rem; margin: 1.7em 0 0.45em; }"));
        assert!(html.contains("color: var(--link);"));
        assert!(!html.contains("--measure"));
        assert!(html.contains("article.doc > * { max-width: none; }"));
    }

    #[test]
    fn document_page_has_three_widths() {
        let meta = Meta {
            project: "inbox".into(),
            slug: "notes.md".into(),
            title: "Notes".into(),
            content_type: "text/markdown".into(),
            bytes: 12,
            raw_html: false,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let html = document(
            &meta,
            Kind::Markdown,
            &Rendered::default(),
            None,
            None,
            None,
            false,
            0,
        );
        assert!(html.contains("role=\"radiogroup\" aria-label=\"Page width\""));
        assert!(html.contains("id=\"width-s\""));
        assert!(html.contains("id=\"width-m\""));
        assert!(html.contains("id=\"width-l\""));
        assert!(html.contains(">Narrow</label>"));
        assert!(html.contains(">Medium</label>"));
        assert!(html.contains(">Wide</label>"));
        assert!(html.contains("html[data-width=\"l\"] .doc-layout.has-toc"));
    }

    #[test]
    fn display_time_is_an_absolute_instant() {
        let t = time::macros::datetime!(2026-01-15 8:05 UTC);
        let html = time_el(&t);
        assert!(html.contains(r#"<time datetime="2026-01-15T08:05:00Z">"#));
        assert!(html.contains(">15 Jan 2026</time>"));
    }

    #[test]
    fn markdown_document_has_pdf_export() {
        let meta = Meta {
            project: "inbox".into(),
            slug: "notes.md".into(),
            title: "Notes".into(),
            content_type: "text/markdown".into(),
            bytes: 12,
            raw_html: false,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let html = document(
            &meta,
            Kind::Markdown,
            &Rendered::default(),
            None,
            None,
            None,
            false,
            0,
        );
        assert!(html.contains("href=\"/d/inbox/notes.md/pdf\""));
        assert!(html.contains("download=\"notes.pdf\""));
        assert!(html.contains("/static/doc.js"));
        assert!(!html.contains("id=\"export-pdf\""));
    }

    #[test]
    fn pdf_document_exports_via_pdf_route() {
        let meta = Meta {
            project: "inbox".into(),
            slug: "report.pdf".into(),
            title: "Report".into(),
            content_type: "application/pdf".into(),
            bytes: 100,
            raw_html: false,
            created: OffsetDateTime::now_utc(),
            updated: OffsetDateTime::now_utc(),
        };
        let html = document(
            &meta,
            Kind::Pdf,
            &Rendered::default(),
            None,
            None,
            None,
            false,
            0,
        );
        assert!(html.contains("download=\"report.pdf\""));
        assert!(html.contains("/d/inbox/report.pdf/pdf"));
        assert!(!html.contains("id=\"export-pdf\""));
    }

    #[test]
    fn login_escapes_error_message() {
        let html = login(Some("<script>alert(1)</script>"), None);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }
}
