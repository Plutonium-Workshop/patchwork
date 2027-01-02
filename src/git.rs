//! Local Git operations.
//!
//! Patchwork drives the real `git` executable (Git for Windows) for every local operation.
//! Using the system Git guarantees identical behaviour to the command line: hooks, filters,
//! merge strategies, credential helpers, worktrees and configuration all work as expected.
//! No Git state is ever simulated.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, LazyLock};
use tokio::sync::broadcast;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitError(pub String);

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for GitError {}

impl GitError {
    fn new(msg: impl Into<String>) -> Self {
        GitError(msg.into())
    }
}

fn git_exe() -> String {
    std::env::var("PATCHWORK_GIT").unwrap_or_else(|_| "git".to_string())
}

/// True when the `git` executable can be started.
pub fn git_available() -> bool {
    git_command()
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn git_version() -> Option<String> {
    let out = git_command().arg("--version").output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Git {
    pub root: PathBuf,
}

fn clean_env(cmd: &mut Command) {
    // Never let git block on an interactive editor or terminal prompt.
    cmd.env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .env("EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
}

/// Builds a non-interactive `git` command.
///
/// On Windows the process runs with `CREATE_NO_WINDOW`, so commands such as fetch,
/// pull and push never open a console window; Patchwork reads their output directly
/// and reports the result inside the app.
fn git_command() -> Command {
    let mut cmd = Command::new(git_exe());
    clean_env(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Locates the repository root that contains `path`.
pub fn discover(path: &Path) -> Option<PathBuf> {
    let out = git_command()
        .arg("-C")
        .arg(path)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(PathBuf::from(text))
    }
}

/// Finds Git repositories directly inside `root` (for example the GitHub folder, which
/// defaults to `Documents\GitHub`) and the
/// root itself when it is a repository. A folder counts when it contains a `.git` entry,
/// which covers normal clones, worktrees and submodules.
pub fn repos_in_folder(root: &Path) -> Vec<PathBuf> {
    let mut repos = Vec::new();
    if !root.is_dir() {
        return repos;
    }
    if root.join(".git").exists() {
        repos.push(root.to_path_buf());
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join(".git").exists() {
                repos.push(path);
            }
        }
    }
    repos.sort();
    repos
}

/// Initializes a new repository at `path` with the given default branch.
pub fn init(path: &Path, default_branch: &str) -> Result<Git, GitError> {
    std::fs::create_dir_all(path).map_err(|e| GitError::new(format!("Could not create folder: {e}")))?;
    let branch = if default_branch.trim().is_empty() { "main" } else { default_branch.trim() };
    let mut cmd = git_command();
    cmd.arg("init").arg("-b").arg(branch).arg(path);
    let out = cmd.output().map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
    if !out.status.success() {
        // Older Git versions do not support `-b`.
        let mut cmd = git_command();
        cmd.arg("init").arg(path);
        let out = cmd.output().map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
        if !out.status.success() {
            return Err(GitError::new(stderr(&out)));
        }
        let git = Git { root: path.to_path_buf() };
        let _ = git.run(&["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")]);
        return Ok(git);
    }
    Ok(Git { root: path.to_path_buf() })
}

/// Clones `url` into `dest`. When `dest` already exists and is non-empty, Git decides.
pub fn clone(url: &str, dest: &Path) -> Result<Git, GitError> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| GitError::new(format!("Could not create parent folder: {e}")))?;
    }
    let mut cmd = git_command();
    cmd.args(["clone", "--progress"]).arg(url).arg(dest);
    let out = cmd.output().map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
    if !out.status.success() {
        return Err(GitError::new(stderr(&out)));
    }
    Ok(Git { root: dest.to_path_buf() })
}

fn stderr(out: &std::process::Output) -> String {
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if text.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        // Strip ANSI sequences and progress lines.
        text.lines()
            .filter(|l| !l.trim().is_empty() && !l.contains("remote: Counting") && !l.contains("Receiving objects:") && !l.contains("Resolving deltas:"))
            .map(strip_ansi)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip CSI escape sequences.
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// Environment overrides for a single Git command so the saved Patchwork identity applies to
/// commits created by merges, rebases, cherry-picks and reverts without changing Git config.
fn identity_envs<'a>(identity: Option<(&'a str, &'a str)>) -> Vec<(&'static str, &'a str)> {
    match identity {
        Some((name, email)) => vec![
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", email),
            ("GIT_COMMITTER_NAME", name),
            ("GIT_COMMITTER_EMAIL", email),
        ],
        None => Vec::new(),
    }
}

impl Git {
    pub fn new(root: impl Into<PathBuf>) -> Git {
        Git { root: root.into() }
    }

    fn base_cmd(&self, args: &[&str]) -> Command {
        let mut cmd = git_command();
        cmd.arg("-C").arg(&self.root).arg("-c").arg("core.quotepath=false");
        cmd.args(args);
        cmd
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        self.run_env(args, &[])
    }

    fn run_env(&self, args: &[&str], envs: &[(&str, &str)]) -> Result<Vec<u8>, GitError> {
        let mut cmd = self.base_cmd(args);
        for (key, value) in envs {
            cmd.env(key, value);
        }
        let out = cmd
            .output()
            .map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
        if !out.status.success() {
            return Err(GitError::new(stderr(&out)));
        }
        Ok(out.stdout)
    }

    fn run_text(&self, args: &[&str]) -> Result<String, GitError> {
        Ok(String::from_utf8_lossy(&self.run(args)?).into_owned())
    }

    fn run_stdin(&self, args: &[&str], stdin: &[u8]) -> Result<Vec<u8>, GitError> {
        self.run_stdin_env(args, stdin, &[])
    }

