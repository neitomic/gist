use crate::config::{self, Config};
use crate::store::{content_type_from_filename, Store};
use std::io::Write;
use std::path::PathBuf;

#[derive(clap::Parser, Debug)]
#[command(
    name = "gist",
    version,
    about = "Token-gated document drop for agents",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(clap::Subcommand, Debug)]
pub enum Command {
    /// Run the inbox server
    Serve {
        /// Overwrite this machine's client credentials without asking
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Upload a file or a page directory (reads ~/.config/gist/config)
    Put {
        /// File to upload, or a directory with index.html / index.md and its media
        file: PathBuf,
        /// Project to group under (default: $GIST_PROJECT, git root name, or inbox)
        #[arg(long, short = 'p')]
        project: Option<String>,
        /// Document slug (default: file name)
        #[arg(long, short)]
        slug: Option<String>,
        /// Title shown in the inbox
        #[arg(long, short)]
        title: Option<String>,
        /// Render HTML as a sandboxed live preview (preserves CSS & JS for UI mockups)
        #[arg(long)]
        raw: bool,
    },
    /// List documents as JSON
    List,
    /// List or update comments attached to a passage
    Comments {
        /// project/slug, or a slug in inbox. Omit to list every open thread.
        target: Option<String>,
        /// Include resolved threads when listing the whole inbox
        #[arg(long)]
        all: bool,
        /// Words the comment is attached to, as shown on the page
        #[arg(long, conflicts_with_all = ["reply", "resolve", "reopen"])]
        quote: Option<String>,
        /// Note text. With --quote this adds a comment. With --reply this replies.
        #[arg(long, conflicts_with_all = ["resolve", "reopen"])]
        body: Option<String>,
        /// Words before the quote, when the quote appears more than once
        #[arg(long, requires = "quote")]
        prefix: Option<String>,
        /// Words after the quote, when the quote appears more than once
        #[arg(long, requires = "quote")]
        suffix: Option<String>,
        /// Comment id to reply to
        #[arg(long, conflicts_with_all = ["quote", "resolve", "reopen"])]
        reply: Option<String>,
        /// Comment id to resolve
        #[arg(long, conflicts_with_all = ["quote", "reply", "reopen", "body"])]
        resolve: Option<String>,
        /// Comment id to reopen
        #[arg(long, conflicts_with_all = ["quote", "reply", "resolve", "body"])]
        reopen: Option<String>,
        /// Name stored on a new note
        #[arg(long)]
        by: Option<String>,
    },
    /// Print export lines for GIST_URL and GIST_TOKEN
    Env,
    /// Install a macOS launchd service, point this CLI at it, and set up agent skills
    Install {
        /// Skip installing agent skills (gist + diagram-design)
        #[arg(long)]
        no_agents: bool,
        /// Only install the gist skill (skip cathrynlavery/diagram-design)
        #[arg(long)]
        only_gist: bool,
    },
    /// Stop and remove the macOS launchd service
    Uninstall,
    /// Write the gist + diagram-design skills where coding agents will read them
    Agents {
        /// Which agents to set up (default: all)
        #[arg(value_enum)]
        targets: Vec<crate::agents::Target>,
        /// Write into this repository instead of the home directory
        #[arg(long, short)]
        project: bool,
        /// Only install the gist skill (skip cathrynlavery/diagram-design)
        #[arg(long)]
        only_gist: bool,
    },
}

pub fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Serve { .. } => unreachable!("serve is handled in main"),
        Command::Put {
            file,
            project,
            slug,
            title,
            raw,
        } => put(file, project, slug, title, raw),
        Command::List => list(),
        Command::Comments {
            target,
            all,
            quote,
            body,
            prefix,
            suffix,
            reply,
            resolve,
            reopen,
            by,
        } => comments(CommentsArgs {
            target,
            all,
            quote,
            body,
            prefix,
            suffix,
            reply,
            resolve,
            reopen,
            by,
        }),
        Command::Env => print_env(),
        Command::Install {
            no_agents,
            only_gist,
        } => {
            crate::service::install()?;
            if !no_agents {
                if let Err(err) = install_agents(&[], false, !only_gist) {
                    eprintln!("gist: could not install agent skills ({err})");
                }
            }
            Ok(())
        }
        Command::Uninstall => crate::service::uninstall(),
        Command::Agents {
            targets,
            project,
            only_gist,
        } => install_agents(&targets, project, !only_gist),
    }
}

