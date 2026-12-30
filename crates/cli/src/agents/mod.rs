//! `tools agents`: coordinate agents running in Herdr. Workers `report`, the coordinator sends
//! `go` and `hold`, `spawn` starts a worker and `status` shows the run. A worker ends with
//! `finish`; the coordinator goes on with `pr check`, `pr merge` and `cleanup`, and `overlap`
//! shows the files two running tasks both change.
//!
//! No verb types into a pane that has a dialog open: `report`, `go` and `hold` never press a
//! key, and `spawn` presses one Enter only on a recognised trust prompt for the worktree it
//! just created.
//!
//! Exit codes: 0 ok, 1 refused (the verb will not do it, something was not confirmed, or
//! `cleanup` kept something it could not prove), 2 could not run.

pub mod cli;
mod land;
mod report;

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use tools_core::adapters::agents::{GhForge, GitRepository, StateFile};
use tools_core::adapters::git::Git;
use tools_core::adapters::github::runner::GhRunner;
use tools_core::adapters::herdr::HerdrCli;
use tools_core::application::agents::{
    DeliveryError, ForgePort, GitPort, HerdrPort, SendError, SpawnError, SpawnRequest, StatePort,
    Waits, send, spawn, status,
};

use crate::Exit;
use cli::{Arguments, Send, Spawn, Verb};

/// Where a run's state is kept, under the repository's common git directory.
const STATE_FILE: &str = "tools-agents/state.json";

/// How long the new pane's shell is given between tries to start the agent.
const SHELL_PAUSE: Duration = Duration::from_secs(5);

/// How long to pause between two looks at a pull request.
const POLL: Duration = Duration::from_secs(10);

/// What the verbs reach the outside through.
pub struct Ports<'a> {
    /// The Herdr session.
    pub herdr: &'a dyn HerdrPort,
    /// The run state.
    pub store: &'a dyn StatePort,
    /// The code host.
    pub forge: &'a dyn ForgePort,
    /// The repository.
    pub git: &'a dyn GitPort,
    /// The pane this process runs in.
    pub pane: Option<String>,
    /// Where the state is, to name it in messages.
    pub state_path: PathBuf,
    /// How long to pause while a new shell loads.
    pub shell_pause: Duration,
    /// How long to pause between two looks at a pull request.
    pub poll: Duration,
    /// The directory this process runs in.
    pub cwd: PathBuf,
    /// The system's temporary directory.
    pub temp: PathBuf,
}

/// Runs a `tools agents` verb against Herdr, `gh` and the repository of the current directory.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 when refused and 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    let directory = std::env::current_dir().map_err(Exit::failed)?;
    let path = match &arguments.state {
        Some(path) => path.clone(),
        None => Git::new(&directory)
            .common_dir()
            .map_err(Exit::failed)?
            .join(STATE_FILE),
    };
    let herdr = HerdrCli::new("herdr", &directory);
    let forge = GhForge::new(GhRunner::default(), &directory);
    let store = StateFile::new(path.clone());
    let git = GitRepository::new(&directory);
    let ports = Ports {
        herdr: &herdr,
        store: &store,
        forge: &forge,
        git: &git,
        pane: std::env::var("HERDR_PANE_ID").ok(),
        state_path: path,
        shell_pause: SHELL_PAUSE,
        poll: POLL,
        cwd: directory.clone(),
        temp: std::env::temp_dir(),
    };
    run_with(arguments, &ports, &mut std::io::stdout().lock())
}

/// Runs a verb through `ports`, writing JSON output to `out`.
///
/// # Errors
///
/// As [`run`].
pub fn run_with(
    arguments: &Arguments,
    ports: &Ports<'_>,
    out: &mut dyn Write,
) -> Result<Exit, Exit> {
    match &arguments.verb {
        Verb::Send(verb) => run_send(verb, arguments.json, ports, out),
        Verb::Status => run_status(arguments.json, ports, out),
        Verb::Spawn(verb) => run_spawn(verb, arguments.json, ports, out),
        Verb::Pr(verb) => land::pr(verb, arguments.json, ports, out),
        Verb::Cleanup(verb) => land::cleanup(verb, arguments.json, ports, out),
        Verb::Overlap => land::overlap(arguments.json, ports, out),
        Verb::Finish(verb) => land::finish(verb, arguments.json, ports, out),
    }
}