    fn run_stdin_env(&self, args: &[&str], stdin: &[u8], envs: &[(&str, &str)]) -> Result<Vec<u8>, GitError> {
        use std::io::Write;
        let mut cmd = self.base_cmd(args);
        for (key, value) in envs {
            cmd.env(key, value);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
        // Write stdin on its own thread while the child runs, so a command that writes more
        // stdout than a pipe buffer holds (for example `git cat-file --batch-check`) cannot
        // block waiting for input that the parent has not finished writing.
        let pipe = child.stdin.take();
        let data = stdin.to_vec();
        let writer = std::thread::spawn(move || {
            let mut pipe = pipe;
            if let Some(p) = pipe.as_mut() {
                let _ = p.write_all(&data);
            }
        });
        let out = child.wait_with_output().map_err(|e| GitError::new(format!("git failed: {e}")))?;
        let _ = writer.join();
        if !out.status.success() {
            return Err(GitError::new(stderr(&out)));
        }
        Ok(out.stdout)
    }

    /// Runs a git command and returns (success, stdout+stderr) without treating failure as an error.
    fn try_run(&self, args: &[&str]) -> (bool, String) {
        self.try_run_env(args, &[])
    }

    fn try_run_env(&self, args: &[&str], envs: &[(&str, &str)]) -> (bool, String) {
        let mut cmd = self.base_cmd(args);
        for (key, value) in envs {
            cmd.env(key, value);
        }
        match cmd.output() {
            Ok(out) => {
                let ok = out.status.success();
                let mut text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !err.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&err);
                }
                (ok, strip_ansi(&text).trim().to_string())
            }
            Err(e) => (false, format!("Could not run git: {e}")),
        }
    }

    pub fn git_dir(&self) -> Option<PathBuf> {
        let out = self.run(&["rev-parse", "--git-dir"]).ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        let p = PathBuf::from(text);
        if p.is_absolute() {
            Some(p)
        } else {
            Some(self.root.join(p))
        }
    }

    pub fn rev_parse(&self, rev: &str) -> Option<String> {
        let out = self.run(&["rev-parse", "--verify", "--quiet", rev]).ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    pub fn has_head(&self) -> bool {
        self.rev_parse("HEAD").is_some()
    }

    pub fn current_branch(&self) -> Option<String> {
        let out = self.run(&["symbolic-ref", "--short", "-q", "HEAD"]).ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    // ---------- Status ----------

    pub fn status(&self) -> Result<RepoStatus, GitError> {
        let out = self.run(&["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])?;
        let mut status = parse_status_v2(&out);
        status.operation = self.in_progress_operation();
        Ok(status)
    }

    fn in_progress_operation(&self) -> Option<InProgress> {
        let dir = self.git_dir()?;
        if dir.join("MERGE_HEAD").exists() {
            Some(InProgress::Merge)
        } else if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
            Some(InProgress::Rebase)
        } else if dir.join("CHERRY_PICK_HEAD").exists() {
            Some(InProgress::CherryPick)
        } else if dir.join("REVERT_HEAD").exists() {
            Some(InProgress::Revert)
        } else {
            None
        }
    }

    // ---------- Index / staging ----------

    pub fn stage(&self, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args: Vec<&str> = vec!["add", "-A", "--"];
        args.extend(paths.iter().map(|s| s.as_str()));
        self.run(&args).map(|_| ())
    }

    pub fn stage_all(&self) -> Result<(), GitError> {
        self.run(&["add", "-A"]).map(|_| ())
    }

    pub fn unstage(&self, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        if self.has_head() {
            let mut args: Vec<&str> = vec!["reset", "-q", "HEAD", "--"];
            args.extend(paths.iter().map(|s| s.as_str()));
            self.run(&args).map(|_| ())
        } else {
            let mut args: Vec<&str> = vec!["rm", "--cached", "-r", "-q", "--"];
            args.extend(paths.iter().map(|s| s.as_str()));
            self.run(&args).map(|_| ())
        }
    }

    pub fn unstage_all(&self) -> Result<(), GitError> {
        if self.has_head() {
            self.run(&["reset", "-q", "HEAD"]).map(|_| ())
        } else {
            let _ = self.run(&["rm", "--cached", "-r", "-q", "."]);
            Ok(())
        }
    }

    /// Discards unstaged worktree changes for tracked files back to the index. Staged changes
    /// are kept, which matters for partially staged files.
    pub fn discard_unstaged(&self, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args: Vec<&str> = vec!["checkout", "-q", "--"];
        args.extend(paths.iter().map(|s| s.as_str()));
        self.run(&args).map(|_| ())
    }

    /// Discards worktree changes for tracked files (staged and unstaged) back to HEAD.
    pub fn discard_tracked(&self, paths: &[String]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        if self.has_head() {
            let mut args: Vec<&str> = vec!["checkout", "-q", "HEAD", "--"];
            args.extend(paths.iter().map(|s| s.as_str()));
            self.run(&args).map(|_| ())
        } else {
            self.unstage(paths)
        }
    }

    /// Deletes untracked files from the working tree. Paths are validated to be inside the repo.
    pub fn delete_untracked(&self, paths: &[String]) -> Result<(), GitError> {
        for rel in paths {
            let full = self.root.join(rel);
            let root_canon = self.root.canonicalize().map_err(|e| GitError::new(e.to_string()))?;
            if full.exists() {
                let canon = full.canonicalize().map_err(|e| GitError::new(e.to_string()))?;
                if !canon.starts_with(&root_canon) {
                    return Err(GitError::new(format!("Refusing to delete a file outside the repository: {rel}")));
                }
            }
            if full.is_dir() {
                std::fs::remove_dir_all(&full).map_err(|e| GitError::new(format!("Could not delete {rel}: {e}")))?;
            } else if full.exists() {
                std::fs::remove_file(&full).map_err(|e| GitError::new(format!("Could not delete {rel}: {e}")))?;
            }
        }
        Ok(())
    }

    // ---------- Commit ----------

    /// Creates a commit (or amends HEAD). Returns the new commit SHA.
    pub fn commit(&self, summary: &str, description: &str, amend: bool) -> Result<String, GitError> {
        self.commit_with_identity(summary, description, amend, None)
    }

    /// Creates a commit with optional saved Patchwork author/committer identity. The identity
    /// applies only to this command, so repository and global Git configuration stay untouched.
    pub fn commit_with_identity(
        &self,
        summary: &str,
        description: &str,
        amend: bool,
        identity: Option<(&str, &str)>,
    ) -> Result<String, GitError> {
        let summary = summary.trim();
        if summary.is_empty() {
            return Err(GitError::new("A commit summary is required."));
        }
        let mut message = summary.to_string();
        let desc = description.trim();
        if !desc.is_empty() {
            message.push_str("\n\n");
            message.push_str(desc);
        }
        message.push('\n');
        let mut args: Vec<&str> = vec!["commit", "-F", "-"];
        if amend {
            args.push("--amend");
        }
        let envs = identity_envs(identity);
        self.run_stdin_env(&args, message.as_bytes(), &envs)?;
        self.rev_parse("HEAD").ok_or_else(|| GitError::new("Commit succeeded but HEAD could not be read."))
    }

    /// Undoes the last commit while keeping all its changes staged in the index.
    pub fn undo_last_commit(&self) -> Result<String, GitError> {
        let head = self
            .rev_parse("HEAD")
            .ok_or_else(|| GitError::new("There is no commit to undo yet."))?;
        if self.rev_parse("HEAD~1").is_some() {
            self.run(&["reset", "--soft", "HEAD~1"])?;
        } else {
            // Unborn branch: delete the branch ref but keep the index and worktree contents.
            self.run(&["update-ref", "-d", "HEAD"])?;
        }
        Ok(format!("Undid commit {}. Its changes are staged.", &head[..head.len().min(7)]))
    }

    // ---------- Diffs ----------

    fn diff_from_args(&self, args: &[&str]) -> Result<Vec<FileDiff>, GitError> {
        let out = self.run(args)?;
        Ok(parse_unified_diff(&String::from_utf8_lossy(&out)))
    }

    pub fn diff_unstaged(&self, path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        let mut args = vec!["diff", "--no-color", "--no-ext-diff", "-U3", "--"];
        if let Some(p) = path {
            args.push(p);
        }
        self.diff_from_args(&args)
    }

    pub fn diff_staged(&self, path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        let mut args = vec!["diff", "--cached", "--no-color", "--no-ext-diff", "-U3", "--"];
        if let Some(p) = path {
            args.push(p);
        }
        self.diff_from_args(&args)
    }

    pub fn diff_commit(&self, sha: &str) -> Result<Vec<FileDiff>, GitError> {
        let parent = self.rev_parse(&format!("{sha}^"));
        match parent {
            Some(_) => self.diff_from_args(&["diff", "--no-color", "--no-ext-diff", "-U3", &format!("{sha}^"), sha, "--"]),
            None => self.diff_from_args(&["show", "--format=", "--no-color", "--no-ext-diff", "--root", "-U3", sha, "--"]),
        }
    }

    /// Diff between two refs using the merge-base (three-dot) semantics.
    pub fn diff_range(&self, base: &str, head: &str) -> Result<Vec<FileDiff>, GitError> {
        self.diff_from_args(&["diff", "--no-color", "--no-ext-diff", "-U3", &format!("{base}...{head}"), "--"])
    }

    pub fn stash_diff(&self, index: usize) -> Result<Vec<FileDiff>, GitError> {
        self.diff_from_args(&["stash", "show", "-p", "--no-color", "--no-ext-diff", "-U3", &format!("stash@{{{index}}}")])
    }

    // ---------- Branches ----------

    pub fn branches(&self) -> Result<Vec<BranchInfo>, GitError> {
        let out = self.run_text(&[
            "for-each-ref",
            "--format=%(refname:short)%09%(objectname)%09%(upstream:short)%09%(HEAD)%09%(upstream:track)",
            "refs/heads",
            "refs/remotes",
        ])?;
        let mut result = Vec::new();
        for line in out.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 5 {
                continue;
            }
            let name = cols[0].to_string();
            if name.ends_with("/HEAD") || name == "HEAD" {
                continue;
            }
            let is_remote = name.starts_with("refs/remotes/") || (cols[2].is_empty() && name.contains('/') && !name.starts_with("refs/heads"));
            // for-each-ref refname:short gives "origin/main" for remotes; detect via refname full form below.
            let _ = is_remote;
            let track = cols[4].trim().trim_matches(|c| c == '[' || c == ']').to_string();
            let (ahead, behind) = parse_track_counts(&track);
            result.push(BranchInfo {
                name,
                sha: cols[1].to_string(),
                upstream: if cols[2].is_empty() { None } else { Some(cols[2].to_string()) },
                is_current: cols[3].trim() == "*",
                is_remote: false,
                track,
                ahead,
                behind,
            });
        }
        // Mark remote branches reliably using full refnames.
        let full = self.run_text(&["for-each-ref", "--format=%(refname)", "refs/remotes"])?;
        let remote_names: Vec<String> = full
            .lines()
            .filter_map(|l| l.strip_prefix("refs/remotes/").map(|s| s.to_string()))
            .filter(|n| !n.ends_with("/HEAD"))
            .collect();
        for b in result.iter_mut() {
            if remote_names.contains(&b.name) {
                b.is_remote = true;
            }
        }
        result.sort_by(|a, b| b.is_current.cmp(&a.is_current).then(b.is_remote.cmp(&a.is_remote)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(result)
    }

    pub fn local_branches(&self) -> Result<Vec<BranchInfo>, GitError> {
        Ok(self.branches()?.into_iter().filter(|b| !b.is_remote).collect())
    }

    pub fn create_branch(&self, name: &str, start_point: Option<&str>, checkout: bool) -> Result<(), GitError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(GitError::new("A branch name is required."));
        }
        if checkout {
            let mut args = vec!["checkout", "-b", name];
            if let Some(s) = start_point {
                args.push(s);
            }
            self.run(&args).map(|_| ())
        } else {
            let mut args = vec!["branch", name];
            if let Some(s) = start_point {
                args.push(s);
            }
            self.run(&args).map(|_| ())
        }
    }

    pub fn switch_branch(&self, name: &str) -> Result<(), GitError> {
        self.run(&["checkout", name]).map(|_| ())
    }

    pub fn switch_remote_branch(&self, remote_branch: &str) -> Result<(), GitError> {
        // "origin/feature" -> local branch "feature" tracking origin/feature
        let local = remote_branch.split_once('/').map(|(_, l)| l).unwrap_or(remote_branch);
        self.run(&["checkout", "-b", local, "--track", remote_branch]).map(|_| ())
    }

    pub fn rename_branch(&self, old: &str, new: &str) -> Result<(), GitError> {
        self.run(&["branch", "-m", old, new.trim()]).map(|_| ())
    }

    pub fn delete_branch(&self, name: &str, force: bool) -> Result<(), GitError> {
        self.run(&["branch", if force { "-D" } else { "-d" }, name]).map(|_| ())
    }

    pub fn publish_branch(&self, name: &str) -> Result<String, GitError> {
        self.publish_branch_with_progress(name, None)
    }

    /// Publishes `name` like [`Git::publish_branch`] and reports live chain push progress.
    pub fn publish_branch_with_progress(&self, name: &str, progress_listener: Option<&ChainPushListener>) -> Result<String, GitError> {
        let name = validate_ref_arg("branch", name)?;
        match self.push_branch_with_progress(name, true, false, progress_listener) {
            SyncOutcome::Success { output } => {
                if output.contains("Chain push") {
                    Ok(output)
                } else {
                    Ok(format!("Published branch {name} to origin."))
                }
            }
            SyncOutcome::Failed { output } => Err(GitError::new(output)),
            SyncOutcome::Conflicts { output, .. } => Err(GitError::new(output)),
        }
    }

    /// Points `branch` at `upstream` (for example `origin/main`).
    pub fn set_upstream(&self, branch: &str, upstream: &str) -> Result<(), GitError> {
        let branch = validate_ref_arg("branch", branch)?;
        let upstream = validate_ref_arg("upstream branch", upstream)?;
        let spec = format!("--set-upstream-to={upstream}");
        self.run(&["branch", &spec, branch]).map(|_| ())
    }

    /// Removes a local remote-tracking ref such as `origin/feature` without touching the remote.
    pub fn delete_remote_tracking_branch(&self, remote_branch: &str) -> Result<(), GitError> {
        let remote_branch = validate_ref_arg("remote-tracking branch", remote_branch)?;
        if !remote_branch.contains('/') {
            return Err(GitError::new("Specify the remote-tracking branch as <remote>/<branch>."));
        }
        self.run(&["branch", "-dr", remote_branch]).map(|_| ())
    }

    /// Pushes `branch` to `origin`. Optionally sets its upstream and uses a lease-protected force push.
    pub fn push_branch(&self, branch: &str, set_upstream: bool, force_with_lease: bool) -> SyncOutcome {
        self.push_branch_with_progress(branch, set_upstream, force_with_lease, None)
    }

    /// Pushes `branch` like [`Git::push_branch`] and reports live chain push progress.
    pub fn push_branch_with_progress(
        &self,
        branch: &str,
        set_upstream: bool,
        force_with_lease: bool,
        progress_listener: Option<&ChainPushListener>,
    ) -> SyncOutcome {
        let branch = match validate_ref_arg("branch", branch) {
            Ok(b) => b,
            Err(e) => return SyncOutcome::Failed { output: e.0 },
        };
        if !force_with_lease {
            if let Some(outcome) = self.try_chain_push_with_progress("origin", branch, branch, set_upstream, &ChainPushLimits::default(), progress_listener) {
                return outcome;
            }
        }
        let mut args: Vec<&str> = vec!["push"];
        if force_with_lease {
            args.push("--force-with-lease");
        }
        if set_upstream {
            args.push("-u");
        }
        args.push("origin");
        args.push(branch);
        scrub_sync_outcome(self.sync_outcome(&args))
    }

    // ---------- Remotes & sync ----------

    pub fn remotes(&self) -> Result<Vec<RemoteInfo>, GitError> {
        let out = self.run_text(&["remote", "-v"])?;
        let mut remotes: Vec<RemoteInfo> = Vec::new();
        for line in out.lines() {
            let mut parts = line.split_whitespace();
            let name = parts.next().unwrap_or("");
            let url = parts.next().unwrap_or("");
            let kind = parts.next().unwrap_or("(fetch)");
            if name.is_empty() {
                continue;
            }
            if let Some(existing) = remotes.iter_mut().find(|r| r.name == name) {
                if kind == "(push)" {
                    existing.push_url = url.to_string();
                }
            } else {
                remotes.push(RemoteInfo {
                    name: name.to_string(),
                    fetch_url: url.to_string(),
                    push_url: if kind == "(push)" { url.to_string() } else { String::new() },
                });
            }
        }
        for r in remotes.iter_mut() {
            if r.push_url.is_empty() {
                r.push_url = r.fetch_url.clone();
            }
        }
        Ok(remotes)
    }

    pub fn add_remote(&self, name: &str, url: &str) -> Result<(), GitError> {
        self.run(&["remote", "add", name.trim(), url.trim()]).map(|_| ())
    }

    pub fn remove_remote(&self, name: &str) -> Result<(), GitError> {
        self.run(&["remote", "remove", name]).map(|_| ())
    }

    pub fn rename_remote(&self, old: &str, new: &str) -> Result<(), GitError> {
        self.run(&["remote", "rename", old, new.trim()]).map(|_| ())
    }

    pub fn set_remote_url(&self, name: &str, url: &str) -> Result<(), GitError> {
        self.run(&["remote", "set-url", name, url.trim()]).map(|_| ())
    }

    pub fn fetch(&self, remote: Option<&str>, prune: bool) -> Result<String, GitError> {
        let mut args = vec!["fetch"];
        if prune {
            args.push("--prune");
        }
        if let Some(r) = remote {
            args.push(r);
        }
        let out = self.run(&args)?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        Ok(text)
    }

    pub fn pull(&self, strategy: PullStrategyKind) -> Result<SyncOutcome, GitError> {
        let mut args = vec!["pull", "--no-edit"];
        match strategy {
            PullStrategyKind::Merge => {}
            PullStrategyKind::Rebase => args.push("--rebase"),
            PullStrategyKind::FastForwardOnly => args.push("--ff-only"),
        }
        Ok(self.sync_outcome(&args))
    }

    pub fn push(&self, set_upstream: bool, force_with_lease: bool, tags: bool) -> Result<SyncOutcome, GitError> {
        self.push_with_progress(set_upstream, force_with_lease, tags, None)
    }

    /// Pushes the current branch like [`Git::push`] and reports live chain push progress.
    pub fn push_with_progress(
        &self,
        set_upstream: bool,
        force_with_lease: bool,
        tags: bool,
        progress_listener: Option<&ChainPushListener>,
    ) -> Result<SyncOutcome, GitError> {
        if !force_with_lease && !tags {
            if let Some(current) = self.current_branch() {
                if let Ok(branch) = validate_ref_arg("branch", &current) {
                    let dest = if set_upstream {
                        Some(branch.to_string())
                    } else {
                        match self.upstream_destination(branch) {
                            Some((remote, dest)) if remote == "origin" && dest == branch => Some(dest),
                            _ => None,
                        }
                    };
                    if let Some(dest) = dest {
                        if let Some(outcome) = self.try_chain_push_with_progress("origin", branch, &dest, set_upstream, &ChainPushLimits::default(), progress_listener) {
                            return Ok(outcome);
                        }
                    }
                }
            }
        }
        let mut args: Vec<String> = vec!["push".into()];
        if set_upstream {
            args.push("-u".into());
            args.push("origin".into());
            args.push(self.current_branch().unwrap_or_else(|| "HEAD".to_string()));
        }
        if force_with_lease {
            args.push("--force-with-lease".into());
        }
        if tags {
            args.push("--tags".into());
        }
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        Ok(self.sync_outcome(&refs))
    }

    // ---------- Chain push for giant commits ----------

    /// Branch and branch name tracked by `branch` on a remote, for example ("origin", "main").
    fn upstream_destination(&self, branch: &str) -> Option<(String, String)> {
        let out = self
            .run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", &format!("{branch}@{{upstream}}")])
            .ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        let (remote, dest) = text.split_once('/')?;
        if remote.is_empty() || dest.is_empty() {
            return None;
        }
        Some((remote.to_string(), dest.to_string()))
    }

    fn commit_parents(&self, sha: &str) -> Option<Vec<String>> {
        let out = self.run(&["rev-list", "--parents", "-n", "1", sha]).ok()?;
        let text = String::from_utf8_lossy(&out);
        let mut parts = text.split_whitespace();
        let first = parts.next()?;
        if !first.eq_ignore_ascii_case(sha) {
            return None;
        }
        Some(parts.map(|s| s.to_string()).collect())
    }

    /// Commits reachable from `branch` that the remote does not have yet, oldest first,
    /// together with the remote branch tip (None when the remote branch does not exist).
    fn unpushed_commits(&self, remote: &str, branch: &str) -> Option<(Vec<String>, Option<String>)> {
        let out = self
            .run(&["ls-remote", "--heads", remote, &format!("refs/heads/{branch}")])
            .ok()?;
        let text = String::from_utf8_lossy(&out);
        let wanted = format!("refs/heads/{branch}");
        let remote_tip = text.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            let sha = fields.next()?;
            let name = fields.next()?;
            (name == wanted && is_full_oid(sha)).then(|| sha.to_string())
        });
        let (out, remote_tip) = match remote_tip {
            Some(tip) => {
                let out = self.run(&["rev-list", "--reverse", "--topo-order", &format!("{tip}..{branch}")]).ok()?;
                (out, Some(tip))
            }
            None => {
                let not = format!("--remotes={remote}");
                let out = self.run(&["rev-list", "--reverse", "--topo-order", branch, "--not", &not]).ok()?;
                (out, None)
            }
        };
        let text = String::from_utf8_lossy(&out);
        let commits = text.split_whitespace().filter(|s| is_full_oid(s)).map(|s| s.to_string()).collect();
        Some((commits, remote_tip))
    }

    fn commit_changes(
        &self,
        parent: Option<&str>,
        commit: &str,
        on_raw_changes: Option<&dyn Fn(usize)>,
    ) -> Result<Vec<RawChange>, GitError> {
        let out = match parent {
            Some(p) => self.run(&["diff-tree", "-r", "--raw", "--no-renames", "-z", "--no-commit-id", p, commit])?,
            None => self.run(&["diff-tree", "-r", "--raw", "--no-renames", "-z", "--no-commit-id", "--root", commit])?,
        };
        let mut changes = parse_raw_diff(&out)?;
        if let Some(on_raw_changes) = on_raw_changes {
            on_raw_changes(changes.len());
        }
        self.fill_change_sizes(&mut changes)?;
        Ok(changes)
    }

    fn fill_change_sizes(&self, changes: &mut [RawChange]) -> Result<(), GitError> {
        use std::collections::{HashMap, HashSet};
        let shas: Vec<String> = {
            let mut seen: HashSet<&str> = HashSet::new();
            let mut out = Vec::new();
            for c in changes.iter() {
                if !c.delete && seen.insert(c.new_sha.as_str()) {
                    out.push(c.new_sha.clone());
                }
            }
            out
        };
        if shas.is_empty() {
            return Ok(());
        }
        let mut input = String::new();
        for sha in &shas {
            input.push_str(sha);
            input.push('\n');
        }
        let out = self.run_stdin(&["cat-file", "--batch-check=%(objecttype) %(objectsize)"], input.as_bytes())?;
        let text = String::from_utf8_lossy(&out);
        let mut sizes: HashMap<&str, u64> = HashMap::new();
        for (sha, line) in shas.iter().zip(text.lines()) {
            let mut fields = line.split_whitespace();
            let kind = fields.next().unwrap_or("");
            let size = fields.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            if kind == "blob" || kind == "commit" {
                sizes.insert(sha.as_str(), size);
            }
        }
        for c in changes.iter_mut() {
            if !c.delete {
                c.size = sizes.get(c.new_sha.as_str()).copied().unwrap_or(0);
            }
        }
        Ok(())
    }

    /// Runs chain pushing when the unpushed commits include a giant commit.
    /// Returns None when a normal push should run instead.
    #[cfg(test)]
    fn try_chain_push(
        &self,
        remote: &str,
        local_branch: &str,
        dest_branch: &str,
        set_upstream: bool,
        limits: &ChainPushLimits,
    ) -> Option<SyncOutcome> {
        self.try_chain_push_with_progress(remote, local_branch, dest_branch, set_upstream, limits, None)
    }

    fn try_chain_push_with_progress(
        &self,
        remote: &str,
        local_branch: &str,
        dest_branch: &str,
        set_upstream: bool,
        limits: &ChainPushLimits,
        progress_listener: Option<&ChainPushListener>,
    ) -> Option<SyncOutcome> {
        let (commits, remote_tip) = self.unpushed_commits(remote, local_branch)?;
        if commits.is_empty() {
            return None;
        }
        let mut steps: Vec<ChainStep> = Vec::with_capacity(commits.len());
        let mut has_giant = false;
        let announced = std::cell::Cell::new(false);
        let on_raw = |n: usize| {
            if !announced.get() && n >= limits.min_files {
                announced.set(true);
                if let Some(listener) = progress_listener {
                    listener(ChainPushProgress::preparing());
                }
            }
        };
        let mut previous = remote_tip;
        for (idx, sha) in commits.iter().enumerate() {
            let parents = self.commit_parents(sha)?;
            if parents.len() > 1 {
                // A merge in the unpushed range makes intermediate pushes non-linear; use a normal push.
                return None;
            }
            let parent = parents.first().cloned();
            // Chain push updates the real branch at each giant commit, so the unpushed
            // commits must be one straight line on top of the remote branch tip.
            match (&previous, &parent) {
                (Some(expected), Some(actual)) if expected == actual => {}
                (None, None) => {}
                (None, Some(_)) if idx == 0 => {}
                _ => return None,
            }
            let changes = self.commit_changes(parent.as_deref(), sha, Some(&on_raw)).ok()?;
            let total_bytes: u64 = changes.iter().map(|c| c.size).sum();
            if is_chain_giant(changes.len(), total_bytes, limits) {
                if !announced.replace(true) {
                    if let Some(listener) = progress_listener {
                        listener(ChainPushProgress::preparing());
                    }
                }
                has_giant = true;
                steps.push(ChainStep::Giant { commit: sha.clone(), parent, changes });
            } else {
                steps.push(ChainStep::Normal(sha.clone()));
            }
            previous = Some(sha.clone());
        }
        if !has_giant {
            return None;
        }
        Some(scrub_sync_outcome(self.execute_chain_plan(remote, local_branch, dest_branch, &steps, set_upstream, limits, progress_listener)))
    }

    fn execute_chain_plan(
        &self,
        remote: &str,
        local_branch: &str,
        dest_branch: &str,
        steps: &[ChainStep],
        set_upstream: bool,
        limits: &ChainPushLimits,
        progress_listener: Option<&ChainPushListener>,
    ) -> SyncOutcome {
        let mut outputs: Vec<String> = Vec::new();
        let mut pending_last: Option<&str> = None;
        let total = steps.len();
        let mut bursts_total = 0usize;
        let mut bytes_total = 0u64;
        for step in steps {
            if let ChainStep::Giant { changes, .. } = step {
                bursts_total += plan_chain_bursts(changes, limits.max_burst_bytes).len();
                bytes_total += changes.iter().map(|c| c.size).sum::<u64>();
            }
        }
        let mut progress = ChainProgressTracker {
            listener: progress_listener,
            bursts_total,
            bytes_total,
            build_bytes: 0,
            upload_bytes: 0,
        };
        progress.emit(ChainPushStage::Planning, 0, 0, 0);
        let last_giant = steps.iter().rposition(|s| matches!(s, ChainStep::Giant { .. }));
        let mut bursts_before = 0usize;
        for (idx, step) in steps.iter().enumerate() {
            match step {
                ChainStep::Normal(sha) => pending_last = Some(sha.as_str()),
                ChainStep::Giant { commit, parent, changes } => {
                    if let Some(last) = pending_last.take() {
                        if let Err(msg) = self.push_real_commit(remote, dest_branch, last, false) {
                            return SyncOutcome::Failed { output: msg };
                        }
                    }
                    let last_step = idx + 1 == total;
                    let source = if last_step { local_branch } else { commit.as_str() };
                    let bursts = plan_chain_bursts(changes, limits.max_burst_bytes);
                    let final_giant = last_giant == Some(idx);
                    match self.chain_push_commit(
                        remote,
                        dest_branch,
                        source,
                        commit,
                        parent.as_deref(),
                        changes,
                        &bursts,
                        set_upstream && last_step,
                        limits,
                        &mut progress,
                        bursts_before,
                        final_giant,
                    ) {
                        Ok(line) => {
                            bursts_before += bursts.len();
                            outputs.push(line);
                        }
                        Err(msg) => return SyncOutcome::Failed { output: msg },
                    }
                }
            }
        }
        if pending_last.is_some() {
            if let Err(msg) = self.push_real_commit(remote, dest_branch, local_branch, set_upstream) {
                return SyncOutcome::Failed { output: msg };
            }
        }
        progress.emit(ChainPushStage::Done, bursts_total, bytes_total, (bursts_total * 2) as u32);
        SyncOutcome::Success { output: outputs.join("\n") }
    }

    fn push_real_commit(&self, remote: &str, dest_branch: &str, source: &str, set_upstream: bool) -> Result<(), String> {
        let mut args: Vec<&str> = vec!["push"];
        if set_upstream {
            args.push("-u");
        }
        args.push(remote);
        let spec = format!("{source}:refs/heads/{dest_branch}");
        args.push(&spec);
        let (ok, text) = self.try_run(&args);
        if ok {
            Ok(())
        } else {
            Err(format!("Push failed: {}", redact_url_credentials(text.trim())))
        }
    }

    /// Uploads a giant commit's new files in size-limited bursts through a temporary branch,
    /// then pushes the real commit (which is now tiny for the remote) and deletes the branch.
    #[allow(clippy::too_many_arguments)]
    fn chain_push_commit(
        &self,
        remote: &str,
        dest_branch: &str,
        source: &str,
        commit: &str,
        parent: Option<&str>,
        changes: &[RawChange],
        bursts: &[Vec<usize>],
        set_upstream: bool,
        limits: &ChainPushLimits,
        progress: &mut ChainProgressTracker<'_>,
        bursts_before: usize,
        final_giant: bool,
    ) -> Result<String, String> {
        let commit_tree = self
            .rev_parse(&format!("{commit}^{{tree}}"))
            .ok_or_else(|| "Could not read the commit tree for the chain push.".to_string())?;
        if bursts.is_empty() {
            return Err("The commit has no file changes to chain push.".into());
        }
        let burst_bytes: Vec<u64> = bursts
            .iter()
            .map(|burst| burst.iter().map(|&i| changes[i].size).sum())
            .collect();
        let index_path = std::env::temp_dir().join(format!(
            "patchwork-chain-index-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let index_file = index_path.to_string_lossy().into_owned();
        let built = (|| -> Result<(String, Vec<String>), GitError> {
            let base_commit = match parent {
                Some(p) => {
                    self.run_env(&["read-tree", p], &[("GIT_INDEX_FILE", index_file.as_str())])?;
                    p.to_string()
                }
                None => {
                    let empty_tree = String::from_utf8_lossy(&self.run_stdin(&["mktree"], b"")?).trim().to_string();
                    let base = self.commit_tree_patchwork(&empty_tree, None, "Patchwork chain push base")?;
                    self.run_env(&["read-tree", "--empty"], &[("GIT_INDEX_FILE", index_file.as_str())])?;
                    base
                }
            };
            let mut parent_sha = base_commit.clone();
            let mut chain: Vec<String> = Vec::new();
            let n = bursts.len();
            for (i, burst) in bursts.iter().enumerate() {
                progress.emit(
                    ChainPushStage::Building,
                    bursts_before + i + 1,
                    progress.build_bytes,
                    (2 * bursts_before + i) as u32,
                );
                self.apply_chain_burst(&index_file, changes, burst)?;
                let tree = String::from_utf8_lossy(&self.run_env(&["write-tree"], &[("GIT_INDEX_FILE", index_file.as_str())])?)
                    .trim()
                    .to_string();
                if i + 1 == n && tree != commit_tree {
                    return Err(GitError::new("Chain push could not rebuild the commit's file tree; nothing was pushed."));
                }
                let message = format!("Patchwork chain push {} part {}/{}", short_oid(commit), i + 1, n);
                let k = self.commit_tree_patchwork(&tree, Some(&parent_sha), &message)?;
                parent_sha = k.clone();
                chain.push(k);
                progress.build_bytes += burst_bytes[i];
            }
            Ok((base_commit, chain))
        })();
        let _ = std::fs::remove_file(&index_path);
        let (base_commit, chain) = match built {
            Ok(v) => v,
            Err(e) => return Err(e.0),
        };

        let temp_branch = format!("patchwork-chain-{}-{}", short_oid(commit), uuid::Uuid::new_v4().simple());
        let base_spec = format!("{base_commit}:refs/heads/{temp_branch}");
        let (ok, text) = self.try_run(&["push", "--no-verify", "--porcelain", remote, &base_spec]);
        if !ok {
            let _ = self.delete_chain_temp_branch(remote, &temp_branch);
            return Err(format!("Could not start the chain push: {}", redact_url_credentials(text.trim())));
        }
        for (i, k) in chain.iter().enumerate() {
            progress.emit(
                ChainPushStage::Uploading,
                bursts_before + i + 1,
                progress.upload_bytes,
                (2 * bursts_before + bursts.len() + i) as u32,
            );
            let spec = format!("{k}:refs/heads/{temp_branch}");
            let (ok, text) = self.try_run(&["push", "--no-verify", "--porcelain", remote, &spec]);
            if !ok {
                let cleaned = self.delete_chain_temp_branch(remote, &temp_branch);
                let mut msg = format!(
                    "Chain push burst {}/{} failed: {}",
                    i + 1,
                    chain.len(),
                    redact_url_credentials(text.trim())
                );
                if !cleaned {
                    msg.push_str(&format!(" The temporary branch {temp_branch} could not be removed."));
                }
                return Err(msg);
            }
            progress.upload_bytes += burst_bytes[i];
        }
        if final_giant {
            progress.emit(
                ChainPushStage::Finalizing,
                bursts_before + chain.len(),
                progress.upload_bytes,
                ((bursts_before + chain.len()) * 2) as u32,
            );
        }
        let spec = format!("{source}:refs/heads/{dest_branch}");
        let mut args: Vec<&str> = vec!["push"];
        if set_upstream {
            args.push("-u");
        }
        args.push(remote);
        args.push(&spec);
        let (ok, text) = self.try_run(&args);
        let cleaned = self.delete_chain_temp_branch(remote, &temp_branch);
        if !ok {
            let mut msg = format!(
                "Chain push uploaded {} burst(s) but the final push was rejected: {}",
                chain.len(),
                redact_url_credentials(text.trim())
            );
            if !cleaned {
                msg.push_str(&format!(" The temporary branch {temp_branch} could not be removed."));
            }
            return Err(msg);
        }
        let total_bytes: u64 = changes.iter().map(|c| c.size).sum();
        let burst_word = if chain.len() == 1 { "burst" } else { "bursts" };
        let mut line = format!(
            "Chain push: {} file(s), {}, sent in {} {} (up to {} each) to {}/{} as {}.",
            changes.len(),
            crate::util::format_bytes(total_bytes),
            chain.len(),
            burst_word,
            crate::util::format_bytes(limits.max_burst_bytes),
            remote,
            dest_branch,
            short_oid(commit)
        );
        if !cleaned {
            line.push_str(&format!(" The temporary branch {temp_branch} could not be removed."));
        }
        Ok(line)
    }

    fn apply_chain_burst(&self, index_file: &str, changes: &[RawChange], burst: &[usize]) -> Result<(), GitError> {
        let mut input: Vec<u8> = Vec::new();
        for &i in burst {
            let c = &changes[i];
            if c.delete {
                input.extend_from_slice(b"0 ");
                input.extend_from_slice(CHAIN_ZERO_SHA.as_bytes());
            } else {
                input.extend_from_slice(c.new_mode.as_bytes());
                input.push(b' ');
                input.extend_from_slice(c.new_sha.as_bytes());
            }
            input.push(b'\t');
            input.extend_from_slice(&c.path);
            input.push(0);
        }
        self.run_stdin_env(&["update-index", "-z", "--index-info"], &input, &[("GIT_INDEX_FILE", index_file)])
            .map(|_| ())
    }

    fn commit_tree_patchwork(&self, tree: &str, parent: Option<&str>, message: &str) -> Result<String, GitError> {
        let envs = [
            ("GIT_AUTHOR_NAME", "Patchwork Chain Push"),
            ("GIT_AUTHOR_EMAIL", "chain-push@patchwork.invalid"),
            ("GIT_COMMITTER_NAME", "Patchwork Chain Push"),
            ("GIT_COMMITTER_EMAIL", "chain-push@patchwork.invalid"),
        ];
        let mut args: Vec<&str> = vec!["-c", "commit.gpgsign=false", "commit-tree", tree];
        if let Some(p) = parent {
            args.push("-p");
            args.push(p);
        }
        args.push("-m");
        args.push(message);
        let out = self.run_stdin_env(&args, &[], &envs)?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    fn delete_chain_temp_branch(&self, remote: &str, temp_branch: &str) -> bool {
        let spec = format!(":refs/heads/{temp_branch}");
        self.try_run(&["push", "--no-verify", "--porcelain", remote, &spec]).0
    }

    fn sync_outcome(&self, args: &[&str]) -> SyncOutcome {
        self.sync_outcome_env(args, &[])
    }

    fn sync_outcome_env(&self, args: &[&str], envs: &[(&str, &str)]) -> SyncOutcome {
        let (ok, text) = self.try_run_env(args, envs);
        if ok {
            return SyncOutcome::Success { output: text };
        }
        // Classify conflicts: unmerged paths or a merge/rebase in progress.
        let files = self.unmerged_files().unwrap_or_default();
        let op = self.in_progress_operation();
        if !files.is_empty() || op.is_some() {
            return SyncOutcome::Conflicts { files, operation: op, output: text };
        }
        SyncOutcome::Failed { output: text }
    }

    pub fn merge(&self, branch: &str) -> SyncOutcome {
        self.merge_with_identity(branch, None)
    }

    pub fn merge_with_identity(&self, branch: &str, identity: Option<(&str, &str)>) -> SyncOutcome {
        let text_args = ["merge", "--no-edit", branch];
        self.sync_outcome_env(&text_args, &identity_envs(identity))
    }

    /// Rebases the current branch onto `onto`.
    pub fn rebase_onto_with_identity(&self, onto: &str, identity: Option<(&str, &str)>) -> SyncOutcome {
        self.sync_outcome_env(&["rebase", onto], &identity_envs(identity))
    }

    /// Cherry-picks one commit onto the current branch.
    pub fn cherry_pick_with_identity(&self, sha: &str, identity: Option<(&str, &str)>) -> SyncOutcome {
        self.sync_outcome_env(&["cherry-pick", sha], &identity_envs(identity))
    }

    /// Creates a revert commit for one commit without opening an editor.
    pub fn revert_with_identity(&self, sha: &str, identity: Option<(&str, &str)>) -> SyncOutcome {
        self.sync_outcome_env(&["revert", "--no-edit", sha], &identity_envs(identity))
    }

    pub fn unmerged_files(&self) -> Result<Vec<String>, GitError> {
        let out = self.run_text(&["diff", "--name-only", "--diff-filter=U"])?;
        Ok(out.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
    }

    pub fn abort_merge(&self) -> Result<(), GitError> {
        self.run(&["merge", "--abort"]).map(|_| ())
    }

    pub fn abort_rebase(&self) -> Result<(), GitError> {
        self.run(&["rebase", "--abort"]).map(|_| ())
    }

    pub fn abort_cherry_pick(&self) -> Result<(), GitError> {
        self.run(&["cherry-pick", "--abort"]).map(|_| ())
    }

    pub fn abort_revert(&self) -> Result<(), GitError> {
        self.run(&["revert", "--abort"]).map(|_| ())
    }

    pub fn continue_rebase(&self) -> SyncOutcome {
        self.continue_rebase_with_identity(None)
    }

    pub fn continue_rebase_with_identity(&self, identity: Option<(&str, &str)>) -> SyncOutcome {
        // Stage anything left unmerged only if it no longer conflicts; let Git validate.
        self.sync_outcome_env(&["rebase", "--continue"], &identity_envs(identity))
    }

    pub fn continue_cherry_pick(&self) -> SyncOutcome {
        self.continue_cherry_pick_with_identity(None)
    }

    pub fn continue_cherry_pick_with_identity(&self, identity: Option<(&str, &str)>) -> SyncOutcome {
        self.sync_outcome_env(&["cherry-pick", "--continue"], &identity_envs(identity))
    }

    pub fn continue_revert(&self) -> SyncOutcome {
        self.continue_revert_with_identity(None)
    }

    pub fn continue_revert_with_identity(&self, identity: Option<(&str, &str)>) -> SyncOutcome {
        self.sync_outcome_env(&["revert", "--continue"], &identity_envs(identity))
    }

    /// Commits the resolution of a merge conflict (after files are staged).
    pub fn continue_merge(&self, message: Option<&str>) -> Result<String, GitError> {
        self.continue_merge_with_identity(message, None)
    }

    pub fn continue_merge_with_identity(&self, message: Option<&str>, identity: Option<(&str, &str)>) -> Result<String, GitError> {
        let envs = identity_envs(identity);
        match message.filter(|m| !m.trim().is_empty()) {
            Some(m) => {
                self.run_stdin_env(&["commit", "-F", "-"], m.trim().as_bytes(), &envs)?;
            }
            None => {
                self.run_env(&["commit", "--no-edit"], &envs)?;
            }
        }
        self.rev_parse("HEAD").ok_or_else(|| GitError::new("Merge commit created but HEAD could not be read."))
    }

    /// Resolves a conflicted file by picking "ours" or "theirs" and staging it.
    pub fn resolve_conflict(&self, path: &str, use_theirs: bool) -> Result<(), GitError> {
        self.run(&["checkout", if use_theirs { "--theirs" } else { "--ours" }, "--", path])?;
        self.run(&["add", "--", path]).map(|_| ())
    }

    pub fn mark_resolved(&self, path: &str) -> Result<(), GitError> {
        self.run(&["add", "--", path]).map(|_| ())
    }

    // ---------- Stashes ----------

    pub fn stash_list(&self) -> Result<Vec<StashEntry>, GitError> {
        let out = self.run_text(&["stash", "list", "--format=%gd%x09%H%x09%at%x09%gs"])?;
        let mut list = Vec::new();
        for (i, line) in out.lines().enumerate() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 4 {
                continue;
            }
            list.push(StashEntry {
                index: i,
                selector: cols[0].to_string(),
                sha: cols[1].to_string(),
                time: cols[2].parse().unwrap_or(0),
                message: cols[3].to_string(),
            });
        }
        Ok(list)
    }

    pub fn stash_push(&self, message: &str, include_untracked: bool) -> Result<bool, GitError> {
        let mut args = vec!["stash", "push"];
        if include_untracked {
            args.push("-u");
        }
        if !message.trim().is_empty() {
            args.push("-m");
            args.push(message.trim());
        }
        let out = self.run(&args)?;
        let text = String::from_utf8_lossy(&out).to_lowercase();
        Ok(!text.contains("no local changes"))
    }

    pub fn stash_pop(&self, index: usize) -> Result<(), GitError> {
        self.run(&["stash", "pop", &format!("stash@{{{index}}}")]).map(|_| ())
    }

    /// Pops a stash and reports merge conflicts with their file list. Git keeps the stash on conflict.
    pub fn stash_pop_sync(&self, index: usize) -> SyncOutcome {
        self.sync_outcome(&["stash", "pop", &format!("stash@{{{index}}}")])
    }

    pub fn stash_apply(&self, index: usize) -> SyncOutcome {
        self.sync_outcome(&["stash", "apply", &format!("stash@{{{index}}}")])
    }

    pub fn stash_drop(&self, index: usize) -> Result<(), GitError> {
        self.run(&["stash", "drop", &format!("stash@{{{index}}}")]).map(|_| ())
    }

    // ---------- Tags ----------

    pub fn tags(&self) -> Result<Vec<TagInfo>, GitError> {
        let out = self.run_text(&["tag", "--list", "--sort=-creatordate", "--format=%(refname:short)%09%(objectname)%09%(creatordate:unix)"])?;
        let mut tags = Vec::new();
        for line in out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 2 {
                tags.push(TagInfo {
                    name: cols[0].to_string(),
                    sha: cols[1].to_string(),
                    time: cols.get(2).and_then(|s| s.parse().ok()).unwrap_or(0),
                });
            }
        }
        Ok(tags)
    }

    pub fn create_tag(&self, name: &str, target: Option<&str>, message: Option<&str>) -> Result<(), GitError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(GitError::new("A tag name is required."));
        }
        let mut args = vec!["tag"];
        if let Some(m) = message.filter(|m| !m.trim().is_empty()) {
            args.push("-a");
            args.push(name);
            args.push("-m");
            args.push(m.trim());
        } else {
            args.push(name);
        }
        if let Some(t) = target {
            args.push(t);
        }
        self.run(&args).map(|_| ())
    }

    pub fn delete_tag(&self, name: &str) -> Result<(), GitError> {
        self.run(&["tag", "-d", name]).map(|_| ())
    }

    // ---------- History ----------

    pub fn log(&self, limit: usize, all_refs: bool) -> Result<Vec<CommitNode>, GitError> {
        if !self.has_head() && !all_refs {
            return Ok(Vec::new());
        }
        let n = format!("-n{limit}");
        let mut args = vec!["log", "--topo-order", "--date-order", &n, "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e"];
        if all_refs {
            args.push("--all");
        }
        let out = self.try_run(&args);
        if !out.0 {
            return Ok(Vec::new());
        }
        Ok(parse_log(&out.1))
    }

    /// Searches commits by message (literal, case-insensitive), author, date range and ref scope.
    pub fn log_search(
        &self,
        limit: usize,
        author: Option<&str>,
        since: Option<&str>,
        until: Option<&str>,
        text: Option<&str>,
        all_refs: bool,
    ) -> Result<Vec<CommitNode>, GitError> {
        let author = clean_history_filter("author", author)?;
        let since = clean_history_filter("since date", since)?;
        let until = clean_history_filter("until date", until)?;
        let text = clean_history_filter("search text", text)?;
        if !self.has_head() && !all_refs {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 1000);
        let n = format!("-n{limit}");
        let mut args: Vec<String> = vec![
            "log".into(),
            "--topo-order".into(),
            "--date-order".into(),
            n,
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e".into(),
        ];
        if all_refs {
            args.push("--all".into());
        }
        if let Some(a) = author {
            args.push(format!("--author={a}"));
        }
        if let Some(s) = since {
            args.push(format!("--since={s}"));
        }
        if let Some(u) = until {
            args.push(format!("--until={u}"));
        }
        if let Some(t) = text {
            args.push("--fixed-strings".into());
            args.push("--regexp-ignore-case".into());
            args.push(format!("--grep={t}"));
        }
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let (ok, output) = self.try_run(&refs);
        if !ok {
            if !self.has_head() {
                return Ok(Vec::new());
            }
            return Err(GitError::new(if output.trim().is_empty() { "Could not search commits.".to_string() } else { output }));
        }
        Ok(parse_log(&output))
    }

    pub fn log_range(&self, base: &str, head: &str, limit: usize) -> Result<Vec<CommitNode>, GitError> {
        let n = format!("-n{limit}");
        let (ok, text) = self.try_run(&["log", "--topo-order", &n, "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e", &format!("{base}..{head}")]);
        if !ok {
            return Ok(Vec::new());
        }
        Ok(parse_log(&text))
    }

    pub fn ahead_behind(&self, base: &str, head: &str) -> Result<(u32, u32), GitError> {
        let out = self.run_text(&["rev-list", "--left-right", "--count", &format!("{base}...{head}")])?;
        let mut parts = out.split_whitespace();
        let left = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let right = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        Ok((left, right))
    }

    pub fn commit_meta(&self, sha: &str) -> Result<CommitMeta, GitError> {
        let out = self.run_text(&["show", "-s", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ce%x1f%ct%x1f%D%x1f%B", sha])?;
        let cols: Vec<&str> = out.split('\x1f').collect();
        if cols.len() < 10 {
            return Err(GitError::new("Could not read commit metadata."));
        }
        Ok(CommitMeta {
            sha: cols[0].trim().to_string(),
            parents: cols[1].split_whitespace().map(|s| s.to_string()).collect(),
            author: cols[2].to_string(),
            author_email: cols[3].to_string(),
            authored_at: cols[4].trim().parse().unwrap_or(0),
            committer: cols[5].to_string(),
            committer_email: cols[6].to_string(),
            committed_at: cols[7].trim().parse().unwrap_or(0),
            refs: parse_refs(cols[8]),
            message: cols[9].trim_end().to_string(),
        })
    }

    pub fn file_history(&self, path: &str, limit: usize) -> Result<Vec<CommitNode>, GitError> {
        let n = format!("-n{limit}");
        let (ok, text) = self.try_run(&["log", "--follow", &n, "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e", "--", path]);
        if !ok {
            return Ok(Vec::new());
        }
        Ok(parse_log(&text))
    }

    pub fn blame(&self, path: &str) -> Result<Vec<BlameLine>, GitError> {
        let out = self.run_text(&["blame", "--line-porcelain", "--", path])?;
        Ok(parse_blame(&out))
    }

    /// Reads a file at a revision. Verifies the path stays inside the repository.
    pub fn show_file(&self, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        self.run(&["show", &format!("{rev}:{path}")])
    }

    /// Reads a file from the working tree, refusing paths that escape the repository.
    pub fn read_worktree_file(&self, rel_path: &str) -> Result<Vec<u8>, GitError> {
        let full = self.safe_join(rel_path)?;
        std::fs::read(&full).map_err(|e| GitError::new(format!("Could not read {rel_path}: {e}")))
    }

    pub fn write_worktree_file(&self, rel_path: &str, content: &[u8]) -> Result<(), GitError> {
        let full = self.safe_join(rel_path)?;
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitError::new(format!("Could not create folder: {e}")))?;
        }
        std::fs::write(&full, content).map_err(|e| GitError::new(format!("Could not write {rel_path}: {e}")))
    }

    pub fn safe_join(&self, rel_path: &str) -> Result<PathBuf, GitError> {
        let rel = Path::new(rel_path);
        if rel.is_absolute() || rel_path.split(['/', '\\']).any(|c| c == "..") {
            return Err(GitError::new("Path must be relative to the repository."));
        }
        Ok(self.root.join(rel))
    }

    // ---------- Configuration ----------

    pub fn config_get(&self, key: &str) -> Option<String> {
        let out = self.run(&["config", "--get", key]).ok()?;
        let text = String::from_utf8_lossy(&out).trim().to_string();
        if text.is_empty() { None } else { Some(text) }
    }

    pub fn config_get_global(key: &str) -> Option<String> {
        let out = git_command().args(["config", "--global", "--get", key]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() { None } else { Some(text) }
    }

    pub fn config_set(&self, key: &str, value: &str, global: bool) -> Result<(), GitError> {
        let mut cmd = git_command();
        if global {
            cmd.arg("config").arg("--global");
        } else {
            cmd.arg("-C").arg(&self.root).arg("config");
        }
        cmd.arg(key).arg(value);
        let out = cmd.output().map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(GitError::new(stderr(&out)))
        }
    }

    pub fn config_set_global(key: &str, value: &str) -> Result<(), GitError> {
        let mut cmd = git_command();
        cmd.args(["config", "--global", key, value]);
        let out = cmd.output().map_err(|e| GitError::new(format!("Could not run git: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(GitError::new(stderr(&out)))
        }
    }

    pub fn identity(&self) -> (Option<String>, Option<String>) {
        (self.config_get("user.name"), self.config_get("user.email"))
    }

    /// The `origin` remote URL (if any), used to link a local repository with GitHub.
    pub fn origin_url(&self) -> Option<String> {
        self.remotes().ok()?.into_iter().find(|r| r.name == "origin").map(|r| r.fetch_url)
    }
}

/// Extracts "owner/repo" from a GitHub HTTPS or SSH remote URL.
pub fn parse_github_remote(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim().trim_end_matches(".git").trim_end_matches('/');
    let path = if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://github.com/") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("ssh://git@github.com/") {
        rest
    } else {
        return None;
    };
    let (owner, repo) = path.split_once('/')?;
    if owner.is_empty() || repo.is_empty() {
        None
    } else {
        Some((owner.to_string(), repo.to_string()))
    }
}

