//! Thin wrappers around the `git` command-line, with non-interactive
//! safeguards that prevent fetch and clone operations from hanging on a
//! credential or passphrase prompt.

use crate::core::process::{run_logged, Cmd};
use std::collections::HashMap;

/// Returns a `Command` for `git` with `safe.directory=*` injected via
/// environment variables so that repositories on drives without ownership
/// metadata (common on Windows with exFAT/network drives) don't fail.
///
/// This is ephemeral — it only affects processes spawned by the launcher
/// and never modifies the user's global `.gitconfig`.
fn git_command() -> Command {
    let mut cmd = Command::new("git");
    cmd.env("GIT_CONFIG_COUNT", "1");
    cmd.env("GIT_CONFIG_KEY_0", "safe.directory");
    cmd.env("GIT_CONFIG_VALUE_0", "*");
    cmd
}

/// Appends one command-scope Git config entry without overwriting URL mirror
/// rules already encoded in `GIT_CONFIG_*` by `core::env`.
fn append_runtime_config(
    env: &mut HashMap<String, String>,
    key: impl Into<String>,
    value: impl Into<String>,
) {
    let index = env
        .get("GIT_CONFIG_COUNT")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    env.insert(format!("GIT_CONFIG_KEY_{index}"), key.into());
    env.insert(format!("GIT_CONFIG_VALUE_{index}"), value.into());
    env.insert("GIT_CONFIG_COUNT".into(), (index + 1).to_string());
}

fn safe_directory_env(mut env: HashMap<String, String>) -> HashMap<String, String> {
    append_runtime_config(&mut env, "safe.directory", "*");
    env
}

/// Merges non-interactive safeguards into the caller-supplied environment.
///
/// Without these, a `git fetch` against an auth-required remote can hang
/// forever waiting for stdin. The injected variables disable prompts and
/// cap SSH connect time so dead remotes fail fast.
///
/// - `GIT_TERMINAL_PROMPT=0` disables git's built-in credential prompt.
/// - `GCM_INTERACTIVE=Never` silences Git Credential Manager popups.
/// - `GIT_ASKPASS` and `SSH_ASKPASS` are emptied and `SSH_ASKPASS_REQUIRE`
///   is set to `never` to suppress GUI askpass helpers.
/// - `GIT_SSH_COMMAND` forces `BatchMode=yes` and a 10 second connect
///   timeout.
fn no_prompt_env(mut env: HashMap<String, String>) -> HashMap<String, String> {
    env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    env.insert("GCM_INTERACTIVE".into(), "Never".into());
    env.insert("GIT_ASKPASS".into(), String::new());
    env.insert("SSH_ASKPASS".into(), String::new());
    env.insert("SSH_ASKPASS_REQUIRE".into(), "never".into());
    if !env.contains_key("GIT_SSH_COMMAND") {
        env.insert(
            "GIT_SSH_COMMAND".into(),
            "ssh -o BatchMode=yes -o ConnectTimeout=10 -o StrictHostKeyChecking=accept-new".into(),
        );
    }
    safe_directory_env(env)
}
use anyhow::Result;
use std::path::Path;
use std::process::Command;

/// Per-command retry settings captured when a version-management task is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Additional attempts after the first failure.
    pub count: u64,
    /// Fixed delay before each retry, in seconds.
    pub delay_secs: u64,
}

impl From<&crate::core::config::General> for RetryPolicy {
    fn from(general: &crate::core::config::General) -> Self {
        Self {
            count: general.git_retry_count,
            delay_secs: general.git_retry_delay_secs,
        }
    }
}

impl RetryPolicy {
    fn run(self, target: &Path, mut operation: impl FnMut() -> Result<bool>) -> Result<bool> {
        let mut retries = 0;
        loop {
            let result = operation();
            if let Err(error) = &result {
                crate::core::log_bus::push("git", error.to_string());
            }
            if matches!(result, Ok(true)) || retries == self.count {
                return result;
            }
            retries += 1;
            crate::core::log_bus::push(
                "git",
                crate::core::i18n::t_args(
                    "git_retry_notice",
                    &[
                        ("target", &target.display().to_string()),
                        ("delay", &self.delay_secs.to_string()),
                        ("n", &retries.to_string()),
                        ("max", &self.count.to_string()),
                    ],
                ),
            );
            std::thread::sleep(std::time::Duration::from_secs(self.delay_secs));
        }
    }
}

