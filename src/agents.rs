//! `gist agents` — write the upload contract (and companion diagram-design skill)
//! where coding agents look for skills.
//!
//! The shared `.agents` directory plus Claude, Codex and Grok all load skills
//! from `<root>/.<agent>/skills/<name>/SKILL.md` with the same frontmatter, so
//! one layout serves all of them. gist owns only its own skill folders and never
//! edits an agent's own instructions, such as `AGENTS.md`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DIAGRAM_DESIGN_REPO: &str = "https://github.com/cathrynlavery/diagram-design.git";
pub const DIAGRAM_DESIGN_SUBPATH: &str = "skills/diagram-design";
pub const DIAGRAM_DESIGN_SKILL: &str = "diagram-design";

const FRONTMATTER: &str = "\
---
name: gist
description: >
  Share files and write-ups with the user through their private gist inbox, and
  read, reply to, or resolve review comments on gist documents. Use when you
  have a document to hand over, when the user says \"put this in gist\", \"drop
  this\", \"share the notes\", \"check comments on gist\", or when a
  markdown/html/json result should be read in the browser instead of pasted into
  chat.
---

";

const BODY: &str = include_str!("agent_skill.md");

#[derive(Copy, Clone, PartialEq, Eq, Debug, clap::ValueEnum)]
pub enum Target {
    Agents,
    Claude,
    Codex,
    Grok,
}

impl Target {
    pub const ALL: [Target; 4] = [
        Target::Agents,
        Target::Claude,
        Target::Codex,
        Target::Grok,
    ];

    /// Also the agent's dot-directory: `.agents`, `.claude`, `.codex`, `.grok`.
    pub fn name(self) -> &'static str {
        match self {
            Target::Agents => "agents",
            Target::Claude => "claude",
            Target::Codex => "codex",
            Target::Grok => "grok",
        }
    }

    /// `<root>/.<agent>/skills/<skill>`
    pub fn skill_dir(self, root: &Path, skill: &str) -> PathBuf {
        root.join(format!(".{}/skills/{skill}", self.name()))
    }

    /// `~/.codex/skills/gist/SKILL.md`, or the same path under a repository.
    pub fn path(self, root: &Path) -> PathBuf {
        self.skill_dir(root, "gist").join("SKILL.md")
    }
}

pub fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "HOME is not set".to_string())
}

pub fn skill_file() -> String {
    format!("{FRONTMATTER}{}", BODY.trim_end())
}

pub fn install(targets: &[Target], root: &Path, with_diagram_design: bool) -> Result<(), String> {
    let chosen: Vec<Target> = if targets.is_empty() {
        Target::ALL.to_vec()
    } else {
        let mut v = Vec::with_capacity(targets.len());
        for &t in targets {
            if !v.contains(&t) {
                v.push(t);
            }
        }
        v
    };

    let contents = skill_file();
    for &t in &chosen {
        let path = t.path(root);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&path, &contents).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{:<7} {}", t.name(), path.display());
    }

    if with_diagram_design {
        if let Err(err) = install_diagram_design(&chosen, root) {
            eprintln!(
                "gist: skipped {DIAGRAM_DESIGN_SKILL} skill ({err}); gist skill was still installed"
            );
        }
    }
    Ok(())
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install_diagram_design(chosen: &[Target], root: &Path) -> Result<(), String> {
    let tmp = TempDirGuard(
        std::env::temp_dir().join(format!("gist-diagram-design-{}", nanoid::nanoid!(8))),
    );
    let tmp_str = tmp
        .0
        .to_str()
        .ok_or_else(|| "temp path is not UTF-8".to_string())?;

    run_git(&[
        "clone",
        "--depth",
        "1",
        "--filter=blob:none",
        "--sparse",
        "--no-checkout",
        DIAGRAM_DESIGN_REPO,
        tmp_str,
    ])?;
    run_git(&[
        "-C",
        tmp_str,
        "sparse-checkout",
        "set",
        "--cone",
        DIAGRAM_DESIGN_SUBPATH,
    ])?;
    run_git(&["-C", tmp_str, "checkout"])?;

    let src = tmp.0.join(DIAGRAM_DESIGN_SUBPATH);
    install_diagram_design_from(&src, chosen, root)
}

fn install_diagram_design_from(src: &Path, chosen: &[Target], root: &Path) -> Result<(), String> {
    if !src.join("SKILL.md").is_file() {
        return Err(format!(
            "missing SKILL.md under {}",
            src.display()
        ));
    }
    if chosen.is_empty() {
        return Ok(());
    }

    // Store one canonical copy (preferring `.agents` when selected) and link
    // the remaining targets to it so we do not duplicate ~6 MB per agent.
    let canonical_target = if chosen.contains(&Target::Agents) {
        Target::Agents
    } else {
        chosen[0]
    };
    let canonical = canonical_target.skill_dir(root, DIAGRAM_DESIGN_SKILL);
    remove_existing(&canonical)?;
    if let Some(parent) = canonical.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    copy_dir_all(src, &canonical)?;
    println!("{:<7} {}", canonical_target.name(), canonical.display());

    for &t in chosen {
        if t == canonical_target {
            continue;
        }
        let dest = t.skill_dir(root, DIAGRAM_DESIGN_SKILL);
        remove_existing(&dest)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        link_or_copy_dir(&canonical, &dest)?;
        println!("{:<7} {} -> {}", t.name(), dest.display(), canonical.display());
    }
    Ok(())
}