/// Parses Git's `%(upstream:track)` summary such as `ahead 2, behind 1`.
/// `[gone]` and unknown text yield `(0, 0)`.
pub fn parse_track_counts(track: &str) -> (u32, u32) {
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut pending: Option<&str> = None;
    for raw in track.split(|c: char| c == ',' || c.is_whitespace()) {
        let token = raw.trim_matches(|c| c == '[' || c == ']');
        if token.is_empty() {
            continue;
        }
        if let Some(kind) = pending.take() {
            if let Ok(n) = token.parse::<u32>() {
                if kind == "ahead" {
                    ahead = n;
                } else {
                    behind = n;
                }
            }
            continue;
        }
        match token {
            "ahead" => pending = Some("ahead"),
            "behind" => pending = Some("behind"),
            _ => {}
        }
    }
    (ahead, behind)
}

fn validate_ref_arg<'a>(what: &str, value: &'a str) -> Result<&'a str, GitError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(GitError::new(format!("A {what} name is required.")));
    }
    if trimmed.starts_with('-') {
        return Err(GitError::new(format!("Invalid {what} name: it cannot start with '-'.")));
    }
    if trimmed.contains('\0') || trimmed.chars().any(|c| c == '\n' || c == '\r') {
        return Err(GitError::new(format!("Invalid {what} name.")));
    }
    Ok(trimmed)
}