/// One commit produced by `git log`.
#[derive(Debug, Clone)]
pub struct Commit {
    /// Short commit hash.
    pub short: String,
    /// Commit subject (first line of the message).
    pub subject: String,
    /// Commit date as `YYYY-MM-DD HH:MM:SS`.
    pub date: String,
}

/// Returns the last `n` commits reachable from `HEAD`, newest first.
pub fn log(repo: &Path, n: usize) -> Result<Vec<Commit>> {
    log_impl(repo, n, false)
}

/// Returns the last `n` commits reachable from any ref (local or remote).
///
/// Includes commits that exist only on `origin/…` and have not been pulled.
pub fn log_all(repo: &Path, n: usize) -> Result<Vec<Commit>> {
    log_impl(repo, n, true)
}

fn log_impl(repo: &Path, n: usize, all: bool) -> Result<Vec<Commit>> {
    let mut cmd = git_command();
    cmd.arg("-C").arg(repo).arg("log").arg(format!("-n{n}"));
    if all {
        cmd.arg("--all");
    }
    // Display the commit date (`%cd`) so the column matches the sort key.
    // `--date-order` and `--author-date-order` only constrain parent
    // ordering during topology traversal; they do not produce a strictly
    // time-monotonic listing, so the parsed output is sorted below.
    let out = cmd
        .arg("--pretty=format:%h\x1f%s\x1f%cd")
        .arg("--date=format:%Y-%m-%d %H:%M:%S")
        .output()?;
    if !out.status.success() {
        anyhow::bail!("git log failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut commits: Vec<Commit> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, '\x1f');
            Some(Commit {
                short: it.next()?.to_string(),
                subject: it.next()?.to_string(),
                date: it.next()?.to_string(),
            })
        })
        .collect();
    // `YYYY-MM-DD HH:MM:SS` is lexicographically equivalent to chronological
    // order, so a plain string compare yields the correct descending sort.
    commits.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(commits)
}

/// Returns the short hash of the current `HEAD`, or `None` on failure.
pub fn current_commit(repo: &Path) -> Option<String> {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .arg("rev-parse")
        .arg("--short")
        .arg("HEAD")
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

/// Returns the current branch name, or `None` if `HEAD` is detached.
///
/// `rev-parse --abbrev-ref HEAD` returns the literal string `"HEAD"` for a
/// detached head, which is treated as "no branch" so callers can safely
/// use `@{u}` only when this returns `Some`.
pub fn current_branch(repo: &Path) -> Option<String> {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .arg("rev-parse")
        .arg("--abbrev-ref")
        .arg("HEAD")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if name.is_empty() || name == "HEAD" {
        None
    } else {
        Some(name)
    }
}

/// Returns the number of commits the upstream is ahead of local `HEAD`.
///
/// Network-free; reflects whatever refs the local clone last fetched.
/// Returns 0 when no upstream is configured and the fallback targets are
/// unavailable. The computation tries `HEAD..@{u}` first, then
/// `HEAD..origin/HEAD` for detached heads, then `HEAD..FETCH_HEAD`.
pub fn behind_upstream(repo: &Path) -> u32 {
    for target in ["@{u}", "origin/HEAD", "FETCH_HEAD"] {
        let out = git_command()
            .arg("-C")
            .arg(repo)
            .arg("rev-list")
            .arg("--count")
            .arg(format!("HEAD..{target}"))
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                if let Ok(n) = String::from_utf8_lossy(&o.stdout).trim().parse::<u32>() {
                    return n;
                }
            }
        }
    }
    0
}

/// Returns the URL configured for `origin`, or `None` on failure.
pub fn remote_url(repo: &Path) -> Option<String> {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .arg("config")
        .arg("--get")
        .arg("remote.origin.url")
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

/// Runs `git fetch --all` with non-interactive safeguards applied.
pub fn fetch(
    repo: &Path,
    env: std::collections::HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("fetch")
                .arg("--all")
                .envs(no_prompt_env(env.clone())),
        )
    })
}

