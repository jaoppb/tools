//! Running `gh` and returning what it printed.

use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use crate::adapters::github::error::GhError;

/// The `gh` program, or another program with the same interface for tests.
#[derive(Debug, Clone)]
pub struct GhRunner {
    program: String,
}

impl Default for GhRunner {
    fn default() -> Self {
        Self::new("gh")
    }
}

impl GhRunner {
    /// A runner for this program.
    #[must_use]
    pub fn new(program: &str) -> Self {
        Self {
            program: program.to_owned(),
        }
    }

    /// Runs one GraphQL request. Each entry of `fields` is `name=value` and is
    /// passed as a string variable.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn graphql(&self, query: &str, fields: &[String]) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command
            .args(["api", "graphql", "-f"])
            .arg(format!("query={query}"))
            .args(fields.iter().flat_map(|field| ["-f", field.as_str()]));
        run(&mut command)
    }

    /// Runs one GraphQL request whose `variables` are JSON (lists and input objects), sent as the
    /// request body on standard input.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn graphql_json(
        &self,
        query: &str,
        variables: &serde_json::Value,
    ) -> Result<String, GhError> {
        let body = serde_json::json!({ "query": query, "variables": variables }).to_string();
        let mut command = Command::new(&self.program);
        command.args(["api", "graphql", "--input", "-"]);
        run_with_input(&mut command, &body)
    }

    /// Runs a REST API GET request against GitHub.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_get(&self, endpoint: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.args(["api", endpoint]);
        run(&mut command)
    }

    /// Runs a paginated REST API GET request and returns every page as one JSON array of pages.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_get_pages(&self, endpoint: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.args(["api", "--paginate", "--slurp", endpoint]);
        run(&mut command)
    }

    /// Runs a REST API PATCH request against GitHub with a JSON payload provided on standard input.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_patch(&self, endpoint: &str, body: &str) -> Result<String, GhError> {
        self.rest_send("PATCH", endpoint, body)
    }

    /// Runs a REST API PUT request against GitHub with a JSON payload provided on standard input.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_put(&self, endpoint: &str, body: &str) -> Result<String, GhError> {
        self.rest_send("PUT", endpoint, body)
    }

    /// Runs a REST API POST request against GitHub with a JSON payload provided on standard input.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_post(&self, endpoint: &str, body: &str) -> Result<String, GhError> {
        self.rest_send("POST", endpoint, body)
    }

    /// Runs a REST API POST request pinned to `api_version` (the `X-GitHub-Api-Version` header),
    /// with a JSON payload on standard input.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_post_versioned(
        &self,
        endpoint: &str,
        body: &str,
        api_version: &str,
    ) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command
            .args(["api", "-X", "POST", endpoint, "--input", "-", "-H"])
            .arg(format!("X-GitHub-Api-Version: {api_version}"));
        run_with_input(&mut command, body)
    }

    fn rest_send(&self, method: &str, endpoint: &str, body: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.args(["api", "-X", method, endpoint, "--input", "-"]);
        run_with_input(&mut command, body)
    }

    /// Whether `gh` is logged in to a GitHub host.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it is not authenticated.
    pub fn auth_status(&self) -> Result<(), GhError> {
        let mut command = Command::new(&self.program);
        command.args(["auth", "status"]);
        run(&mut command).map(drop)
    }

    /// Opens a pull request from `head` into `base` and returns what `gh` printed (its URL).
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] with what `gh` said when it fails.
    pub fn pr_create(
        &self,
        base: &str,
        head: &str,
        title: &str,
        body: &str,
    ) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.args([
            "pr", "create", "--base", base, "--head", head, "--title", title, "--body", body,
        ]);
        run(&mut command).map(|printed| printed.trim().to_owned())
    }

    /// Whether the `gh stack` extension is installed.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when `gh` is not installed, and [`GhError::Failed`] when the
    /// extension is not.
    pub fn stack_available(&self) -> Result<(), GhError> {
        let mut command = Command::new(&self.program);
        command.args(["stack", "--help"]);
        run(&mut command).map(drop)
    }

    /// Links the existing `branches` (bottom to top) into a stack in the repository at
    /// `directory`, pushes them and opens the pull requests the stack lacks; returns what
    /// `gh stack submit` printed.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] with what `gh` said when a step fails.
    pub fn stack_submit(&self, directory: &Path, branches: &[&str]) -> Result<String, GhError> {
        let mut init = Command::new(&self.program);
        init.current_dir(directory)
            .args(["stack", "init"])
            .args(branches);
        run(&mut init)?;
        let mut submit = Command::new(&self.program);
        submit
            .current_dir(directory)
            .args(["stack", "submit", "--auto", "--open"]);
        run(&mut submit).map(|printed| printed.trim().to_owned())
    }

    /// Sets the title and body of the pull request of `branch`.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] with what `gh` said when it fails.
    pub fn pr_edit(
        &self,
        directory: &Path,
        branch: &str,
        title: &str,
        body: &str,
    ) -> Result<(), GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .args(["pr", "edit", branch, "--title", title, "--body", body]);
        run(&mut command).map(drop)
    }

    /// The URL of the pull request of `branch`.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] with what `gh` said when it fails.
    pub fn pr_url(&self, directory: &Path, branch: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .args(["pr", "view", branch, "--json", "url", "-q", ".url"]);
        run(&mut command).map(|printed| printed.trim().to_owned())
    }

    /// The newest pull request from `branch`, as the JSON array `gh pr list` prints.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn pr_of_branch(&self, directory: &Path, branch: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.current_dir(directory).args([
            "pr",
            "list",
            "--head",
            branch,
            "--state",
            "all",
            "--limit",
            "1",
            "--json",
            "url,state,headRefOid,statusCheckRollup,isDraft,mergeable,reviewDecision,baseRefName,closingIssuesReferences",
        ]);
        run(&mut command)
    }

    /// The merged pull requests from `branch` into `base`, as the JSON array `gh pr list` prints.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn pr_merged(&self, directory: &Path, branch: &str, base: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.current_dir(directory).args([
            "pr",
            "list",
            "--head",
            branch,
            "--base",
            base,
            "--state",
            "merged",
            "--limit",
            "100",
            "--json",
            "headRefOid",
        ]);
        run(&mut command)
    }

    /// How many commits `sha` has that `base` lacks, as `gh api` prints it.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn commits_ahead(
        &self,
        directory: &Path,
        base: &str,
        sha: &str,
    ) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .arg("api")
            .arg(format!("repos/{{owner}}/{{repo}}/compare/{base}...{sha}"))
            .args(["-q", ".ahead_by"]);
        run(&mut command)
    }

    /// The merge methods the repository allows, as the JSON object `gh repo view` prints.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn merge_settings(&self, directory: &Path) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.current_dir(directory).args([
            "repo",
            "view",
            "--json",
            "mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed",
        ]);
        run(&mut command)
    }

    /// Merges the pull request at `url` by `method` (`merge`, `squash` or `rebase`), only while
    /// its head is `head`. Never passes `--admin`.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn pr_merge(
        &self,
        directory: &Path,
        url: &str,
        method: &str,
        head: &str,
    ) -> Result<(), GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .args(["pr", "merge", url])
            .arg(format!("--{method}"))
            .args(["--match-head-commit", head]);
        run(&mut command).map(drop)
    }

    /// The state of an issue, `OPEN` or `CLOSED`.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn issue_state(&self, directory: &Path, issue: u64) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .args(["issue", "view"])
            .arg(issue.to_string())
            .args(["--json", "state", "-q", ".state"]);
        run(&mut command).map(|printed| printed.trim().to_owned())
    }

    /// Opens a pull request from `head` into `base` for the repository in `directory`.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn pr_open(
        &self,
        directory: &Path,
        base: &str,
        head: &str,
        title: &str,
        body: &str,
    ) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.current_dir(directory).args([
            "pr", "create", "--base", base, "--head", head, "--title", title, "--body", body,
        ]);
        run(&mut command).map(|printed| printed.trim().to_owned())
    }

    /// Sets the body, and the title when given, of the pull request of `branch`.
    ///
    /// # Errors
    ///
    /// As [`GhRunner::pr_url`].
    pub fn pr_rewrite(
        &self,
        directory: &Path,
        branch: &str,
        title: Option<&str>,
        body: &str,
    ) -> Result<(), GhError> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(directory)
            .args(["pr", "edit", branch, "--body", body]);
        if let Some(title) = title {
            command.args(["--title", title]);
        }
        run(&mut command).map(drop)
    }

    /// Runs a REST API DELETE request against GitHub.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::Missing`] when the program is not installed, and
    /// [`GhError::Failed`] when it fails or exits with an error.
    pub fn rest_delete(&self, endpoint: &str) -> Result<String, GhError> {
        let mut command = Command::new(&self.program);
        command.args(["api", "-X", "DELETE", endpoint]);
        run(&mut command)
    }
}