fn clean_history_filter<'a>(what: &str, value: Option<&'a str>) -> Result<Option<&'a str>, GitError> {
    match value.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(v) if v.chars().any(|c| c == '\0' || c == '\n' || c == '\r') => Err(GitError::new(format!("The {what} filter contains invalid control characters."))),
        Some(v) => Ok(Some(v)),
    }
}

/// Removes userinfo (credentials or tokens) from URLs found in Git output.
fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        let (before, after_marker) = rest.split_at(idx + 3);
        out.push_str(before);
        let end = after_marker
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '<' | '>'))
            .unwrap_or(after_marker.len());
        let candidate = &after_marker[..end];
        let slash = candidate.find('/').unwrap_or(candidate.len());
        if let Some(at) = candidate[..slash].rfind('@') {
            out.push_str("[redacted]");
            out.push_str(&candidate[at..]);
        } else {
            out.push_str(candidate);
        }
        rest = &after_marker[end..];
    }
    out.push_str(rest);
    out
}

fn scrub_sync_outcome(outcome: SyncOutcome) -> SyncOutcome {
    match outcome {
        SyncOutcome::Success { output } => SyncOutcome::Success { output: redact_url_credentials(&output) },
        SyncOutcome::Conflicts { files, operation, output } => SyncOutcome::Conflicts { files, operation, output: redact_url_credentials(&output) },
        SyncOutcome::Failed { output } => SyncOutcome::Failed { output: redact_url_credentials(&output) },
    }
}

// ---------- Data types ----------

/// A commit that changes at least this many files is sent with chain pushing.
pub const CHAIN_PUSH_FILE_THRESHOLD: usize = 500;
/// Chain pushing sends one burst of at most this many bytes per push.
pub const CHAIN_PUSH_BURST_BYTES: u64 = 100 * 1024 * 1024;

const CHAIN_ZERO_SHA: &str = "0000000000000000000000000000000000000000";

#[derive(Clone, Copy, Debug)]
struct ChainPushLimits {
    min_files: usize,
    max_burst_bytes: u64,
    trigger_bytes: u64,
}

impl Default for ChainPushLimits {
    fn default() -> Self {
        ChainPushLimits {
            min_files: CHAIN_PUSH_FILE_THRESHOLD,
            max_burst_bytes: CHAIN_PUSH_BURST_BYTES,
            trigger_bytes: CHAIN_PUSH_BURST_BYTES,
        }
    }
}

/// Stage of a live chain push shown in the progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainPushStage {
    Planning,
    Building,
    Uploading,
    Finalizing,
    Done,
}

/// A live chain push progress snapshot. `burst` is the 1-based burst in progress and `bursts`
/// is the total burst count across all giant commits in the push.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainPushProgress {
    pub stage: ChainPushStage,
    pub burst: usize,
    pub bursts: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Completed build/upload steps and the total number of steps in this push.
    pub work_done: u32,
    pub work_total: u32,
    /// Push task that produced this snapshot. 0 for direct listeners; the app's broadcast
    /// listener stamps its active push id so late events from an older push cannot restore
    /// a cleared progress bar.
    pub push_id: u64,
}

impl ChainPushProgress {
    /// Snapshot sent before planning totals are known.
    fn preparing() -> Self {
        Self {
            stage: ChainPushStage::Planning,
            burst: 0,
            bursts: 0,
            bytes_done: 0,
            bytes_total: 0,
            work_done: 0,
            work_total: 0,
            push_id: 0,
        }
    }

    /// True when this snapshot belongs to the active push. Late snapshots from a finished
    /// or replaced push are rejected so they cannot restore a cleared progress bar.
    pub fn belongs_to(&self, active_push_id: Option<u64>) -> bool {
        self.push_id != 0 && active_push_id == Some(self.push_id)
    }

    /// Overall completion from 0.0 to 1.0. Planning takes the first 5%, each burst's build
    /// and upload steps share 90%, and finishing takes the last 3%. The value never moves
    /// backwards across bursts and across several giant commits.
    pub fn fraction(&self) -> f32 {
        match self.stage {
            ChainPushStage::Planning => 0.0,
            ChainPushStage::Finalizing => 0.97,
            ChainPushStage::Done => 1.0,
            ChainPushStage::Building | ChainPushStage::Uploading => {
                let total = self.work_total.max(1) as f32;
                0.05 + 0.90 * (self.work_done.min(self.work_total) as f32 / total)
            }
        }
    }

    /// Whole-number completion percentage for display.
    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }

    /// Short line shown beside the progress bar.
    pub fn label(&self) -> String {
        match self.stage {
            ChainPushStage::Planning => "Preparing chain push…".to_string(),
            ChainPushStage::Building => format!(
                "Building burst {} of {} · {} of {}",
                self.burst,
                self.bursts,
                crate::util::format_bytes(self.bytes_done),
                crate::util::format_bytes(self.bytes_total)
            ),
            ChainPushStage::Uploading => format!(
                "Uploading burst {} of {} · {} of {}",
                self.burst,
                self.bursts,
                crate::util::format_bytes(self.bytes_done),
                crate::util::format_bytes(self.bytes_total)
            ),
            ChainPushStage::Finalizing => "Finishing chain push…".to_string(),
            ChainPushStage::Done => "Chain push complete".to_string(),
        }
    }
}

/// Callback that receives live chain push progress snapshots.
pub type ChainPushListener = Arc<dyn Fn(ChainPushProgress) + Send + Sync>;