#[derive(Debug, PartialEq, Eq)]
enum ConnectivityStatus {
    Intact,
    MissingOrCorrupt,
    Indeterminate(String),
}

fn connectivity_status(repo: &Path, env: HashMap<String, String>) -> Result<ConnectivityStatus> {
    crate::core::log_bus::push(
        "git",
        format!(
            "$ git -C {} fsck --connectivity-only --no-dangling",
            repo.display()
        ),
    );
    let output = git_command()
        .arg("-C")
        .arg(repo)
        .arg("fsck")
        .arg("--connectivity-only")
        .arg("--no-dangling")
        .envs(safe_directory_env(env))
        // Keep classification stable even when the user's Git locale is not
        // English. User-facing launcher text remains localised separately.
        .env("LC_ALL", "C")
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in stdout.lines().chain(stderr.lines()) {
        crate::core::log_bus::push("git", line);
    }
    if output.status.success() {
        return Ok(ConnectivityStatus::Intact);
    }

    let diagnostics = format!("{stdout}\n{stderr}");
    let lower = diagnostics.to_ascii_lowercase();
    let confirmed_corruption = [
        "missing blob",
        "missing tree",
        "missing commit",
        "missing tag",
        "broken link from",
        "object corrupt or missing",
        "is corrupt",
        "object file",
        "hash mismatch",
        "invalid sha1 pointer",
        "invalid object",
    ]
    .iter()
    .any(|marker| lower.contains(marker));
    if confirmed_corruption {
        Ok(ConnectivityStatus::MissingOrCorrupt)
    } else {
        let detail = diagnostics
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("git fsck failed without diagnostics")
            .trim()
            .to_string();
        Ok(ConnectivityStatus::Indeterminate(detail))
    }
}

/// Checks that every object needed by reachable commits exists locally.
/// Dangling objects are intentionally ignored because they are harmless and
/// common after normal Git operations.
#[cfg(test)]
fn fsck_connectivity(repo: &Path, env: HashMap<String, String>) -> Result<bool> {
    Ok(connectivity_status(repo, env)? == ConnectivityStatus::Intact)
}

/// Fetches all configured remotes without object negotiation, asking the
/// remote to resend reachable objects even when local refs already advertise
/// them. This is the non-destructive recovery path for missing Git objects.
pub fn force_refetch(
    repo: &Path,
    env: HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("fetch")
                .arg("--all")
                .arg("--refetch")
                .envs(no_prompt_env(env.clone())),
        )
    })
}