fn waits(blocked: Option<Duration>) -> Waits {
    let default = Waits::default();
    Waits {
        blocked: blocked.unwrap_or(default.blocked),
        ..default
    }
}

fn run_send(verb: &Send, json: bool, ports: &Ports<'_>, out: &mut dyn Write) -> Result<Exit, Exit> {
    let message = verb
        .message
        .as_ref()
        .map_err(|refusal| Exit::new(refusal.to_string(), 1))?;
    let sent = send(
        ports.herdr,
        ports.store,
        message,
        verb.to.as_deref(),
        waits(verb.timeout),
    )
    .map_err(|error| match &error {
        SendError::Delivery(delivery) => Exit::new(error.to_string(), code_of(delivery)),
        SendError::NoTarget(_) | SendError::State(_) => Exit::failed(&error),
    })?;
    if json {
        report::write(out, &report::sent(&sent))?;
    }
    Ok(Exit::new(report::sent_text(&sent), 0))
}

fn run_status(json: bool, ports: &Ports<'_>, out: &mut dyn Write) -> Result<Exit, Exit> {
    let Some(run) = ports.store.load().map_err(Exit::failed)? else {
        if json {
            report::write(out, &serde_json::Value::Null)?;
        }
        let path = ports.state_path.display();
        return Ok(Exit::new(format!("no run is recorded in {path}"), 0));
    };
    let found = status(ports.herdr, ports.forge, &run).map_err(Exit::failed)?;
    if json {
        report::write(out, &report::status(&run, &found))?;
    }
    Ok(Exit::new(report::status_text(&run, &found), 0))
}

fn run_spawn(
    verb: &Spawn,
    json: bool,
    ports: &Ports<'_>,
    out: &mut dyn Write,
) -> Result<Exit, Exit> {
    let coordinator = ports
        .pane
        .clone()
        .ok_or_else(|| Exit::failed("run spawn inside a Herdr pane (HERDR_PANE_ID is not set)"))?;
    let brief = std::fs::canonicalize(&verb.brief)
        .map_err(|error| Exit::failed(format!("brief {}: {error}", verb.brief.display())))?;
    let request = SpawnRequest {
        task: verb.task,
        branch_type: verb.branch_type.clone(),
        base: verb.base.clone(),
        kind: verb.kind.clone(),
        name: verb.name.clone(),
        brief: brief.display().to_string(),
        issues: verb.issues.clone(),
        blocked_by: verb.blocked_by.clone(),
        pr_policy: verb.pr_policy.clone(),
        coordinator,
        args: verb.args.clone(),
        scratch: verb.scratch.as_ref().map(|path| path.display().to_string()),
        temp: ports.temp.clone(),
        confirm_trust: verb.confirm_trust,
        shell_pause: ports.shell_pause,
    };
    let spawned = spawn(ports.herdr, ports.store, &request, waits(verb.timeout)).map_err(
        |error| match &error {
            SpawnError::Scratch { .. } => Exit::new(error.to_string(), 1),
            SpawnError::Exists(_) => Exit::new(
                format!(
                    "{error}; to spawn it again, remove its worktree and its entry in {}",
                    ports.state_path.display()
                ),
                1,
            ),
            SpawnError::Waiting { .. } => Exit::new(error.to_string(), 1),
            SpawnError::Delivery(delivery) => Exit::new(error.to_string(), code_of(delivery)),
            SpawnError::State(_) | SpawnError::Herdr(_) => Exit::failed(&error),
        },
    )?;
    if json {
        report::write(out, &report::spawned(&request, &spawned))?;
    }
    Ok(Exit::new(report::spawned_text(&request, &spawned), 0))
}

const fn code_of(error: &DeliveryError) -> u8 {
    match error {
        DeliveryError::Blocked { .. } | DeliveryError::Unconfirmed { .. } => 1,
        DeliveryError::Herdr(_) => 2,
    }
}