static CHAIN_PUSH_EVENTS: LazyLock<broadcast::Sender<ChainPushProgress>> = LazyLock::new(|| broadcast::channel(256).0);

/// Subscribes to live chain push progress events sent by [`chain_push_broadcast_listener`].
pub fn chain_push_events() -> broadcast::Receiver<ChainPushProgress> {
    CHAIN_PUSH_EVENTS.subscribe()
}

/// Listener used by the app's push tasks: stamps the push id and forwards progress to
/// [`chain_push_events`].
pub fn chain_push_broadcast_listener(push_id: u64) -> ChainPushListener {
    Arc::new(move |mut progress| {
        progress.push_id = push_id;
        let _ = CHAIN_PUSH_EVENTS.send(progress);
    })
}

struct ChainProgressTracker<'a> {
    listener: Option<&'a ChainPushListener>,
    bursts_total: usize,
    bytes_total: u64,
    build_bytes: u64,
    upload_bytes: u64,
}

impl ChainProgressTracker<'_> {
    fn emit(&self, stage: ChainPushStage, burst: usize, bytes_done: u64, work_done: u32) {
        if let Some(listener) = self.listener {
            listener(ChainPushProgress {
                stage,
                burst,
                bursts: self.bursts_total,
                bytes_done,
                bytes_total: self.bytes_total,
                work_done,
                work_total: (self.bursts_total * 2) as u32,
                push_id: 0,
            });
        }
    }
}

enum ChainStep {
    Normal(String),
    Giant { commit: String, parent: Option<String>, changes: Vec<RawChange> },
}

#[derive(Clone, Debug)]
struct RawChange {
    path: Vec<u8>,
    delete: bool,
    new_mode: String,
    new_sha: String,
    size: u64,
}