fn recover_missing_objects(
    repo: &Path,
    env: &HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<()> {
    crate::core::log_bus::push(
        "git",
        format!(
            "{}: reachable objects are missing; attempting one forced refetch",
            repo.display()
        ),
    );
    if !force_refetch(repo, env.clone(), retry)? {
        anyhow::bail!(
            "repository is corrupt and forced refetch failed (or this Git version does not support --refetch); upgrade Git or reinstall the repository"
        );
    }
    match connectivity_status(repo, env.clone())? {
        ConnectivityStatus::Intact => {}
        ConnectivityStatus::MissingOrCorrupt => anyhow::bail!(
            "repository still has missing objects after forced refetch; reinstall the repository"
        ),
        ConnectivityStatus::Indeterminate(detail) => anyhow::bail!(
            "repository integrity could not be verified after forced refetch: {detail}"
        ),
    }
    crate::core::log_bus::push(
        "git",
        format!("{}: repository object database recovered", repo.display()),
    );
    Ok(())
}

/// Fetches normally, then repairs a confirmed missing-object condition once.
/// A clean connectivity check means the fetch failed for some other reason,
/// so no high-write-volume refetch is attempted.
pub fn fetch_with_recovery(
    repo: &Path,
    env: HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<()> {
    if fetch(repo, env.clone(), retry)? {
        return Ok(());
    }
    match connectivity_status(repo, env.clone())? {
        ConnectivityStatus::Intact => anyhow::bail!(
            "git fetch failed, but repository connectivity is intact; see the task log"
        ),
        ConnectivityStatus::MissingOrCorrupt => recover_missing_objects(repo, &env, retry),
        ConnectivityStatus::Indeterminate(detail) => anyhow::bail!(
            "git fetch failed and repository corruption could not be confirmed: {detail}"
        ),
    }
}

/// Returns whether the local clone has a shallow-history boundary.
///
/// A shallow clone caps `git log` at the boundary, so listing older
/// versions requires a deepening fetch first.
pub fn is_shallow(repo: &Path) -> bool {
    git_command()
        .arg("-C")
        .arg(repo)
        .arg("rev-parse")
        .arg("--is-shallow-repository")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(false)
}

/// Deepens a shallow clone until `is_shallow` reports false.
///
/// Tries `--unshallow` first; if the repo is still shallow afterwards
/// (some mirrors silently refuse `--unshallow`), falls back to a fetch
/// with a very large `--depth`. Returns whether the repository ended up
/// non-shallow.
pub fn deepen_until_full(
    repo: &Path,
    env: std::collections::HashMap<String, String>,
    retry: RetryPolicy,
) -> bool {
    if !is_shallow(repo) {
        return true;
    }
    let env = no_prompt_env(env);
    crate::core::log_bus::push("git", "deepening shallow clone (fetch --unshallow)…");
    let _ = retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("fetch")
                .arg("--unshallow")
                .arg("--tags")
                .envs(env.clone()),
        )
    });
    if !is_shallow(repo) {
        return true;
    }
    crate::core::log_bus::push("git", "still shallow — retrying with --depth=2147483647");
    let _ = retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("fetch")
                .arg("--depth=2147483647")
                .arg("--tags")
                .envs(env.clone()),
        )
    });
    !is_shallow(repo)
}

/// Checks out `rev`, forcing through local changes to tracked files.
///
/// Many ComfyUI custom nodes write config or cache files into their own
/// repository, which makes a plain `git checkout` fail with "Your local
/// changes would be overwritten". Untracked files are left alone. If
/// `checkout --force` still refuses, falls back to `reset --hard`.
pub fn checkout(
    repo: &Path,
    rev: &str,
    env: std::collections::HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    let ok = retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("checkout")
                .arg("--force")
                .arg(rev.to_string())
                .envs(safe_directory_env(env.clone())),
        )
    })?;
    if !ok {
        // Hard-reset to the requested commit. Handles edge cases where
        // `checkout --force` refuses (for example dirty index entries that
        // cannot be discarded by a plain checkout).
        crate::core::log_bus::push("git", "checkout --force failed; trying reset --hard");
        return reset_hard(repo, rev, env, retry);
    }
    Ok(true)
}

/// Runs `git reset --hard <rev>`.
///
/// Used by Reinstall All to force the working tree to match upstream,
/// discarding local edits to tracked files.
pub fn reset_hard(
    repo: &Path,
    rev: &str,
    env: std::collections::HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    retry.run(repo, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("-C")
                .arg(repo.display().to_string())
                .arg("reset")
                .arg("--hard")
                .arg(rev.to_string())
                .envs(safe_directory_env(env.clone())),
        )
    })
}