fn install_agents(
    targets: &[crate::agents::Target],
    project: bool,
    with_diagram_design: bool,
) -> Result<(), String> {
    // Machine-wide by default: the inbox is per-machine, and a project copy
    // would be committed into an unrelated repository.
    let root = if project {
        project_root()?
    } else {
        crate::agents::home_dir()?
    };
    crate::agents::install(targets, &root, with_diagram_design)
}

/// Skills belong at the top of the repository, not wherever the command
/// happened to be run.
fn project_root() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("current directory: {e}"))?;
    Ok(git_toplevel().unwrap_or(cwd))
}

fn git_toplevel() -> Option<PathBuf> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let root = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if root.is_empty() {
        return None;
    }
    Some(PathBuf::from(root))
}

fn require_config() -> Result<Config, String> {
    let cfg = config::load();
    if !cfg.is_ready() {
        return Err(format!(
            "missing credentials. set GIST_URL and GIST_TOKEN, run `gist install` on macOS, or start the server once so it writes {}",
            config::path().display()
        ));
    }
    Ok(cfg)
}

fn http_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

fn put(
    file: PathBuf,
    project: Option<String>,
    slug: Option<String>,
    title: Option<String>,
    raw: bool,
) -> Result<(), String> {
    let cfg = require_config()?;
    let source = crate::media::collect_upload(&file)?;
    let raw_slug = slug.unwrap_or(source.default_slug);
    let project = project.unwrap_or_else(infer_project);
    Store::validate_project(&project).map_err(|_| format!("invalid project '{project}'"))?;
    let slug = Store::normalize_slug(&raw_slug).ok_or_else(|| {
        format!("invalid slug '{raw_slug}' (use letters, digits, '.', '_' or '-', max 128)")
    })?;
    let ct = content_type_from_filename(&source.type_name);
    if raw && crate::render::view_kind(&ct, &slug) != crate::render::Kind::Html {
        return Err("--raw is only supported for HTML files".to_string());
    }
    let client = http_client();
    let mut req = client
        .put(&format!("{}/d/{project}/{slug}", cfg.cli_url()))
        .header("Authorization", &format!("Bearer {}", cfg.token))
        .header("Content-Type", &ct);
    if let Some(title) = title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("X-Title", &encode_header_value(title));
    }
    if raw {
        req = req.header("X-Gist-Html", "raw");
    }
    // A page upload replaces the previous media set, then sends the files
    // the page references now.
    if source.sync_media {
        req = req.header("X-Gist-Media", "replace");
    }
    let body = send_put(req, &source.body)?;
    for (rel, path) in &source.assets {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let url = format!(
            "{}/d/{project}/{slug}/media/{}",
            cfg.cli_url(),
            crate::media::encode_rel(rel)
        );
        let req = client
            .put(&url)
            .header("Authorization", &format!("Bearer {}", cfg.token))
            .header("Content-Type", &content_type_from_filename(rel));
        send_put(req, &bytes).map_err(|e| format!("{rel}: {e}"))?;
    }
    println!("{body}");
    Ok(())
}

fn send_put(
    req: ureq::RequestBuilder<ureq::typestate::WithBody>,
    bytes: &[u8],
) -> Result<String, String> {
    read_response(req.send(bytes), "upload failed")
}