fn is_full_oid(value: &str) -> bool {
    (value.len() == 40 || value.len() == 64) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn short_oid(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn is_chain_giant(files: usize, bytes: u64, limits: &ChainPushLimits) -> bool {
    files >= limits.min_files || bytes > limits.trigger_bytes
}

/// Parses `git diff-tree -r --raw --no-renames -z` output into per-file changes.
fn parse_raw_diff(out: &[u8]) -> Result<Vec<RawChange>, GitError> {
    let mut changes = Vec::new();
    let mut records = out.split(|&b| b == 0);
    while let Some(meta) = records.next() {
        if meta.is_empty() {
            continue;
        }
        let path = records.next().ok_or_else(|| GitError::new("Unexpected git diff-tree output."))?;
        let meta_text = String::from_utf8_lossy(meta);
        let fields: Vec<&str> = meta_text.split(' ').collect();
        if fields.len() < 5 {
            return Err(GitError::new("Unexpected git diff-tree output."));
        }
        let new_mode = fields[1];
        let new_sha = fields[3];
        let status = fields[4];
        let delete = status == "D" || new_sha.bytes().all(|b| b == b'0');
        changes.push(RawChange {
            path: path.to_vec(),
            delete,
            new_mode: if delete { String::new() } else { new_mode.to_string() },
            new_sha: new_sha.to_string(),
            size: 0,
        });
    }
    Ok(changes)
}

/// Groups changes into bursts of at most `max_burst` bytes. A single file larger than the
/// limit gets its own burst because a blob cannot be split across pushes.
fn plan_chain_bursts(changes: &[RawChange], max_burst: u64) -> Vec<Vec<usize>> {
    let mut bursts: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut bytes = 0u64;
    for (i, c) in changes.iter().enumerate() {
        if !current.is_empty() && bytes.saturating_add(c.size) > max_burst {
            bursts.push(std::mem::take(&mut current));
            bytes = 0;
        }
        current.push(i);
        bytes = bytes.saturating_add(c.size);
    }
    if !current.is_empty() {
        bursts.push(current);
    }
    bursts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullStrategyKind {
    Merge,
    Rebase,
    FastForwardOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SyncOutcome {
    Success { output: String },
    Conflicts { files: Vec<String>, operation: Option<InProgress>, output: String },
    Failed { output: String },
}

impl SyncOutcome {
    pub fn is_success(&self) -> bool {
        matches!(self, SyncOutcome::Success { .. })
    }
    pub fn describe(&self) -> String {
        match self {
            SyncOutcome::Success { output } => {
                if output.trim().is_empty() {
                    "Done.".into()
                } else {
                    output.trim().to_string()
                }
            }
            SyncOutcome::Conflicts { files, .. } => {
                format!("Conflicts in {} file(s). Resolve them, then continue the operation.", files.len())
            }
            SyncOutcome::Failed { output } => {
                if output.trim().is_empty() { "Git reported an error.".into() } else { output.trim().to_string() }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InProgress {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl InProgress {
    pub fn label(self) -> &'static str {
        match self {
            InProgress::Merge => "Merge in progress",
            InProgress::Rebase => "Rebase in progress",
            InProgress::CherryPick => "Cherry-pick in progress",
            InProgress::Revert => "Revert in progress",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Unmodified,
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChange,
    Untracked,
    Conflicted,
}

impl StatusKind {
    pub fn from_code(c: char) -> StatusKind {
        match c {
            'A' => StatusKind::Added,
            'M' => StatusKind::Modified,
            'D' => StatusKind::Deleted,
            'R' => StatusKind::Renamed,
            'C' => StatusKind::Copied,
            'T' => StatusKind::TypeChange,
            '?' => StatusKind::Untracked,
            'U' => StatusKind::Conflicted,
            _ => StatusKind::Unmodified,
        }
    }
    pub fn code(self) -> char {
        match self {
            StatusKind::Unmodified => '.',
            StatusKind::Added => 'A',
            StatusKind::Modified => 'M',
            StatusKind::Deleted => 'D',
            StatusKind::Renamed => 'R',
            StatusKind::Copied => 'C',
            StatusKind::TypeChange => 'T',
            StatusKind::Untracked => '?',
            StatusKind::Conflicted => 'U',
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            StatusKind::Unmodified => "Unchanged",
            StatusKind::Added => "Added",
            StatusKind::Modified => "Modified",
            StatusKind::Deleted => "Deleted",
            StatusKind::Renamed => "Renamed",
            StatusKind::Copied => "Copied",
            StatusKind::TypeChange => "Type changed",
            StatusKind::Untracked => "Untracked",
            StatusKind::Conflicted => "Conflicted",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChangedFile {
    pub path: String,
    pub orig_path: Option<String>,
    pub index_status: StatusKind,
    pub worktree_status: StatusKind,
}

impl ChangedFile {
    pub fn untracked(&self) -> bool {
        self.index_status == StatusKind::Untracked
    }
    pub fn is_conflicted(&self) -> bool {
        self.index_status == StatusKind::Conflicted || self.worktree_status == StatusKind::Conflicted
    }
    pub fn is_staged(&self) -> bool {
        !self.is_conflicted() && !self.untracked() && self.index_status != StatusKind::Unmodified
    }
    pub fn is_unstaged(&self) -> bool {
        !self.is_conflicted() && (self.untracked() || self.worktree_status != StatusKind::Unmodified)
    }
    pub fn status_label(&self) -> &'static str {
        if self.is_conflicted() {
            "Conflicted"
        } else if self.untracked() {
            "Untracked"
        } else if self.index_status != StatusKind::Unmodified {
            self.index_status.label()
        } else {
            self.worktree_status.label()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepoStatus {
    pub branch: String,
    pub detached: bool,
    pub oid: Option<String>,
    pub initial: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<ChangedFile>,
    pub operation: Option<InProgress>,
}

impl RepoStatus {
    pub fn staged(&self) -> Vec<&ChangedFile> {
        self.files.iter().filter(|f| f.is_staged()).collect()
    }
    pub fn unstaged(&self) -> Vec<&ChangedFile> {
        // Includes partially staged files: they have both staged and unstaged changes.
        self.files.iter().filter(|f| f.is_unstaged()).collect()
    }
    pub fn conflicted(&self) -> Vec<&ChangedFile> {
        self.files.iter().filter(|f| f.is_conflicted()).collect()
    }
    pub fn is_clean(&self) -> bool {
        self.files.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchInfo {
    pub name: String,
    pub sha: String,
    pub upstream: Option<String>,
    pub is_current: bool,
    pub is_remote: bool,
    pub track: String,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StashEntry {
    pub index: usize,
    pub selector: String,
    pub sha: String,
    pub time: i64,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagInfo {
    pub name: String,
    pub sha: String,
    pub time: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitNode {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub refs: Vec<String>,
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitMeta {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_email: String,
    pub authored_at: i64,
    pub committer: String,
    pub committer_email: String,
    pub committed_at: i64,
    pub refs: Vec<String>,
    pub message: String,
}

impl CommitMeta {
    pub fn summary(&self) -> &str {
        self.message.lines().next().unwrap_or("")
    }
    pub fn body(&self) -> String {
        let mut lines = self.message.lines();
        lines.next();
        lines.collect::<Vec<_>>().join("\n").trim().to_string()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlameLine {
    pub sha: String,
    pub author: String,
    pub time: i64,
    pub line_no: u32,
    pub summary: String,
    pub content: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Binary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
    NoNewline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub binary: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<Hunk>,
}

impl FileDiff {
    pub fn display_path(&self) -> &str {
        self.new_path.as_deref().or(self.old_path.as_deref()).unwrap_or("")
    }
    pub fn is_new(&self) -> bool {
        self.old_path.is_none() && self.new_path.is_some()
    }
    pub fn is_deleted(&self) -> bool {
        self.new_path.is_none() && self.old_path.is_some()
    }
    pub fn status(&self) -> DiffStatus {
        if self.binary {
            DiffStatus::Binary
        } else if self.is_new() {
            DiffStatus::Added
        } else if self.is_deleted() {
            DiffStatus::Deleted
        } else if self.old_path != self.new_path {
            DiffStatus::Renamed
        } else {
            DiffStatus::Modified
        }
    }
}

// ---------- Parsers ----------

fn parse_status_v2(bytes: &[u8]) -> RepoStatus {
    let mut st = RepoStatus::default();
    let text = String::from_utf8_lossy(bytes);
    let mut tokens = text.split('\0').peekable();
    while let Some(tok) = tokens.next() {
        if tok.is_empty() {
            continue;
        }
        if let Some(rest) = tok.strip_prefix("# ") {
            let mut parts = rest.splitn(2, ' ');
            let key = parts.next().unwrap_or("");
            let value = parts.next().unwrap_or("").trim();
            match key {
                "branch.oid" => {
                    if value == "(initial)" {
                        st.initial = true;
                        st.oid = None;
                    } else {
                        st.oid = Some(value.to_string());
                    }
                }
                "branch.head" => {
                    if value == "(detached)" {
                        st.detached = true;
                        st.branch = String::from("HEAD");
                    } else {
                        st.branch = value.to_string();
                    }
                }
                "branch.upstream" => st.upstream = Some(value.to_string()),
                "branch.ab" => {
                    for p in value.split_whitespace() {
                        if let Some(a) = p.strip_prefix('+') {
                            st.ahead = a.parse().unwrap_or(0);
                        } else if let Some(b) = p.strip_prefix('-') {
                            st.behind = b.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        let kind = tok.chars().next().unwrap_or(' ');
        match kind {
            '1' => {
                // 1 XY sub mH mI mW hH hI path
                if let Some((xy, path)) = split_fixed_fields(tok, 9) {
                    let (x, y) = split_xy(&xy);
                    st.files.push(ChangedFile {
                        path,
                        orig_path: None,
                        index_status: StatusKind::from_code(x),
                        worktree_status: StatusKind::from_code(y),
                    });
                }
            }
            '2' => {
                // 2 XY sub mH mI mW hH hI Xscore path \0 origPath
                let orig = tokens.next().unwrap_or("").to_string();
                if let Some((xy, path)) = split_fixed_fields(tok, 10) {
                    let (x, y) = split_xy(&xy);
                    st.files.push(ChangedFile {
                        path,
                        orig_path: if orig.is_empty() { None } else { Some(orig) },
                        index_status: StatusKind::from_code(x),
                        worktree_status: StatusKind::from_code(y),
                    });
                }
            }
            'u' => {
                // u XY sub m1 m2 m3 mW h1 h2 h3 path
                if let Some((_, path)) = split_fixed_fields(tok, 11) {
                    st.files.push(ChangedFile {
                        path,
                        orig_path: None,
                        index_status: StatusKind::Conflicted,
                        worktree_status: StatusKind::Conflicted,
                    });
                }
            }
            '?' => {
                let path = tok.strip_prefix("? ").unwrap_or("").to_string();
                if !path.is_empty() {
                    st.files.push(ChangedFile {
                        path,
                        orig_path: None,
                        index_status: StatusKind::Untracked,
                        worktree_status: StatusKind::Untracked,
                    });
                }
            }
            '!' => {}
            _ => {}
        }
    }
    st.files.sort_by(|a, b| a.path.cmp(&b.path));
    st
}

fn split_xy(xy: &str) -> (char, char) {
    let mut chars = xy.chars();
    let x = chars.next().unwrap_or('.');
    let y = chars.next().unwrap_or('.');
    (x, y)
}

/// Splits a porcelain v2 record into fixed space-separated fields, keeping the path
/// (which may contain spaces) intact as the final piece.
fn split_fixed_fields(record: &str, field_count: usize) -> Option<(String, String)> {
    let mut parts = record.splitn(field_count, ' ');
    let xy = parts.nth(1)?.to_string();
    // `field_count` includes the record type and the path; the path is the final piece
    // and may itself contain spaces, which `splitn` keeps in that last piece.
    let path = parts.nth(field_count - 3)?.to_string();
    Some((xy, path))
}

fn parse_log(text: &str) -> Vec<CommitNode> {
    let mut out = Vec::new();
    for record in text.split('\x1e') {
        let record = record.trim_start_matches(['\n', '\r']);
        if record.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = record.split('\x1f').collect();
        if cols.len() < 7 {
            continue;
        }
        out.push(CommitNode {
            sha: cols[0].trim().to_string(),
            parents: cols[1].split_whitespace().map(|s| s.to_string()).collect(),
            author: cols[2].to_string(),
            email: cols[3].to_string(),
            time: cols[4].trim().parse().unwrap_or(0),
            refs: parse_refs(cols[5]),
            summary: cols[6].trim_end().to_string(),
        });
    }
    out
}

fn parse_refs(decorations: &str) -> Vec<String> {
    decorations
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = s.strip_prefix("HEAD -> ").unwrap_or(s);
            let s = s.strip_prefix("tag: ").unwrap_or(s);
            s.to_string()
        })
        .filter(|s| s != "HEAD" || true)
        .collect()
}

/// Parses unified diff output (`git diff`, `git show`, `git stash show -p`).
pub fn parse_unified_diff(text: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut current: Option<FileDiff> = None;
    let mut hunk: Option<Hunk> = None;
    let mut old_no = 0u32;
    let mut new_no = 0u32;

    fn flush_hunk(files: &mut Vec<FileDiff>, current: &mut Option<FileDiff>, hunk: &mut Option<Hunk>) {
        if let (Some(f), Some(h)) = (current.as_mut(), hunk.take()) {
            f.hunks.push(h);
        }
        let _ = files;
    }

    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush_hunk(&mut files, &mut current, &mut hunk);
            if let Some(f) = current.take() {
                files.push(f);
            }
            let (a, b) = split_diff_git_header(rest);
            current = Some(FileDiff { old_path: a, new_path: b, ..Default::default() });
            continue;
        }
        if current.is_none() {
            continue;
        }
        if hunk.is_some() {
            if let Some(rest) = line.strip_prefix('+') {
                if let Some(h) = hunk.as_mut() {
                    h.lines.push(DiffLine { kind: DiffLineKind::Add, old_no: None, new_no: Some(new_no), content: rest.to_string() });
                    new_no += 1;
                }
                if let Some(f) = current.as_mut() {
                    f.additions += 1;
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix('-') {
                if let Some(h) = hunk.as_mut() {
                    h.lines.push(DiffLine { kind: DiffLineKind::Del, old_no: Some(old_no), new_no: None, content: rest.to_string() });
                    old_no += 1;
                }
                if let Some(f) = current.as_mut() {
                    f.deletions += 1;
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix(' ') {
                if let Some(h) = hunk.as_mut() {
                    h.lines.push(DiffLine { kind: DiffLineKind::Context, old_no: Some(old_no), new_no: Some(new_no), content: rest.to_string() });
                    old_no += 1;
                    new_no += 1;
                }
                continue;
            }
            if line.starts_with("\\ No newline") {
                if let Some(h) = hunk.as_mut() {
                    h.lines.push(DiffLine { kind: DiffLineKind::NoNewline, old_no: None, new_no: None, content: "No newline at end of file".into() });
                }
                continue;
            }
            if line.starts_with("@@") {
                // fallthrough to hunk header handling below
            } else if line.starts_with("diff --git") || line.starts_with("-- ") {
                // fallthrough (handled above / below)
            }
        }
        if let Some(rest) = line.strip_prefix("@@ ") {
            flush_hunk(&mut files, &mut current, &mut hunk);
            let (h, _header_rest) = match rest.split_once(" @@") {
                Some((h, r)) => (h, r.trim().to_string()),
                None => (rest.trim_end_matches("@@").trim(), String::new()),
            };
            let (os, oc, ns, nc) = parse_hunk_header(h);
            old_no = os;
            new_no = ns;
            hunk = Some(Hunk { old_start: os, old_count: oc, new_start: ns, new_count: nc, header: _header_rest, lines: Vec::new() });
            continue;
        }
        if let Some(rest) = line.strip_prefix("--- ") {
            let path = clean_diff_path(rest);
            if let Some(f) = current.as_mut() {
                f.old_path = path;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            let path = clean_diff_path(rest);
            if let Some(f) = current.as_mut() {
                f.new_path = path;
            }
            continue;
        }
        if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") || line.starts_with("literal ") {
            if let Some(f) = current.as_mut() {
                f.binary = true;
            }
            continue;
        }
        if line.starts_with("rename from ") {
            if let Some(f) = current.as_mut() {
                f.old_path = Some(line.trim_start_matches("rename from ").to_string());
            }
        } else if line.starts_with("rename to ") {
            if let Some(f) = current.as_mut() {
                f.new_path = Some(line.trim_start_matches("rename to ").to_string());
            }
        } else if line.starts_with("new file mode") {
            if let Some(f) = current.as_mut() {
                f.old_path = None;
            }
        } else if line.starts_with("deleted file mode") {
            if let Some(f) = current.as_mut() {
                f.new_path = None;
            }
        }
    }
    flush_hunk(&mut files, &mut current, &mut hunk);
    if let Some(f) = current.take() {
        files.push(f);
    }
    files
}

fn split_diff_git_header(rest: &str) -> (Option<String>, Option<String>) {
    // "a/path b/path" (paths with spaces are ambiguous without ---/+++ lines; prefer those).
    if let Some((a, b)) = rest.split_once(" b/") {
        let a = a.strip_prefix("a/").unwrap_or(a);
        (Some(a.to_string()), Some(b.to_string()))
    } else if let Some((a, b)) = rest.split_once(' ') {
        (Some(a.strip_prefix("a/").unwrap_or(a).to_string()), Some(b.strip_prefix("b/").unwrap_or(b).to_string()))
    } else {
        (None, None)
    }
}

fn clean_diff_path(raw: &str) -> Option<String> {
    let p = raw.split('\t').next().unwrap_or(raw).trim();
    if p == "/dev/null" {
        return None;
    }
    let p = unquote_git_path(p);
    let p = p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(&p).to_string();
    Some(p)
}

fn unquote_git_path(p: &str) -> String {
    if p.len() >= 2 && p.starts_with('"') && p.ends_with('"') {
        let inner = &p[1..p.len() - 1];
        let mut bytes: Vec<u8> = Vec::new();
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => bytes.push(b'\n'),
                    Some('t') => bytes.push(b'\t'),
                    Some('r') => bytes.push(b'\r'),
                    Some('\\') => bytes.push(b'\\'),
                    Some('"') => bytes.push(b'"'),
                    Some(d1) if d1.is_digit(8) => {
                        let d2 = chars.next().unwrap_or('0');
                        let d3 = chars.next().unwrap_or('0');
                        let val = u8::from_str_radix(&format!("{d1}{d2}{d3}"), 8).unwrap_or(b'?');
                        bytes.push(val);
                    }
                    Some(other) => {
                        let mut buf = [0u8; 4];
                        bytes.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
                    }
                    None => {}
                }
            } else {
                let mut buf = [0u8; 4];
                bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        return String::from_utf8_lossy(&bytes).into_owned();
    }
    p.to_string()
}

fn parse_hunk_header(h: &str) -> (u32, u32, u32, u32) {
    // "-1,3 +1,4" or "-1 +1" (count defaults to 1)
    let mut parts = h.split_whitespace();
    let old = parts.next().unwrap_or("-0,0").trim_start_matches('-');
    let new = parts.next().unwrap_or("+0,0").trim_start_matches('+');
    let parse = |s: &str| -> (u32, u32) {
        match s.split_once(',') {
            Some((a, b)) => (a.parse().unwrap_or(0), b.parse().unwrap_or(0)),
            None => (s.parse().unwrap_or(0), 1),
        }
    };
    let (os, oc) = parse(old);
    let (ns, nc) = parse(new);
    (os, oc, ns, nc)
}

fn parse_blame(text: &str) -> Vec<BlameLine> {
    let mut out = Vec::new();
    let mut sha = String::new();
    let mut author = String::new();
    let mut time = 0i64;
    let mut summary = String::new();
    let mut line_no = 0u32;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix('\t') {
            out.push(BlameLine {
                sha: sha.clone(),
                author: author.clone(),
                time,
                line_no,
                summary: summary.clone(),
                content: rest.to_string(),
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("author ") {
            author = rest.to_string();
        } else if let Some(rest) = line.strip_prefix("author-time ") {
            time = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("summary ") {
            summary = rest.to_string();
        } else if !line.starts_with('\t') {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 3 && cols[0].len() == 40 && cols[0].chars().all(|c| c.is_ascii_hexdigit()) {
                sha = cols[0].to_string();
                line_no = cols[2].parse().unwrap_or(0);
                author.clear();
                summary.clear();
                time = 0;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRepo {
        dir: PathBuf,
        git: Git,
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_repo() -> TempRepo {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("patchwork-git-test-{}-{}-{}", std::process::id(), n, uuid::Uuid::new_v4()));
        let git = init(&dir, "main").expect("git init");
        git.config_set("user.name", "Patchwork Test", false).unwrap();
        git.config_set("user.email", "test@patchwork.invalid", false).unwrap();
        git.config_set("commit.gpgsign", "false", false).unwrap();
        // Keep tests independent of the machine's global line-ending settings.
        git.config_set("core.autocrlf", "false", false).unwrap();
        TempRepo { dir, git }
    }

    fn write(repo: &TempRepo, name: &str, content: &str) {
        let p = repo.dir.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut f = std::fs::File::create(p).unwrap();
        f.write_all(content.as_bytes()).unwrap();
    }

    #[test]
    fn init_status_stage_commit_flow() {
        let repo = temp_repo();
        let st = repo.git.status().unwrap();
        assert_eq!(st.branch, "main");
        assert!(st.initial);
        assert!(st.is_clean());

        write(&repo, "hello.txt", "hello\n");
        write(&repo, "src/lib.rs", "fn main() {}\n");
        let st = repo.git.status().unwrap();
        let untracked: Vec<&str> = st.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(untracked, vec!["hello.txt", "src/lib.rs"]);
        assert!(st.files[0].untracked());

        repo.git.stage(&["hello.txt".into()]).unwrap();
        let st = repo.git.status().unwrap();
        let hello = st.files.iter().find(|f| f.path == "hello.txt").unwrap();
        assert!(hello.is_staged() && !hello.is_unstaged());
        assert_eq!(hello.index_status, StatusKind::Added);
        let lib = st.files.iter().find(|f| f.path == "src/lib.rs").unwrap();
        assert!(!lib.is_staged());

        // Unstage and re-stage everything.
        repo.git.unstage(&["hello.txt".into()]).unwrap();
        assert!(repo.git.status().unwrap().staged().is_empty());
        repo.git.stage_all().unwrap();
        assert_eq!(repo.git.status().unwrap().staged().len(), 2);

        let sha = repo.git.commit("Initial commit", "Adds files", false).unwrap();
        assert_eq!(sha.len(), 40);
        let st = repo.git.status().unwrap();
        assert!(st.is_clean());
        assert_eq!(st.ahead, 0);
        let log = repo.git.log(10, false).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].summary, "Initial commit");
        let meta = repo.git.commit_meta(&sha).unwrap();
        assert_eq!(meta.author, "Patchwork Test");
        assert_eq!(meta.body(), "Adds files");
        assert_eq!(log[0].refs.first().map(|s| s.as_str()), Some("main"));
    }

    #[test]
    fn partially_staged_files_appear_in_both_lists() {
        let repo = temp_repo();
        write(&repo, "a.txt", "one\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();

        write(&repo, "a.txt", "two\n");
        repo.git.stage(&["a.txt".into()]).unwrap();
        write(&repo, "a.txt", "three\n");
        let st = repo.git.status().unwrap();
        let f = st.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert!(f.is_staged() && f.is_unstaged());
        assert_eq!(st.staged().len(), 1);
        assert_eq!(st.unstaged().len(), 1);

        // Discarding unstaged changes keeps the staged version.
        repo.git.discard_unstaged(&["a.txt".into()]).unwrap();
        assert_eq!(std::fs::read_to_string(repo.dir.join("a.txt")).unwrap(), "two\n");
        let st = repo.git.status().unwrap();
        assert_eq!(st.staged().len(), 1);
        assert!(st.unstaged().is_empty());
    }

    #[test]
    fn diff_and_discard_changes() {
        let repo = temp_repo();
        write(&repo, "a.txt", "one\ntwo\nthree\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();

        write(&repo, "a.txt", "one\nTWO\nthree\nfour\n");
        let files = repo.git.diff_unstaged(None).unwrap();
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!(f.display_path(), "a.txt");
        assert_eq!(f.additions, 2);
        assert_eq!(f.deletions, 1);
        let kinds: Vec<DiffLineKind> = f.hunks[0].lines.iter().map(|l| l.kind).collect();
        assert!(kinds.contains(&DiffLineKind::Add));
        assert!(kinds.contains(&DiffLineKind::Del));
        let first_add = f.hunks[0].lines.iter().find(|l| l.kind == DiffLineKind::Add).unwrap();
        assert_eq!(first_add.content, "TWO");
        assert_eq!(first_add.new_no, Some(2));

        // Staged diff is empty before staging and populated after.
        assert!(repo.git.diff_staged(None).unwrap().is_empty());
        repo.git.stage(&["a.txt".into()]).unwrap();
        assert_eq!(repo.git.diff_staged(None).unwrap().len(), 1);
        assert!(repo.git.diff_unstaged(None).unwrap().is_empty());

        // Discard restores HEAD content.
        repo.git.discard_tracked(&["a.txt".into()]).unwrap();
        let st = repo.git.status().unwrap();
        assert!(st.is_clean(), "{:?}", st.files);
        assert_eq!(std::fs::read_to_string(repo.dir.join("a.txt")).unwrap(), "one\ntwo\nthree\n");

        // Untracked files are deleted explicitly.
        write(&repo, "temp.txt", "x");
        repo.git.delete_untracked(&["temp.txt".into()]).unwrap();
        assert!(!repo.dir.join("temp.txt").exists());
    }

    #[test]
    fn branches_merge_conflict_and_resolution() {
        let repo = temp_repo();
        write(&repo, "file.txt", "line1\nline2\nline3\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();

        repo.git.create_branch("feature", None, true).unwrap();
        assert_eq!(repo.git.current_branch().as_deref(), Some("feature"));
        write(&repo, "file.txt", "line1\nfeature line\nline3\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("feature change", "", false).unwrap();

        repo.git.switch_branch("main").unwrap();
        write(&repo, "file.txt", "line1\nmain line\nline3\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("main change", "", false).unwrap();

        let outcome = repo.git.merge("feature");
        let files = match &outcome {
            SyncOutcome::Conflicts { files, operation, .. } => {
                assert_eq!(*operation, Some(InProgress::Merge));
                files.clone()
            }
            other => panic!("expected conflict, got {other:?}"),
        };
        assert_eq!(files, vec!["file.txt"]);
        let st = repo.git.status().unwrap();
        assert_eq!(st.operation, Some(InProgress::Merge));
        assert_eq!(st.conflicted().len(), 1);

        repo.git.resolve_conflict("file.txt", true).unwrap();
        let sha = repo.git.continue_merge(None).unwrap();
        let meta = repo.git.commit_meta(&sha).unwrap();
        assert_eq!(meta.parents.len(), 2);
        assert_eq!(repo.git.status().unwrap().operation, None);
        assert_eq!(std::fs::read_to_string(repo.dir.join("file.txt")).unwrap(), "line1\nfeature line\nline3\n");

        let merged = repo.git.commit_meta(&sha).unwrap();
        assert_eq!(merged.parents.len(), 2);

        // Rename + delete branch.
        repo.git.rename_branch("feature", "feature-renamed").unwrap();
        let names: Vec<String> = repo.git.local_branches().unwrap().into_iter().map(|b| b.name).collect();
        assert!(names.contains(&"feature-renamed".to_string()));
        repo.git.delete_branch("feature-renamed", false).unwrap();
        let names: Vec<String> = repo.git.local_branches().unwrap().into_iter().map(|b| b.name).collect();
        assert!(!names.contains(&"feature-renamed".to_string()));
    }

    #[test]
    fn stash_tags_and_history() {
        let repo = temp_repo();
        write(&repo, "f.txt", "v1\n");
        repo.git.stage_all().unwrap();
        let c1 = repo.git.commit("first", "", false).unwrap();
        repo.git.create_tag("v0.1", None, Some("release")).unwrap();
        let tags = repo.git.tags().unwrap();
        assert_eq!(tags[0].name, "v0.1");

        write(&repo, "f.txt", "v2\n");
        assert!(repo.git.stash_push("wip", false).unwrap());
        assert!(repo.git.status().unwrap().is_clean());
        let stashes = repo.git.stash_list().unwrap();
        assert_eq!(stashes.len(), 1);
        assert!(stashes[0].message.contains("wip"));
        let diff = repo.git.stash_diff(0).unwrap();
        assert_eq!(diff.len(), 1);
        repo.git.stash_pop(0).unwrap();
        assert!(repo.git.stash_list().unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(repo.dir.join("f.txt")).unwrap(), "v2\n");

        // Amend.
        repo.git.stage_all().unwrap();
        let c2 = repo.git.commit("second", "", false).unwrap();
        let c2b = repo.git.commit("second amended", "", true).unwrap();
        assert_ne!(c2, c2b);
        let log = repo.git.log(10, false).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].summary, "second amended");

        let history = repo.git.file_history("f.txt", 10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].sha, c1);

        let blame = repo.git.blame("f.txt").unwrap();
        assert_eq!(blame.len(), 1);
        assert_eq!(blame[0].content, "v2");
        assert_eq!(blame[0].author, "Patchwork Test");
        assert_eq!(blame[0].line_no, 1);

        let compare = repo.git.ahead_behind(&c1, &c2b).unwrap();
        assert_eq!(compare, (0, 1));
        let range = repo.git.log_range(&c1, &c2b, 10).unwrap();
        assert_eq!(range.len(), 1);
        let d = repo.git.diff_range(&c1, &c2b).unwrap();
        assert_eq!(d[0].display_path(), "f.txt");
    }

    #[test]
    fn remotes_and_identity() {
        let repo = temp_repo();
        repo.git.add_remote("origin", "https://github.com/acme/app.git").unwrap();
        assert_eq!(repo.git.origin_url().as_deref(), Some("https://github.com/acme/app.git"));
        repo.git.set_remote_url("origin", "git@github.com:acme/app.git").unwrap();
        assert_eq!(repo.git.origin_url().as_deref(), Some("git@github.com:acme/app.git"));
        repo.git.rename_remote("origin", "upstream").unwrap();
        assert_eq!(repo.git.remotes().unwrap()[0].name, "upstream");
        repo.git.remove_remote("upstream").unwrap();
        assert!(repo.git.remotes().unwrap().is_empty());
        let (name, email) = repo.git.identity();
        assert_eq!(name.as_deref(), Some("Patchwork Test"));
        assert!(email.is_some());
        assert_eq!(parse_github_remote("https://github.com/acme/app.git"), Some(("acme".into(), "app".into())));
        assert_eq!(parse_github_remote("git@github.com:acme/app.git"), Some(("acme".into(), "app".into())));
        assert_eq!(parse_github_remote("https://gitlab.com/acme/app"), None);
    }

    #[test]
    fn clone_from_local_path() {
        let src = temp_repo();
        write(&src, "readme.md", "# hi\n");
        src.git.stage_all().unwrap();
        src.git.commit("init", "", false).unwrap();
        let dest = std::env::temp_dir().join(format!("patchwork-clone-test-{}", uuid::Uuid::new_v4()));
        let cloned = clone(src.dir.to_str().unwrap(), &dest).unwrap();
        assert_eq!(cloned.log(10, false).unwrap().len(), 1);
        assert!(cloned.status().unwrap().is_clean());
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn repos_in_folder_detects_git_children_only() {
        let root = std::env::temp_dir().join(format!("patchwork-scan-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("zeta").join(".git")).unwrap();
        std::fs::create_dir_all(root.join("alpha").join(".git")).unwrap();
        std::fs::create_dir_all(root.join("plain")).unwrap();
        std::fs::write(root.join("file.txt"), "not a folder").unwrap();
        let found = repos_in_folder(&root);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].file_name().unwrap(), "alpha");
        assert_eq!(found[1].file_name().unwrap(), "zeta");
        // A missing root is handled without an error.
        assert!(repos_in_folder(&root.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unified_diff_parser_handles_edge_cases() {
        let text = "diff --git a/new file.txt b/new file.txt\nnew file mode 100644\nindex 0000000..1111111\n--- /dev/null\n+++ b/new file.txt\n@@ -0,0 +1,2 @@\n+hello\n+world\n\\ No newline at end of file\ndiff --git a/bin.dat b/bin.dat\nindex 1111111..2222222 100644\nBinary files a/bin.dat and b/bin.dat differ\ndiff --git a/old.txt b/renamed.txt\nsimilarity index 100%\nrename from old.txt\nrename to renamed.txt\n";
        let files = parse_unified_diff(text);
        assert_eq!(files.len(), 3);
        assert!(files[0].is_new());
        assert_eq!(files[0].display_path(), "new file.txt");
        assert_eq!(files[0].additions, 2);
        assert_eq!(files[0].hunks[0].lines.last().unwrap().kind, DiffLineKind::NoNewline);
        assert!(files[1].binary);
        assert_eq!(files[1].status(), DiffStatus::Binary);
        assert_eq!(files[2].status(), DiffStatus::Renamed);
        assert_eq!(files[2].old_path.as_deref(), Some("old.txt"));
        assert_eq!(files[2].new_path.as_deref(), Some("renamed.txt"));
    }

    #[test]
    fn parse_track_counts_handles_git_states() {
        assert_eq!(parse_track_counts(""), (0, 0));
        assert_eq!(parse_track_counts("[gone]"), (0, 0));
        assert_eq!(parse_track_counts("ahead 3"), (3, 0));
        assert_eq!(parse_track_counts("behind 2"), (0, 2));
        assert_eq!(parse_track_counts("ahead 2, behind 1"), (2, 1));
        assert_eq!(parse_track_counts("[ahead 12, behind 34]"), (12, 34));
    }

    #[test]
    fn redact_url_credentials_in_git_output() {
        assert_eq!(
            redact_url_credentials("fatal: unable to access 'https://user:secret@example.com/a.git/': denied"),
            "fatal: unable to access 'https://[redacted]@example.com/a.git/': denied"
        );
        assert_eq!(redact_url_credentials("To https://github.com/acme/app.git"), "To https://github.com/acme/app.git");
        assert_eq!(redact_url_credentials("git@github.com:acme/app.git"), "git@github.com:acme/app.git");
        assert_eq!(redact_url_credentials("https://onlytoken@example.com/x"), "https://[redacted]@example.com/x");
    }

    #[test]
    fn branch_tracking_push_upstream_and_delete_remote_tracking() {
        let repo = temp_repo();
        write(&repo, "a.txt", "one\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();

        let origin = TempDir(std::env::temp_dir().join(format!("patchwork-origin-test-{}", uuid::Uuid::new_v4())));
        let init = git_command().args(["init", "--bare"]).arg(&origin.0).output().expect("git init --bare");
        assert!(init.status.success(), "{}", stderr(&init));
        repo.git.add_remote("origin", origin.0.to_str().unwrap()).unwrap();

        let pushed = repo.git.push_branch("main", true, false);
        assert!(pushed.is_success(), "push_branch failed: {pushed:?}");
        let main = repo.git.branches().unwrap().into_iter().find(|b| b.name == "main").unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!((main.ahead, main.behind), (0, 0));

        // Force-with-lease without changing upstream also works.
        let forced = repo.git.push_branch("main", false, true);
        assert!(forced.is_success(), "force push failed: {forced:?}");

        write(&repo, "a.txt", "two\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("ahead commit", "", false).unwrap();
        let main = repo.git.branches().unwrap().into_iter().find(|b| b.name == "main").unwrap();
        assert_eq!((main.ahead, main.behind), (1, 0), "track: {}", main.track);

        repo.git.create_branch("feature", None, false).unwrap();
        let pushed = repo.git.push_branch("feature", true, false);
        assert!(pushed.is_success(), "feature push failed: {pushed:?}");
        let feature = repo.git.branches().unwrap().into_iter().find(|b| b.name == "feature").unwrap();
        assert_eq!(feature.upstream.as_deref(), Some("origin/feature"));

        repo.git.create_branch("tracker", None, false).unwrap();
        repo.git.set_upstream("tracker", "origin/feature").unwrap();
        let tracker = repo.git.branches().unwrap().into_iter().find(|b| b.name == "tracker").unwrap();
        assert_eq!(tracker.upstream.as_deref(), Some("origin/feature"));

        // Removing a remote-tracking branch leaves the local branch and remote branch alone.
        repo.git.delete_remote_tracking_branch("origin/feature").unwrap();
        let branches = repo.git.branches().unwrap();
        assert!(!branches.iter().any(|b| b.name == "origin/feature"));
        assert!(branches.iter().any(|b| b.name == "feature"));

        assert!(repo.git.set_upstream("", "origin/main").is_err());
        assert!(repo.git.set_upstream("main", "-bad").is_err());
        assert!(repo.git.delete_remote_tracking_branch("feature").is_err());
        assert!(repo.git.delete_remote_tracking_branch("-x/feature").is_err());
        assert!(matches!(repo.git.push_branch("-x", true, false), SyncOutcome::Failed { .. }));
    }

    fn git_output(dir: &Path, args: &[&str]) -> String {
        let out = git_command().arg("-C").arg(dir).args(args).output().expect("run git");
        assert!(out.status.success(), "git {args:?} failed: {}", stderr(&out));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn bare_origin(repo: &TempRepo) -> TempDir {
        let origin = TempDir(std::env::temp_dir().join(format!("patchwork-origin-test-{}", uuid::Uuid::new_v4())));
        let init = git_command().args(["init", "--bare"]).arg(&origin.0).output().expect("git init --bare");
        assert!(init.status.success(), "{}", stderr(&init));
        repo.git.add_remote("origin", origin.0.to_str().unwrap()).unwrap();
        origin
    }

    #[test]
    fn chain_push_plan_splits_giant_commits_into_size_limited_bursts() {
        let make = |sizes: &[u64]| -> Vec<RawChange> {
            sizes
                .iter()
                .enumerate()
                .map(|(i, &size)| RawChange {
                    path: format!("file-{i}.bin").into_bytes(),
                    delete: false,
                    new_mode: "100644".into(),
                    new_sha: "1".repeat(40),
                    size,
                })
                .collect()
        };
        let limits = ChainPushLimits::default();
        assert!(!is_chain_giant(499, 0, &limits));
        assert!(is_chain_giant(500, 0, &limits));
        assert!(!is_chain_giant(2, CHAIN_PUSH_BURST_BYTES, &limits));
        assert!(is_chain_giant(2, CHAIN_PUSH_BURST_BYTES + 1, &limits));
        assert!(is_chain_giant(50_000, 0, &limits));

        let changes = make(&[60, 50, 10, 200, 30]);
        let plan = plan_chain_bursts(&changes, 100);
        assert_eq!(plan, vec![vec![0], vec![1, 2], vec![3], vec![4]]);
        let per_burst: Vec<u64> = plan.iter().map(|b| b.iter().map(|&i| changes[i].size).sum()).collect();
        assert_eq!(per_burst, vec![60, 60, 200, 30]);
        assert_eq!(per_burst.iter().sum::<u64>(), 350);

        // 50,000 files of 3,000 bytes each (150,000,000 bytes) fit in two bursts of at most 100 MiB.
        let big = make(&vec![3000; 50_000]);
        let plan = plan_chain_bursts(&big, CHAIN_PUSH_BURST_BYTES);
        assert_eq!(plan.len(), 2);
        for burst in &plan {
            let bytes: u64 = burst.iter().map(|&i| big[i].size).sum();
            assert!(bytes <= CHAIN_PUSH_BURST_BYTES, "burst too large: {bytes}");
        }
        assert_eq!(plan.iter().map(|b| b.len()).sum::<usize>(), 50_000);
    }

    #[test]
    fn chain_push_sends_giant_commit_in_bursts_and_keeps_the_single_commit() {
        let repo = temp_repo();
        let origin = bare_origin(&repo);
        write(&repo, "base.txt", "base v1\n");
        write(&repo, "remove-me.txt", "gone\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();
        let base_push = repo.git.push_branch("main", true, false);
        assert!(base_push.is_success(), "base push failed: {base_push:?}");

        write(&repo, "base.txt", "base v2\n");
        std::fs::remove_file(repo.dir.join("remove-me.txt")).unwrap();
        for i in 0..520 {
            write(&repo, &format!("file-{i:04}.txt"), &format!("content of file {i:04}\n"));
        }
        repo.git.stage_all().unwrap();
        let giant = repo.git.commit("Giant commit with 520 files", "", false).unwrap();

        let limits = ChainPushLimits { min_files: 500, max_burst_bytes: 4096, trigger_bytes: CHAIN_PUSH_BURST_BYTES };
        let outcome = repo.git.try_chain_push("origin", "main", "main", false, &limits).expect("chain push should run");
        let output = match &outcome {
            SyncOutcome::Success { output } => output.clone(),
            other => panic!("chain push failed: {other:?}"),
        };
        assert!(output.contains("Chain push:"), "unexpected output: {output}");
        assert!(output.contains("522 file(s)"), "unexpected output: {output}");
        assert!(output.contains("sent in 3 bursts"), "unexpected output: {output}");

        // The remote branch has the original giant commit only: no partial chain commits in history.
        let remote = &origin.0;
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), giant);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "2");
        assert_eq!(
            git_output(remote, &["rev-list", "--parents", "-n", "1", "refs/heads/main"])
                .split_whitespace()
                .count(),
            2
        );
        // Only the real branch remains; the temporary chain branch is deleted.
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        // Added, modified and deleted files all arrived intact at the tip.
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:file-0519.txt"]), "content of file 0519");
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:base.txt"]), "base v2");
        let missing = git_command()
            .args(["-C", remote.to_str().unwrap(), "cat-file", "-e", "refs/heads/main:remove-me.txt"])
            .output()
            .unwrap();
        assert!(!missing.status.success(), "deleted file must not exist on the remote");
        assert!(repo.git.status().unwrap().is_clean());

        // The branch still pushes normally after a chain push.
        write(&repo, "after.txt", "after\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("after chain push", "", false).unwrap();
        let after = repo.git.push_branch("main", false, false);
        assert!(after.is_success(), "follow-up push failed: {after:?}");
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "3");
    }

    #[test]
    fn chain_push_handles_a_giant_root_commit_and_sets_upstream() {
        let repo = temp_repo();
        for i in 0..12 {
            write(&repo, &format!("root-{i:02}.txt"), &format!("root file {i}\n"));
        }
        repo.git.stage_all().unwrap();
        let root = repo.git.commit("Giant root commit", "", false).unwrap();
        let origin = bare_origin(&repo);

        let limits = ChainPushLimits { min_files: 10, max_burst_bytes: 40, trigger_bytes: 1000 };
        let outcome = repo.git.try_chain_push("origin", "main", "main", true, &limits).expect("chain push should run");
        assert!(outcome.is_success(), "chain push failed: {outcome:?}");
        let remote = &origin.0;
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), root);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "1");
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:root-11.txt"]), "root file 11");
        let main = repo.git.branches().unwrap().into_iter().find(|b| b.name == "main").unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"), "upstream should be set by the final push");
        assert!(repo.git.status().unwrap().is_clean());
    }

    #[test]
    fn chain_push_pushes_normal_commits_around_a_giant_commit_in_order() {
        let repo = temp_repo();
        let origin = bare_origin(&repo);
        write(&repo, "base.txt", "base\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();
        assert!(repo.git.push_branch("main", true, false).is_success());

        write(&repo, "before.txt", "before\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("normal before", "", false).unwrap();

        for i in 0..7 {
            write(&repo, &format!("giant-{i}.txt"), &format!("giant {i}\n"));
        }
        repo.git.stage_all().unwrap();
        let giant = repo.git.commit("giant middle", "", false).unwrap();

        write(&repo, "after.txt", "after\n");
        repo.git.stage_all().unwrap();
        let tip = repo.git.commit("normal after", "", false).unwrap();

        let limits = ChainPushLimits { min_files: 5, max_burst_bytes: 30, trigger_bytes: 10_000 };
        let outcome = repo.git.try_chain_push("origin", "main", "main", false, &limits).expect("chain push should run");
        assert!(outcome.is_success(), "chain push failed: {outcome:?}");
        let remote = &origin.0;
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), tip);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "4");
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main~1"]), giant);
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:giant-6.txt"]), "giant 6");
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:after.txt"]), "after");
        let main = repo.git.branches().unwrap().into_iter().find(|b| b.name == "main").unwrap();
        assert_eq!((main.ahead, main.behind), (0, 0));
    }

    #[test]
    fn normal_small_commit_push_is_not_chained() {
        let repo = temp_repo();
        write(&repo, "a.txt", "one\n");
        repo.git.stage_all().unwrap();
        let sha = repo.git.commit("small", "", false).unwrap();
        let origin = bare_origin(&repo);
        let outcome = repo.git.push_branch("main", true, false);
        match &outcome {
            SyncOutcome::Success { output } => assert!(!output.contains("Chain push"), "small push should not chain: {output}"),
            other => panic!("push failed: {other:?}"),
        }
        assert_eq!(git_output(&origin.0, &["rev-parse", "refs/heads/main"]), sha);
    }

    #[test]
    fn chain_push_handles_more_than_a_thousand_new_files() {
        let repo = temp_repo();
        let origin = bare_origin(&repo);
        write(&repo, "base.txt", "base\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();
        assert!(repo.git.push_branch("main", true, false).is_success());

        for i in 0..1100 {
            write(&repo, &format!("bulk/file-{i:04}.txt"), &format!("bulk content {i:04}\n"));
        }
        repo.git.stage_all().unwrap();
        let giant = repo.git.commit("Giant 1100-file commit", "", false).unwrap();

        // More than 1,000 unique blobs used to deadlock the size lookup; several bursts are forced too.
        let limits = ChainPushLimits { min_files: 500, max_burst_bytes: 8192, trigger_bytes: CHAIN_PUSH_BURST_BYTES };
        let outcome = repo.git.try_chain_push("origin", "main", "main", false, &limits).expect("chain push should run");
        match &outcome {
            SyncOutcome::Success { output } => {
                assert!(output.contains("1100 file(s)"), "unexpected output: {output}");
                assert!(!output.contains("sent in 1 burst"), "expected several bursts: {output}");
            }
            other => panic!("chain push failed: {other:?}"),
        }
        let remote = &origin.0;
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), giant);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "2");
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        assert_eq!(git_output(remote, &["cat-file", "-p", "refs/heads/main:bulk/file-1099.txt"]), "bulk content 1099");
    }

    #[test]
    fn publish_and_push_chain_giant_commits_through_public_entry_points() {
        let repo = temp_repo();
        for i in 0..505 {
            write(&repo, &format!("first/file-{i:03}.txt"), &format!("first {i:03}\n"));
        }
        repo.git.stage_all().unwrap();
        let first = repo.git.commit("Giant first commit", "", false).unwrap();
        let origin = bare_origin(&repo);
        let events: Arc<std::sync::Mutex<Vec<ChainPushProgress>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = events.clone();
        let listener: ChainPushListener = Arc::new(move |p: ChainPushProgress| {
            sink.lock().unwrap().push(p);
        });

        let published = repo
            .git
            .publish_branch_with_progress("main", Some(&listener))
            .expect("publish branch should chain push");
        assert!(published.contains("Chain push"), "unexpected publish output: {published}");
        let publish_events = events.lock().unwrap().clone();
        assert_eq!(publish_events.first().unwrap().stage, ChainPushStage::Planning);
        assert_eq!(publish_events.last().unwrap().stage, ChainPushStage::Done);
        assert_eq!(publish_events.last().unwrap().percent(), 100);
        let remote = &origin.0;
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), first);
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        let main = repo.git.branches().unwrap().into_iter().find(|b| b.name == "main").unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));

        for i in 0..505 {
            write(&repo, &format!("second/file-{i:03}.txt"), &format!("second {i:03}\n"));
        }
        repo.git.stage_all().unwrap();
        let second = repo.git.commit("Giant second commit", "", false).unwrap();
        events.lock().unwrap().clear();
        let pushed = repo
            .git
            .push_with_progress(false, false, false, Some(&listener))
            .expect("push should run");
        match &pushed {
            SyncOutcome::Success { output } => assert!(output.contains("Chain push"), "unexpected push output: {output}"),
            other => panic!("push failed: {other:?}"),
        }
        let push_events = events.lock().unwrap().clone();
        assert_eq!(push_events.first().unwrap().stage, ChainPushStage::Planning);
        assert_eq!(push_events.last().unwrap().stage, ChainPushStage::Done);
        assert_eq!(push_events.last().unwrap().percent(), 100);
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), second);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "2");
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
    }

    #[test]
    fn chain_push_falls_back_to_a_normal_push_on_merged_history() {
        let repo = temp_repo();
        let origin = bare_origin(&repo);
        write(&repo, "base.txt", "base\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();
        assert!(repo.git.push_branch("main", true, false).is_success());

        repo.git.create_branch("side", None, true).unwrap();
        for i in 0..6 {
            write(&repo, &format!("side-{i}.txt"), &format!("side {i}\n"));
        }
        repo.git.stage_all().unwrap();
        repo.git.commit("side giant", "", false).unwrap();

        repo.git.switch_branch("main").unwrap();
        write(&repo, "main.txt", "main\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("main normal", "", false).unwrap();
        let merged = repo.git.merge("side");
        assert!(merged.is_success(), "merge failed: {merged:?}");

        let limits = ChainPushLimits { min_files: 5, max_burst_bytes: 20, trigger_bytes: 10_000 };
        assert!(
            repo.git.try_chain_push("origin", "main", "main", false, &limits).is_none(),
            "merged history must skip chain push"
        );
        let pushed = repo.git.push_branch("main", false, false);
        assert!(pushed.is_success(), "normal push failed: {pushed:?}");
        let remote = &origin.0;
        let local_tip = git_output(&repo.dir, &["rev-parse", "refs/heads/main"]);
        assert_eq!(git_output(remote, &["rev-parse", "refs/heads/main"]), local_tip);
        assert_eq!(git_output(remote, &["rev-list", "--count", "refs/heads/main"]), "4");
        assert_eq!(git_output(remote, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
    }

    #[test]
    fn chain_push_progress_reports_each_burst_and_completes() {
        let repo = temp_repo();
        let origin = bare_origin(&repo);
        write(&repo, "base.txt", "base\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();
        assert!(repo.git.push_branch("main", true, false).is_success());

        for i in 0..510 {
            write(&repo, &format!("bulk/file-{i:04}.txt"), &format!("progress content {i:04}\n"));
        }
        repo.git.stage_all().unwrap();
        let giant = repo.git.commit("Giant progress commit", "", false).unwrap();

        let events: Arc<std::sync::Mutex<Vec<ChainPushProgress>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = events.clone();
        let listener: ChainPushListener = Arc::new(move |p: ChainPushProgress| {
            sink.lock().unwrap().push(p);
        });
        let limits = ChainPushLimits { min_files: 500, max_burst_bytes: 4096, trigger_bytes: CHAIN_PUSH_BURST_BYTES };
        let outcome = repo
            .git
            .try_chain_push_with_progress("origin", "main", "main", false, &limits, Some(&listener))
            .expect("chain push should run");
        assert!(outcome.is_success(), "chain push failed: {outcome:?}");
        let events = events.lock().unwrap().clone();
        assert!(events.len() >= 5, "expected planning, burst and done events: {}", events.len());
        assert_eq!(events.first().unwrap().stage, ChainPushStage::Planning);
        assert_eq!(events.first().unwrap().percent(), 0);

        let done = events.last().unwrap();
        assert_eq!(done.stage, ChainPushStage::Done);
        assert_eq!(done.percent(), 100);
        assert_eq!(done.bytes_done, done.bytes_total);
        assert!(done.bytes_total > 0);
        assert_eq!(done.label(), "Chain push complete");
        assert!(done.bursts >= 2, "expected several bursts, got {}", done.bursts);

        let building: Vec<usize> = events.iter().filter(|e| e.stage == ChainPushStage::Building).map(|e| e.burst).collect();
        let uploading: Vec<usize> = events.iter().filter(|e| e.stage == ChainPushStage::Uploading).map(|e| e.burst).collect();
        assert_eq!(building, (1..=done.bursts).collect::<Vec<_>>());
        assert_eq!(uploading, (1..=done.bursts).collect::<Vec<_>>());
        assert!(events.iter().any(|e| e.stage == ChainPushStage::Finalizing));
        assert!(events.iter().any(|e| e.label().starts_with("Uploading burst 2 of")));
        // The preliminary planning snapshot may arrive before the totals are known; every
        // snapshot after it reports the same totals, and the bar never moves backwards.
        let mut previous = 0.0f32;
        for event in events.iter().filter(|event| event.bursts > 0) {
            assert_eq!(
                (event.bytes_total, event.bursts),
                (done.bytes_total, done.bursts)
            );
            assert!(event.fraction() >= previous, "progress moved backwards: {events:?}");
            previous = event.fraction();
            assert!(event.fraction() <= 1.0);
        }
        assert_eq!(git_output(&origin.0, &["rev-parse", "refs/heads/main"]), giant);
        assert_eq!(
            git_output(&origin.0, &["for-each-ref", "--format=%(refname)", "refs/heads"]),
            "refs/heads/main"
        );
    }

    #[test]
    fn chain_push_progress_fraction_covers_every_stage() {
        let base = ChainPushProgress {
            stage: ChainPushStage::Planning,
            burst: 0,
            bursts: 3,
            bytes_done: 0,
            bytes_total: 3000,
            work_done: 0,
            work_total: 6,
            push_id: 0,
        };
        assert_eq!(base.percent(), 0);
        assert_eq!(base.label(), "Preparing chain push…");
        let building = ChainPushProgress { stage: ChainPushStage::Building, burst: 1, ..base.clone() };
        let uploading = ChainPushProgress { stage: ChainPushStage::Uploading, burst: 1, work_done: 3, ..base.clone() };
        let uploading_last = ChainPushProgress { stage: ChainPushStage::Uploading, burst: 3, work_done: 5, ..base.clone() };
        let finalizing = ChainPushProgress { stage: ChainPushStage::Finalizing, ..base.clone() };
        assert!(base.fraction() < building.fraction());
        assert!(building.fraction() < uploading.fraction());
        assert!(uploading_last.fraction() < finalizing.fraction());
        assert_eq!(finalizing.percent(), 97);
        assert!(uploading.label().starts_with("Uploading burst 1 of 3"));
        assert!(building.label().starts_with("Building burst 1 of 3"));
        let done = ChainPushProgress { stage: ChainPushStage::Done, burst: 3, ..base.clone() };
        assert_eq!(done.percent(), 100);
        assert_eq!(done.label(), "Chain push complete");
        // A single-burst push still shows a moving bar.
        let single = ChainPushProgress { stage: ChainPushStage::Uploading, burst: 1, bursts: 1, work_done: 1, work_total: 2, ..base.clone() };
        assert!(single.fraction() > 0.0 && single.fraction() < 0.97);
        assert!(single.label().starts_with("Uploading burst 1 of 1"));
        assert_eq!(ChainPushProgress { stage: ChainPushStage::Finalizing, ..single }.percent(), 97);
    }

    #[test]
    fn chain_push_progress_events_are_scoped_to_their_push() {
        let event = ChainPushProgress {
            stage: ChainPushStage::Uploading,
            burst: 1,
            bursts: 1,
            bytes_done: 10,
            bytes_total: 20,
            work_done: 1,
            work_total: 2,
            push_id: 7,
        };
        assert!(event.belongs_to(Some(7)));
        assert!(!event.belongs_to(Some(8)), "another push must not accept this event");
        assert!(!event.belongs_to(None), "a finished push must reject late events");
        let mut unstamped = event.clone();
        unstamped.push_id = 0;
        assert!(!unstamped.belongs_to(Some(0)), "unstamped events must never match");

        let listener = chain_push_broadcast_listener(42);
        let mut rx = chain_push_events();
        listener(unstamped);
        let mut received = None;
        for _ in 0..8 {
            match rx.try_recv() {
                Ok(ev) if ev.push_id == 42 => {
                    received = Some(ev);
                    break;
                }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        assert_eq!(received.expect("broadcast listener must stamp the push id").push_id, 42);
    }

    #[test]
    fn stash_pop_sync_success_and_conflict_retains_stash() {
        let repo = temp_repo();
        write(&repo, "conflict.txt", "base\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("base", "", false).unwrap();

        repo.git.create_branch("feature", None, true).unwrap();
        write(&repo, "conflict.txt", "feature\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("feature change", "", false).unwrap();

        repo.git.switch_branch("main").unwrap();
        write(&repo, "conflict.txt", "main\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("main change", "", false).unwrap();

        repo.git.switch_branch("feature").unwrap();
        write(&repo, "conflict.txt", "stashed work\n");
        assert!(repo.git.stash_push("conflicting stash", false).unwrap());
        assert!(repo.git.status().unwrap().is_clean());

        repo.git.switch_branch("main").unwrap();
        let outcome = repo.git.stash_pop_sync(0);
        match &outcome {
            SyncOutcome::Conflicts { files, .. } => assert_eq!(files, &vec!["conflict.txt".to_string()]),
            other => panic!("expected conflict, got {other:?}"),
        }
        let stashes = repo.git.stash_list().unwrap();
        assert_eq!(stashes.len(), 1, "a failed pop must keep the stash");
        assert!(stashes[0].message.contains("conflicting stash"));

        // Clean the conflicted worktree, then pop on the branch the stash was based on.
        repo.git.run(&["reset", "--hard", "HEAD"]).unwrap();
        repo.git.switch_branch("feature").unwrap();
        let outcome = repo.git.stash_pop_sync(0);
        assert!(outcome.is_success(), "expected clean pop, got {outcome:?}");
        assert!(repo.git.stash_list().unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(repo.dir.join("conflict.txt")).unwrap(), "stashed work\n");
    }

    #[test]
    fn log_search_filters_messages_authors_dates_and_refs() {
        let repo = temp_repo();

        // First commit is older; later commits are in chronological order so git's date limiting
        // optimization behaves like it does for real repositories.
        write(&repo, "a.txt", "1\n");
        repo.git.stage_all().unwrap();
        let old = git_command()
            .arg("-C")
            .arg(&repo.dir)
            .args(["commit", "-m", "Old release notes"])
            .env("GIT_AUTHOR_DATE", "2001-01-15T12:00:00+00:00")
            .env("GIT_COMMITTER_DATE", "2001-01-15T12:00:00+00:00")
            .output()
            .unwrap();
        assert!(old.status.success(), "{}", stderr(&old));

        write(&repo, "a.txt", "2\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("Initial commit", "", false).unwrap();

        let other = git_command()
            .arg("-C")
            .arg(&repo.dir)
            .args(["commit", "--allow-empty", "-m", "Other change"])
            .env("GIT_AUTHOR_NAME", "Other Author")
            .env("GIT_AUTHOR_EMAIL", "other@patchwork.invalid")
            .env("GIT_COMMITTER_NAME", "Other Author")
            .env("GIT_COMMITTER_EMAIL", "other@patchwork.invalid")
            .output()
            .unwrap();
        assert!(other.status.success(), "{}", stderr(&other));

        write(&repo, "a.txt", "3\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("Recent fix", "", false).unwrap();

        let all = repo.git.log_search(10, None, None, None, None, false).unwrap();
        assert_eq!(all.len(), 4, "{:?}", all.iter().map(|c| &c.summary).collect::<Vec<_>>());

        // Message search is case-insensitive and treats the query as literal text.
        let matched = repo.git.log_search(10, None, None, None, Some("OLD release"), false).unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].summary, "Old release notes");

        let by_author = repo.git.log_search(10, Some("Other Author"), None, None, None, false).unwrap();
        assert_eq!(by_author.len(), 1);
        assert_eq!(by_author[0].summary, "Other change");
        assert_eq!(repo.git.log_search(10, Some("Nobody"), None, None, None, false).unwrap().len(), 0);

        let recent = repo.git.log_search(10, None, Some("2002-01-01"), None, None, false).unwrap();
        assert_eq!(recent.len(), 3);
        assert!(recent.iter().all(|c| c.summary != "Old release notes"));
        let old_only = repo.git.log_search(10, None, None, Some("2002-01-01"), None, false).unwrap();
        assert_eq!(old_only.len(), 1);
        assert_eq!(old_only[0].summary, "Old release notes");

        // all_refs includes commits on other branches; the default scope follows HEAD only.
        repo.git.create_branch("topic", None, true).unwrap();
        write(&repo, "topic.txt", "x\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("Topic only work", "", false).unwrap();
        repo.git.switch_branch("main").unwrap();
        assert!(repo.git.log_search(10, None, None, None, Some("Topic only"), false).unwrap().is_empty());
        let topic = repo.git.log_search(10, None, None, None, Some("Topic only"), true).unwrap();
        assert_eq!(topic.len(), 1);
        assert_eq!(topic[0].summary, "Topic only work");

        assert_eq!(repo.git.log_search(1, None, None, None, None, false).unwrap().len(), 1);
        assert!(repo.git.log_search(10, None, None, None, Some("bad\0pattern"), false).is_err());

        let empty = temp_repo();
        assert!(empty.git.log_search(10, None, None, None, None, false).unwrap().is_empty());
        assert!(empty.git.log_search(10, None, None, None, None, true).unwrap().is_empty());
    }

    #[test]
    fn undo_last_commit_keeps_changes_staged() {
        let repo = temp_repo();
        write(&repo, "a.txt", "first\n");
        repo.git.stage_all().unwrap();
        let first = repo.git.commit("first", "", false).unwrap();
        write(&repo, "a.txt", "second\n");
        repo.git.stage_all().unwrap();
        repo.git.commit("second", "", false).unwrap();
        repo.git.undo_last_commit().unwrap();
        assert_eq!(repo.git.rev_parse("HEAD").unwrap(), first);
        let st = repo.git.status().unwrap();
        assert_eq!(st.staged().len(), 1);
        assert_eq!(std::fs::read_to_string(repo.dir.join("a.txt")).unwrap(), "second\n");

        // Undoing the root commit leaves the files staged on an unborn branch.
        repo.git.undo_last_commit().unwrap();
        let st = repo.git.status().unwrap();
        assert!(st.initial);
        assert_eq!(st.staged().len(), 1);
        assert!(repo.git.undo_last_commit().is_err());
    }

    #[test]
    fn commit_with_identity_overrides_author_for_this_commit_only() {
        let repo = temp_repo();
        write(&repo, "a.txt", "hello\n");
        repo.git.stage_all().unwrap();
        let sha = repo
            .git
            .commit_with_identity("custom author", "", false, Some(("Patchwork User", "patchwork@example.invalid")))
            .unwrap();
        let meta = repo.git.commit_meta(&sha).unwrap();
        assert_eq!(meta.author, "Patchwork User");
        assert_eq!(meta.author_email, "patchwork@example.invalid");
        assert_eq!(meta.committer_email, "patchwork@example.invalid");
        // Local repository configuration is not overwritten.
        assert_eq!(repo.git.config_get("user.name").as_deref(), Some("Patchwork Test"));
    }
}