fn run(command: &mut Command) -> Result<String, GhError> {
    let output = command.output().map_err(|error| match error.kind() {
        ErrorKind::NotFound => GhError::Missing,
        _ => GhError::Failed {
            reason: error.to_string(),
        },
    })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(failure(&output.stderr, &output.status.to_string()))
}

fn run_with_input(command: &mut Command, input: &str) -> Result<String, GhError> {
    use std::io::Write;
    use std::process::Stdio;

    command.stdin(Stdio::piped());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());

    let mut child = command.spawn().map_err(|error| match error.kind() {
        ErrorKind::NotFound => GhError::Missing,
        _ => GhError::Failed {
            reason: error.to_string(),
        },
    })?;

    if let Some(mut stdin) = child.stdin.take()
        && let Err(write_err) = stdin.write_all(input.as_bytes())
    {
        drop(stdin);
        if let Ok(output) = child.wait_with_output() {
            let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if !said.is_empty() {
                return Err(GhError::Failed { reason: said });
            }
        }
        return Err(GhError::Failed {
            reason: format!("failed to write payload to standard input: {write_err}"),
        });
    }

    let output = child.wait_with_output().map_err(|error| GhError::Failed {
        reason: error.to_string(),
    })?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(failure(&output.stderr, &output.status.to_string()))
}

fn failure(stderr: &[u8], status: &str) -> GhError {
    let said = String::from_utf8_lossy(stderr).trim().to_owned();
    if said.is_empty() {
        return GhError::Failed {
            reason: status.to_owned(),
        };
    }
    GhError::Failed { reason: said }
}