struct CommentsArgs {
    target: Option<String>,
    all: bool,
    quote: Option<String>,
    body: Option<String>,
    prefix: Option<String>,
    suffix: Option<String>,
    reply: Option<String>,
    resolve: Option<String>,
    reopen: Option<String>,
    by: Option<String>,
}

fn comments(args: CommentsArgs) -> Result<(), String> {
    let cfg = require_config()?;
    let client = http_client();
    let base = cfg.cli_url().trim_end_matches('/').to_string();
    let auth = format!("Bearer {}", cfg.token);
    let writing = args.quote.is_some()
        || args.reply.is_some()
        || args.resolve.is_some()
        || args.reopen.is_some();
    if !writing {
        let url = if let Some(target) = args.target.as_deref() {
            let (project, slug) = split_target(target)?;
            format!("{base}/d/{project}/{slug}/comments")
        } else if args.all {
            format!("{base}/api/comments?status=all")
        } else {
            format!("{base}/api/comments")
        };
        return print_call(client.get(&url).header("Authorization", &auth).call());
    }
    let target = args
        .target
        .as_deref()
        .ok_or_else(|| "pass project/slug for this comment".to_string())?;
    let (project, slug) = split_target(target)?;
    let root = format!("{base}/d/{project}/{slug}/comments");
    let author = args
        .by
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(encode_header_value);
    let post = |url: &str| {
        let mut req = client
            .post(url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json");
        if let Some(by) = author.as_deref() {
            req = req.header("X-Gist-Author", by);
        }
        req
    };
    if let Some(id) = args.resolve.as_deref() {
        let id = validate_comment_id(id)?;
        return print_call(post(&format!("{root}/{id}/resolve")).send("{}"));
    }
    if let Some(id) = args.reopen.as_deref() {
        let id = validate_comment_id(id)?;
        return print_call(post(&format!("{root}/{id}/reopen")).send("{}"));
    }
    if let Some(id) = args.reply.as_deref() {
        let id = validate_comment_id(id)?;
        let body = args
            .body
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "pass --body with --reply".to_string())?;
        let payload = serde_json::json!({ "body": body });
        return print_call(post(&format!("{root}/{id}")).send(payload.to_string()));
    }
    let quote = args
        .quote
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "pass --quote and --body to add a comment".to_string())?;
    let body = args
        .body
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "pass --body with --quote".to_string())?;
    let payload = serde_json::json!({
        "quote": quote,
        "prefix": args.prefix.unwrap_or_default(),
        "suffix": args.suffix.unwrap_or_default(),
        "body": body,
    });
    print_call(post(&root).send(payload.to_string()))
}

fn split_target(target: &str) -> Result<(String, String), String> {
    let target = target.trim().trim_matches('/');
    let (project, slug) = target
        .split_once('/')
        .unwrap_or((crate::store::DEFAULT_PROJECT, target));
    Store::validate_project(project).map_err(|_| format!("invalid project '{project}'"))?;
    let slug = Store::normalize_slug(slug).ok_or_else(|| format!("invalid slug '{slug}'"))?;
    Ok((project.to_string(), slug))
}

fn validate_comment_id(id: &str) -> Result<String, String> {
    let id = id.trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(format!("invalid comment id '{id}'"));
    }
    Ok(id.to_string())
}

fn read_response(
    result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    label: &str,
) -> Result<String, String> {
    let mut resp = result.map_err(|e| format!("{label}: {e}"))?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if !(200..300).contains(&status) {
        return Err(format!("server {status}: {}", body.trim()));
    }
    Ok(body)
}