fn run_git(args: &[&str]) -> Result<(), String> {
    let out = Command::new("git")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("git {}: {e}", args.first().copied().unwrap_or("")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("git exited with {}", out.status)
        } else {
            stderr
        });
    }
    Ok(())
}

fn remove_existing(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || meta.is_file() {
                fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))
            } else {
                fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", src.display()))?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let ft = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", entry.path().display()))?;
        let from = entry.path();
        let to = dst.join(&name);
        if ft.is_dir() {
            copy_dir_all(&from, &to)?;
        } else if ft.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
    }
    Ok(())
}

fn link_or_copy_dir(canonical: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(canonical, dest)
            .map_err(|e| format!("{} -> {}: {e}", dest.display(), canonical.display()))
    }
    #[cfg(not(unix))]
    {
        copy_dir_all(canonical, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_file_has_frontmatter_and_body() {
        let s = skill_file();
        assert!(s.starts_with("---\nname: gist\n"));
        assert!(s.contains("description:"));
        assert!(s.contains("gist put"));
        // One trailing newline at most; the file is written verbatim.
        assert!(!s.ends_with("\n\n"));
    }

    #[test]
    fn every_agent_gets_its_own_skill_file() {
        let root = Path::new("/r");
        assert_eq!(
            Target::Agents.path(root),
            Path::new("/r/.agents/skills/gist/SKILL.md")
        );
        assert_eq!(
            Target::Claude.path(root),
            Path::new("/r/.claude/skills/gist/SKILL.md")
        );
        assert_eq!(
            Target::Codex.path(root),
            Path::new("/r/.codex/skills/gist/SKILL.md")
        );
        assert_eq!(
            Target::Grok.path(root),
            Path::new("/r/.grok/skills/gist/SKILL.md")
        );
    }

    #[test]
    fn nothing_targets_a_shared_instructions_file() {
        // gist owns only its own skill folders; AGENTS.md and CLAUDE.md are the
        // user's and must never be written by this command.
        for t in Target::ALL {
            let p = t.path(Path::new("/r"));
            assert!(p.ends_with("skills/gist/SKILL.md"), "{p:?}");
            let s = p.to_string_lossy();
            assert!(!s.contains("AGENTS.md") && !s.contains("CLAUDE.md"), "{s}");
        }
    }

    #[test]
    fn diagram_design_installs_canonical_and_links_other_targets() {
        let base = std::env::temp_dir().join(format!("gist-agents-test-{}", nanoid::nanoid!(8)));
        let src = base.join("src-skill");
        let root = base.join("home");
        fs::create_dir_all(src.join("references")).unwrap();
        fs::write(src.join("SKILL.md"), "---\nname: diagram-design\n---\n").unwrap();
        fs::write(src.join("references/arch.md"), "# arch").unwrap();

        install_diagram_design_from(&src, &Target::ALL, &root).unwrap();

        let canonical = Target::Agents.skill_dir(&root, DIAGRAM_DESIGN_SKILL);
        assert!(canonical.join("SKILL.md").is_file());
        assert!(canonical.join("references/arch.md").is_file());

        for t in [Target::Claude, Target::Codex, Target::Grok] {
            let dest = t.skill_dir(&root, DIAGRAM_DESIGN_SKILL);
            assert!(dest.join("SKILL.md").is_file(), "{dest:?}");
            #[cfg(unix)]
            assert!(
                fs::symlink_metadata(&dest)
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{dest:?} should symlink to canonical"
            );
        }

        // Re-running overwrites existing copy and symlinks cleanly.
        fs::write(src.join("references/arch.md"), "# arch v2").unwrap();
        install_diagram_design_from(&src, &Target::ALL, &root).unwrap();
        assert_eq!(
            fs::read_to_string(
                Target::Claude
                    .skill_dir(&root, DIAGRAM_DESIGN_SKILL)
                    .join("references/arch.md")
            )
            .unwrap(),
            "# arch v2"
        );

        // Selecting a single non-Agents target does not create `.agents/`.
        let root2 = base.join("home-claude-only");
        install_diagram_design_from(&src, &[Target::Claude], &root2).unwrap();
        assert!(Target::Claude
            .skill_dir(&root2, DIAGRAM_DESIGN_SKILL)
            .join("SKILL.md")
            .is_file());
        assert!(!root2.join(".agents").exists());

        let _ = fs::remove_dir_all(&base);
    }
}