fn reset_to_available_upstream(
    repo: &Path,
    env: &HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    let targets: &[&str] = if current_branch(repo).is_some() {
        &["@{u}", "origin/HEAD", "FETCH_HEAD"]
    } else {
        &["origin/HEAD", "FETCH_HEAD"]
    };
    for target in targets {
        if reset_hard(repo, target, env.clone(), retry)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Brings a repository to its available upstream HEAD and performs one
/// non-destructive object refetch when a connectivity check proves the local
/// object database is incomplete.
pub fn sync_to_upstream(
    repo: &Path,
    env: HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<()> {
    fetch_with_recovery(repo, env.clone(), retry)?;
    if reset_to_available_upstream(repo, &env, retry)? {
        return Ok(());
    }

    // A successful fetch can still leave a pre-existing missing object
    // untouched because normal negotiation trusts the advertised refs. Only
    // force a resend when fsck confirms that condition.
    match connectivity_status(repo, env.clone())? {
        ConnectivityStatus::Intact => {
            anyhow::bail!("no upstream target could be reset; repository connectivity is intact")
        }
        ConnectivityStatus::MissingOrCorrupt => recover_missing_objects(repo, &env, retry)?,
        ConnectivityStatus::Indeterminate(detail) => anyhow::bail!(
            "upstream reset failed and repository corruption could not be confirmed: {detail}"
        ),
    }
    if reset_to_available_upstream(repo, &env, retry)? {
        Ok(())
    } else {
        anyhow::bail!("repository was recovered, but no upstream target could be reset")
    }
}

/// Runs `git clone <url> <dest>` with non-interactive safeguards applied.
pub fn clone(
    url: &str,
    dest: &Path,
    env: std::collections::HashMap<String, String>,
    retry: RetryPolicy,
) -> Result<bool> {
    retry.run(dest, || {
        run_logged(
            "git",
            Cmd::new("git")
                .arg("clone")
                .arg(url.to_string())
                .arg(dest.display().to_string())
                .envs(no_prompt_env(env.clone())),
        )
    })
}

/// One release tag together with the commit it points at.
#[derive(Debug, Clone)]
pub struct TagCommit {
    /// Tag name, for example `v0.3.42`.
    pub tag: String,
    /// Short SHA in git's default abbreviation (the same length `git log %h`
    /// produces in this repository).
    pub commit_short: String,
    /// Commit date in `YYYY-MM-DD` form.
    pub commit_date: String,
    /// Commit subject.
    pub commit_subject: String,
}

/// Parses a `vMAJOR.MINOR.PATCH` tag into a tuple, or `None` on mismatch.
fn parse_release_tag(s: &str) -> Option<(u32, u32, u32)> {
    let rest = s.strip_prefix('v')?;
    let mut parts = rest.split('.');
    let a = parts.next()?.parse::<u32>().ok()?;
    let b = parts.next()?.parse::<u32>().ok()?;
    let c = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

/// Enumerates `v<major>.<minor>.<patch>` release tags in the repository,
/// descending by version. Annotated tags resolve to their peeled commit.
pub fn tags_pointing_at_releases(repo: &Path) -> Vec<TagCommit> {
    let out = match git_command()
        .arg("-C")
        .arg(repo)
        .arg("for-each-ref")
        .arg("--format=%(objectname) %(*objectname) %(refname:short)")
        .arg("refs/tags/v*.*.*")
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut tags: Vec<(u32, u32, u32, String, String)> = Vec::new();
    for line in text.lines() {
        // Format: "<objectname> <*objectname> <refname:short>". A
        // lightweight tag has an empty `*objectname`, yielding two
        // space-separated fields instead of three.
        let mut it = line.splitn(3, ' ');
        let obj = it.next().unwrap_or("");
        let peeled = it.next().unwrap_or("");
        let name = it.next().unwrap_or("");
        let (name, sha) = if name.is_empty() {
            // Two fields: the second is the refname, no peel.
            (peeled, obj)
        } else if peeled.is_empty() {
            (name, obj)
        } else {
            (name, peeled)
        };
        if name.is_empty() || sha.is_empty() {
            continue;
        }
        let Some((a, b, c)) = parse_release_tag(name) else {
            continue;
        };
        tags.push((a, b, c, name.to_string(), sha.to_string()));
    }
    tags.sort_by_key(|y| std::cmp::Reverse((y.0, y.1, y.2)));
    let mut out_vec = Vec::with_capacity(tags.len());
    for (_, _, _, tag, sha) in tags {
        let (short, date, subject) = show_short_date_subject(repo, &sha);
        let _ = sha;
        out_vec.push(TagCommit {
            tag,
            commit_short: short,
            commit_date: date,
            commit_subject: subject,
        });
    }
    out_vec
}

fn show_short_date_subject(repo: &Path, sha: &str) -> (String, String, String) {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .arg("show")
        .arg("-s")
        .arg("--format=%h\x1f%cs\x1f%s")
        .arg(sha)
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let mut it = s.splitn(3, '\x1f');
            let short = it.next().unwrap_or("").to_string();
            let date = it.next().unwrap_or("").to_string();
            let subject = it.next().unwrap_or("").to_string();
            return (short, date, subject);
        }
    }
    (String::new(), String::new(), String::new())
}

/// Returns the release tag name when `HEAD` points exactly at a tag of the
/// form `v<major>.<minor>.<patch>`.
pub fn current_release_tag(repo: &Path) -> Option<String> {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .arg("describe")
        .arg("--tags")
        .arg("--exact-match")
        .arg("HEAD")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if parse_release_tag(&name).is_some() {
        Some(name)
    } else {
        None
    }
}

#[cfg(test)]
mod runtime_config_tests {
    use super::*;
    use std::ffi::OsStr;

    fn run_git<I, S>(dir: &Path, args: I) -> std::process::Output
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .expect("git command should start")
    }

    fn git_stdout<I, S>(dir: &Path, args: I) -> String
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let output = run_git(dir, args);
        assert!(
            output.status.success(),
            "git failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    #[test]
    fn retries_stop_on_success_and_respect_the_additional_attempt_budget() {
        for (count, failures, expected_attempts, success) in [
            (3, 0, 1, true),
            (3, 2, 3, true),
            (3, 3, 4, true),
            (3, 4, 4, false),
            (0, 1, 1, false),
        ] {
            let mut attempts = 0;
            let result = RetryPolicy {
                count,
                delay_secs: 0,
            }
            .run(Path::new("retry-budget-test"), || {
                attempts += 1;
                Ok(attempts > failures)
            })
            .unwrap();
            assert_eq!(result, success);
            assert_eq!(attempts, expected_attempts);
        }
    }

    #[test]
    fn execution_errors_are_retried_and_the_final_error_is_preserved() {
        let retry = RetryPolicy {
            count: 2,
            delay_secs: 0,
        };
        let mut attempts = 0;
        assert!(retry
            .run(Path::new("retry-error-success-test"), || {
                attempts += 1;
                if attempts < 3 {
                    anyhow::bail!("temporary execution failure");
                }
                Ok(true)
            })
            .unwrap());
        assert_eq!(attempts, 3);

        attempts = 0;
        let error = retry
            .run(Path::new("retry-final-error-test"), || {
                attempts += 1;
                anyhow::bail!("execution failure {attempts}");
            })
            .unwrap_err();
        assert_eq!(attempts, 3);
        assert_eq!(error.to_string(), "execution failure 3");
    }

    #[test]
    fn each_retry_waits_for_the_configured_interval() {
        use std::time::{Duration, Instant};
        let mut starts = Vec::new();
        assert!(RetryPolicy {
            count: 2,
            delay_secs: 1
        }
        .run(Path::new("retry-delay-test"), || {
            starts.push(Instant::now());
            Ok(starts.len() == 3)
        })
        .unwrap());
        for pair in starts.windows(2) {
            assert!(pair[1].duration_since(pair[0]) >= Duration::from_secs(1));
        }
    }

    #[test]
    fn retry_policy_captures_settings_for_the_task() {
        let mut general = crate::core::config::General {
            git_retry_count: 7,
            git_retry_delay_secs: 11,
            ..Default::default()
        };
        let retry = RetryPolicy::from(&general);
        general.git_retry_count = 0;
        general.git_retry_delay_secs = 0;
        assert_eq!(
            retry,
            RetryPolicy {
                count: 7,
                delay_secs: 11
            }
        );
        assert_eq!(
            RetryPolicy::from(&general),
            RetryPolicy {
                count: 0,
                delay_secs: 0
            }
        );
    }

    #[test]
    fn safe_directory_is_appended_after_mirror_rules() {
        let mut env = HashMap::new();
        env.insert("GIT_CONFIG_COUNT".into(), "2".into());
        env.insert("GIT_CONFIG_KEY_0".into(), "url.a.insteadOf".into());
        env.insert("GIT_CONFIG_VALUE_0".into(), "https://a/".into());
        env.insert("GIT_CONFIG_KEY_1".into(), "url.b.insteadOf".into());
        env.insert("GIT_CONFIG_VALUE_1".into(), "https://b/".into());

        let got = safe_directory_env(env);
        assert_eq!(got.get("GIT_CONFIG_COUNT").map(String::as_str), Some("3"));
        assert_eq!(
            got.get("GIT_CONFIG_KEY_0").map(String::as_str),
            Some("url.a.insteadOf")
        );
        assert_eq!(
            got.get("GIT_CONFIG_KEY_1").map(String::as_str),
            Some("url.b.insteadOf")
        );
        assert_eq!(
            got.get("GIT_CONFIG_KEY_2").map(String::as_str),
            Some("safe.directory")
        );
        assert_eq!(got.get("GIT_CONFIG_VALUE_2").map(String::as_str), Some("*"));
    }

    #[cfg(unix)]
    #[test]
    fn git_commands_retry_with_the_same_environment_and_keep_fallback_order() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!(
            "comfyui-git-retry-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let bin = root.join("bin");
        let repo = root.join("repo");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        git_stdout(&repo, ["init", "-b", "main"]);
        git_stdout(&repo, ["config", "user.name", "Launcher Test"]);
        git_stdout(&repo, ["config", "user.email", "launcher@example.invalid"]);
        std::fs::write(repo.join("file.txt"), "original").unwrap();
        git_stdout(&repo, ["add", "file.txt"]);
        git_stdout(&repo, ["commit", "-m", "initial"]);
        let real_git = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        assert!(real_git.status.success());
        let wrapper = bin.join("git");
        std::fs::write(
            &wrapper,
            r#"#!/bin/sh
[ "$GIT_CONFIG_COUNT" = 2 ] || exit 90
[ "$GIT_CONFIG_KEY_0" = url.https://mirror.invalid/.insteadOf ] || exit 91
[ "$GIT_CONFIG_KEY_1" = safe.directory ] || exit 92
count=0
if [ -f "$RETRY_TEST_COUNTER" ]; then read -r count < "$RETRY_TEST_COUNTER"; fi
count=$((count + 1))
printf '%s\n' "$count" > "$RETRY_TEST_COUNTER"
printf '%s\n' "$*" >> "$RETRY_TEST_TRACE"
if [ "$count" -le "$RETRY_TEST_FAILURES" ]; then exit 1; fi
exec "$RETRY_TEST_GIT" "$@"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let counter = root.join("counter");
        let trace = root.join("trace");
        let mut path = vec![bin];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut env = HashMap::from([
            (
                "PATH".into(),
                std::env::join_paths(path)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "RETRY_TEST_GIT".into(),
                String::from_utf8(real_git.stdout).unwrap().trim().into(),
            ),
            ("RETRY_TEST_COUNTER".into(), counter.display().to_string()),
            ("RETRY_TEST_TRACE".into(), trace.display().to_string()),
            ("RETRY_TEST_FAILURES".into(), "1".into()),
            ("GIT_CONFIG_COUNT".into(), "1".into()),
            (
                "GIT_CONFIG_KEY_0".into(),
                "url.https://mirror.invalid/.insteadOf".into(),
            ),
            (
                "GIT_CONFIG_VALUE_0".into(),
                "https://unused.invalid/".into(),
            ),
        ]);
        let retry = RetryPolicy {
            count: 1,
            delay_secs: 0,
        };
        for operation in ["fetch", "refetch", "checkout", "reset", "clone"] {
            std::fs::write(&counter, "0\n").unwrap();
            std::fs::write(&trace, "").unwrap();
            let result = match operation {
                "fetch" => fetch(&repo, env.clone(), retry),
                "refetch" => force_refetch(&repo, env.clone(), retry),
                "checkout" => checkout(&repo, "HEAD", env.clone(), retry),
                "reset" => reset_hard(&repo, "HEAD", env.clone(), retry),
                "clone" => clone(
                    repo.to_str().unwrap(),
                    &root.join("clone"),
                    env.clone(),
                    retry,
                ),
                _ => unreachable!(),
            };
            assert!(result.unwrap(), "{operation} should succeed on retry");
            assert_eq!(std::fs::read_to_string(&counter).unwrap().trim(), "2");
            let trace = std::fs::read_to_string(&trace).unwrap();
            let lines: Vec<_> = trace.lines().collect();
            assert_eq!(lines[0], lines[1], "retry must repeat the same command");
        }
        let shallow = root.join("shallow");
        git_stdout(
            &root,
            [
                "clone",
                "--depth=1",
                &format!("file://{}", repo.display()),
                shallow.to_str().unwrap(),
            ],
        );
        assert!(is_shallow(&shallow));
        std::fs::write(&counter, "0\n").unwrap();
        assert!(deepen_until_full(&shallow, env.clone(), retry));
        assert!(!is_shallow(&shallow));
        assert_eq!(std::fs::read_to_string(&counter).unwrap().trim(), "2");

        std::fs::write(&counter, "0\n").unwrap();
        std::fs::write(&trace, "").unwrap();
        sync_to_upstream(&root.join("clone"), env.clone(), retry).unwrap();
        let sync_trace = std::fs::read_to_string(&trace).unwrap();
        let sync_lines: Vec<_> = sync_trace.lines().collect();
        assert_eq!(sync_lines.len(), 3);
        assert!(sync_lines[..2]
            .iter()
            .all(|line| line.contains(" fetch --all")));
        assert!(sync_lines[2].contains(" reset --hard @{u}"));

        // Both checkout attempts must finish before the existing reset fallback.
        env.insert("RETRY_TEST_FAILURES".into(), "10".into());
        std::fs::write(&counter, "0\n").unwrap();
        std::fs::write(&trace, "").unwrap();
        assert!(!checkout(&repo, "HEAD", env, retry).unwrap());
        let trace = std::fs::read_to_string(&trace).unwrap();
        let lines: Vec<_> = trace.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[..2]
            .iter()
            .all(|line| line.contains(" checkout --force HEAD")));
        assert!(lines[2..]
            .iter()
            .all(|line| line.contains(" reset --hard HEAD")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sync_repairs_a_missing_reachable_object_without_recloning() {
        let root = std::env::temp_dir().join(format!(
            "comfyui-tui-git-recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let source = root.join("source");
        let origin = root.join("origin.git");
        std::fs::create_dir_all(&source).unwrap();

        git_stdout(&source, ["init", "-b", "main"]);
        // This fixture checks object recovery, independent of host line endings.
        git_stdout(&source, ["config", "core.autocrlf", "false"]);
        git_stdout(
            &source,
            ["config", "user.email", "launcher@example.invalid"],
        );
        git_stdout(&source, ["config", "user.name", "Launcher Test"]);
        std::fs::write(source.join("tracked.txt"), "recover me\n").unwrap();
        git_stdout(&source, ["add", "tracked.txt"]);
        git_stdout(&source, ["commit", "-m", "initial"]);
        git_stdout(
            &root,
            [
                "clone",
                "--bare",
                source.to_str().unwrap(),
                origin.to_str().unwrap(),
            ],
        );
        git_stdout(
            &source,
            ["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git_stdout(&source, ["fetch", "origin"]);
        git_stdout(&source, ["branch", "--set-upstream-to=origin/main", "main"]);

        let blob = git_stdout(&source, ["rev-parse", "HEAD:tracked.txt"]);
        let object = source
            .join(".git")
            .join("objects")
            .join(&blob[..2])
            .join(&blob[2..]);
        assert!(object.is_file(), "test object should be loose");
        std::fs::remove_file(&object).unwrap();
        std::fs::remove_file(source.join("tracked.txt")).unwrap();
        assert!(!fsck_connectivity(&source, HashMap::new()).unwrap());

        sync_to_upstream(
            &source,
            HashMap::new(),
            RetryPolicy {
                count: 2,
                delay_secs: 0,
            },
        )
        .expect("forced refetch should recover object");

        assert_eq!(
            std::fs::read_to_string(source.join("tracked.txt")).unwrap(),
            "recover me\n"
        );
        assert!(fsck_connectivity(&source, HashMap::new()).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
}