fn print_call(result: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(), String> {
    let body = read_response(result, "request failed")?;
    if !body.is_empty() {
        println!("{body}");
    }
    Ok(())
}

fn list() -> Result<(), String> {
    let cfg = require_config()?;
    let body = read_response(
        http_client()
            .get(&format!("{}/api/docs", cfg.cli_url()))
            .header("Authorization", &format!("Bearer {}", cfg.token))
            .call(),
        "list failed",
    )?;
    println!("{body}");
    Ok(())
}

fn print_env() -> Result<(), String> {
    let cfg = require_config()?;
    println!("export GIST_URL={}", shell_single(cfg.env_url()));
    println!("export GIST_TOKEN={}", shell_single(&cfg.token));
    let _ = writeln!(std::io::stderr(), "# from {}", config::path().display());
    if cfg.cli_url() != cfg.env_url() {
        let _ = writeln!(
            std::io::stderr(),
            "# this machine's gist put/list use {}",
            cfg.cli_url()
        );
    }
    Ok(())
}

fn infer_project() -> String {
    if let Ok(p) = std::env::var("GIST_PROJECT") {
        let p = p.trim();
        if !p.is_empty() && Store::validate_project(p).is_ok() {
            return p.to_string();
        }
    }
    if let Ok(out) = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
    {
        if out.status.success() {
            let root = String::from_utf8_lossy(&out.stdout);
            let root = root.trim();
            if let Some(name) = std::path::Path::new(root).file_name() {
                let name = name.to_string_lossy();
                if Store::validate_project(&name).is_ok() {
                    return name.into_owned();
                }
            }
        }
    }
    crate::store::DEFAULT_PROJECT.to_string()
}

/// Non-ASCII header values are not legal on the wire. Percent-encode
/// those bytes (and `%`) so the server can decode them back to UTF-8.
fn encode_header_value(value: &str) -> String {
    if value.is_ascii() {
        return value.to_string();
    }
    let mut out = String::new();
    for &b in value.as_bytes() {
        if b.is_ascii() && b != b'%' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn shell_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', r#"'"'"'"#))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn bare_gist_does_not_start_the_server() {
        // No subcommand must show usage, never start an implicit `serve`.
        let err = Cli::try_parse_from(["gist"]).unwrap_err();
        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let shown = err.to_string();
        assert!(shown.contains("serve"), "help should list serve: {shown}");
        assert!(shown.contains("put"), "help should list put: {shown}");
    }

    #[test]
    fn serving_is_explicit() {
        let cli = Cli::try_parse_from(["gist", "serve"]).unwrap();
        assert!(matches!(cli.command, Command::Serve { yes: false }));
    }

    #[test]
    fn cli_subcommands_still_parse() {
        let cli = Cli::try_parse_from(["gist", "put", "notes.md"]).unwrap();
        assert!(matches!(cli.command, Command::Put { raw: false, .. }));
        let cli = Cli::try_parse_from(["gist", "put", "mockup.html", "--raw"]).unwrap();
        assert!(matches!(cli.command, Command::Put { raw: true, .. }));
        let cli = Cli::try_parse_from(["gist", "agents", "--only-gist"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Agents {
                only_gist: true,
                project: false,
                ..
            }
        ));
        let cli = Cli::try_parse_from(["gist", "install", "--no-agents"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Install {
                no_agents: true,
                only_gist: false
            }
        ));
    }

    #[test]
    fn vietnamese_title_is_percent_encoded_for_the_header() {
        assert_eq!(encode_header_value("Notes"), "Notes");
        assert_eq!(
            encode_header_value("Tiếng Việt"),
            "Ti%E1%BA%BFng Vi%E1%BB%87t"
        );
    }

    #[test]
    fn comment_actions_are_mutually_exclusive() {
        let err = Cli::try_parse_from([
            "gist",
            "comments",
            "inbox/notes.md",
            "--quote",
            "hello",
            "--resolve",
            "c12345678",
        ])
        .unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        assert!(validate_comment_id("c1234abcd").is_ok());
        assert!(validate_comment_id("../etc").is_err());
    }

    #[test]
    fn cli_supports_version_flag() {
        let err = Cli::try_parse_from(["gist", "--version"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
        assert!(err.to_string().contains(env!("CARGO_PKG_VERSION")));
    }
}
