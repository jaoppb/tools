//! The command line of `tools agents`, parsed with clap. The flags of `report`, `go` and `hold`
//! come from the fields of their tags; clap does not require them, so that a missing one is
//! named and refused (exit 1) instead of being a usage error.

use std::path::PathBuf;
use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use tools_core::domain::agents::{Kind, Message, Refusal};

use crate::cli::UsageError;

const REPORT: &str = "report";
const GO: &str = "go";
const HOLD: &str = "hold";
const STATUS: &str = "status";
const SPAWN: &str = "spawn";

/// The reports a worker sends, by the word typed after `report`.
const REPORTS: [(&str, Kind); 5] = [
    ("done", Kind::Done),
    ("done-read", Kind::DoneRead),
    ("question", Kind::Question),
    ("tree", Kind::Tree),
    ("blocked", Kind::Blocked),
];

/// A verb of `tools agents` with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    /// The state file, when not the repository's.
    pub state: Option<PathBuf>,
    /// Whether to print JSON to standard output.
    pub json: bool,
    /// What to do.
    pub verb: Verb,
}

/// The verbs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    /// `report`, `go` and `hold`.
    Send(Send),
    /// `status`.
    Status,
    /// `spawn`.
    Spawn(Box<Spawn>),
}

/// A message to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Send {
    /// The message, or why it cannot be built.
    pub message: Result<Message, Refusal>,
    /// The agent or pane, when not the one the run records.
    pub to: Option<String>,
    /// How long a blocked target is waited on.
    pub timeout: Option<Duration>,
}

/// What `spawn` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spawn {
    /// The task number.
    pub task: u64,
    /// The branch prefix.
    pub branch_type: String,
    /// The branch to start from.
    pub base: String,
    /// The agent kind.
    pub kind: String,
    /// The agent name.
    pub name: String,
    /// The brief file, as typed.
    pub brief: PathBuf,
    /// The issues of the batch.
    pub issues: Vec<u64>,
    /// Tasks that must merge first.
    pub blocked_by: Vec<u64>,
    /// The pull request policy.
    pub pr_policy: Option<String>,
    /// The agent's start arguments.
    pub args: Vec<String>,
    /// Whether the trust prompt may be confirmed.
    pub confirm_trust: bool,
    /// How long a blocked agent is waited on before the brief.
    pub timeout: Option<Duration>,
}

/// The `agents` noun with its verbs.
#[must_use]
pub fn command() -> Command {
    let report = REPORTS.iter().fold(
        Command::new(REPORT)
            .about("Worker: send a tagged report to the coordinator")
            .subcommand_required(true)
            .arg_required_else_help(true),
        |report, (word, kind)| {
            report.subcommand(
                message_command(word, *kind)
                    .alias(kind.tag())
                    .about(format!("Send [{} <task>]", kind.tag())),
            )
        },
    );
    Command::new("agents")
        .about("Coordinate agents in Herdr: tagged messages, run state and spawning")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(report)
        .subcommand(message_command(GO, Kind::Go).about("Coordinator: send [GO <task>]"))
        .subcommand(message_command(HOLD, Kind::Hold).about("Coordinator: send [HOLD <task>]"))
        .subcommand(
            Command::new(STATUS)
                .about("Show the run from the state file, Herdr and GitHub")
                .arg(state_arg())
                .arg(json_arg()),
        )
        .subcommand(spawn_command())
}

fn message_command(name: &'static str, kind: Kind) -> Command {
    let command = Command::new(name)
        .arg(task_arg())
        .arg(state_arg())
        .arg(json_arg())
        .arg(timeout_arg())
        .arg(
            Arg::new("to")
                .long("to")
                .value_name("AGENT|PANE")
                .help("Send here instead of the target the run records"),
        );
    kind.fields().iter().fold(command, |command, field| {
        let arg = Arg::new(field.flag)
            .long(field.flag)
            .value_name("TEXT")
            .action(ArgAction::Append)
            .help(format!("Required: {}", field.help));
        command.arg(arg)
    })
}

fn spawn_command() -> Command {
    Command::new(SPAWN)
        .about("Create a worktree, start an agent in it and send it the brief")
        .arg(task_arg())
        .arg(
            Arg::new("type")
                .long("type")
                .required(true)
                .value_parser(branch_type)
                .help("Branch prefix: the branch is <type>/<task>"),
        )
        .arg(
            Arg::new("kind")
                .long("kind")
                .required(true)
                .help("Herdr agent kind"),
        )
        .arg(
            Arg::new("brief")
                .long("brief")
                .required(true)
                .value_name("FILE")
                .value_parser(value_parser!(PathBuf))
                .help("Brief the agent is told to read"),
        )
        .arg(
            Arg::new("name")
                .long("name")
                .value_parser(agent_name)
                .help("Agent name [default: w<task>]"),
        )
        .arg(
            Arg::new("base")
                .long("base")
                .default_value("main")
                .help("Branch to start from"),
        )
        .arg(
            Arg::new("issue")
                .long("issue")
                .value_parser(value_parser!(u64))
                .action(ArgAction::Append)
                .help("Issue of the batch [default: the task]"),
        )
        .arg(
            Arg::new("blocked-by")
                .long("blocked-by")
                .value_name("TASK")
                .value_parser(value_parser!(u64))
                .action(ArgAction::Append)
                .help("Task that must merge first"),
        )
        .arg(
            Arg::new("pr-policy")
                .long("pr-policy")
                .help("Pull request policy of the run"),
        )
        .arg(
            Arg::new("no-confirm-trust")
                .long("no-confirm-trust")
                .action(ArgAction::SetTrue)
                .help("Never confirm the workspace trust prompt"),
        )
        .arg(state_arg())
        .arg(json_arg())
        .arg(timeout_arg())
        .arg(
            Arg::new("args")
                .last(true)
                .num_args(0..)
                .value_name("AGENT_ARG")
                .help("Arguments the agent is started with"),
        )
}

fn task_arg() -> Arg {
    Arg::new("task")
        .required(true)
        .value_parser(value_parser!(u64))
        .help("Task number (the lowest issue of a batch)")
}

fn state_arg() -> Arg {
    Arg::new("state")
        .long("state")
        .value_name("FILE")
        .value_parser(value_parser!(PathBuf))
        .help("State file [default: <git-common-dir>/tools-agents/state.json]")
}

fn json_arg() -> Arg {
    Arg::new("json")
        .long("json")
        .action(ArgAction::SetTrue)
        .help("Print JSON to standard output")
}

fn timeout_arg() -> Arg {
    Arg::new("timeout")
        .long("timeout")
        .value_name("SECONDS")
        .value_parser(value_parser!(u64))
        .help("How long a blocked target is waited on [default: 360]")
}

fn agent_name(name: &str) -> Result<String, String> {
    let lower = |c: char| c.is_ascii_lowercase();
    let rest = |c: char| lower(c) || c.is_ascii_digit() || c == '_' || c == '-';
    if name.starts_with(lower) && name.chars().all(rest) && name.len() <= 32 {
        return Ok(name.to_owned());
    }
    Err("must match [a-z][a-z0-9_-]{0,31}".to_owned())
}

fn branch_type(prefix: &str) -> Result<String, String> {
    if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_lowercase()) {
        return Ok(prefix.to_owned());
    }
    Err("must be lowercase letters, such as feat or fix".to_owned())
}

/// Reads the verb of `group`.
///
/// # Errors
///
/// A [`UsageError`] for a missing verb or task.
pub fn parse(group: &ArgMatches) -> Result<Arguments, UsageError> {
    match group.subcommand() {
        Some((REPORT, report)) => {
            let found = report.subcommand().and_then(|(word, matches)| {
                let kind = REPORTS.iter().find(|(name, _)| *name == word)?.1;
                Some((kind, matches))
            });
            let (kind, matches) = found.ok_or_else(|| usage("a report tag is required"))?;
            sending(kind, matches)
        }
        Some((GO, matches)) => sending(Kind::Go, matches),
        Some((HOLD, matches)) => sending(Kind::Hold, matches),
        Some((STATUS, matches)) => Ok(arguments(matches, Verb::Status)),
        Some((SPAWN, matches)) => {
            let spawn = spawn_of(matches)?;
            Ok(arguments(matches, Verb::Spawn(Box::new(spawn))))
        }
        _ => Err(usage(
            "a verb is required: `tools agents report|go|hold|status|spawn`",
        )),
    }
}

fn arguments(matches: &ArgMatches, verb: Verb) -> Arguments {
    Arguments {
        state: matches.get_one::<PathBuf>("state").cloned(),
        json: matches.get_flag("json"),
        verb,
    }
}

fn sending(kind: Kind, matches: &ArgMatches) -> Result<Arguments, UsageError> {
    let task = task_of(matches)?;
    let message = Message::compose(kind, task, |field| {
        let given: Vec<&String> = matches.get_many::<String>(field.flag)?.collect();
        match given.as_slice() {
            [one] => Some((*one).clone()),
            many => Some(
                many.iter()
                    .enumerate()
                    .map(|(index, text)| format!("({}) {text}", index + 1))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        }
    });
    let send = Send {
        message,
        to: matches.get_one::<String>("to").cloned(),
        timeout: timeout_of(matches),
    };
    Ok(arguments(matches, Verb::Send(send)))
}

fn spawn_of(matches: &ArgMatches) -> Result<Spawn, UsageError> {
    let task = task_of(matches)?;
    let text = |name: &str| matches.get_one::<String>(name).cloned();
    let required = |name: &str| text(name).ok_or_else(|| usage("a required option is missing"));
    let numbers = |name: &str| -> Vec<u64> {
        matches
            .get_many::<u64>(name)
            .map(|found| found.copied().collect())
            .unwrap_or_default()
    };
    let mut issues = numbers("issue");
    if issues.is_empty() {
        issues.push(task);
    }
    Ok(Spawn {
        task,
        branch_type: required("type")?,
        base: required("base")?,
        kind: required("kind")?,
        name: text("name").unwrap_or_else(|| format!("w{task}")),
        brief: matches
            .get_one::<PathBuf>("brief")
            .cloned()
            .ok_or_else(|| usage("--brief is required"))?,
        issues,
        blocked_by: numbers("blocked-by"),
        pr_policy: text("pr-policy"),
        args: matches
            .get_many::<String>("args")
            .map(|found| found.cloned().collect())
            .unwrap_or_default(),
        confirm_trust: !matches.get_flag("no-confirm-trust"),
        timeout: timeout_of(matches),
    })
}

fn task_of(matches: &ArgMatches) -> Result<u64, UsageError> {
    matches
        .get_one::<u64>("task")
        .copied()
        .ok_or_else(|| usage("a task number is required"))
}

fn timeout_of(matches: &ArgMatches) -> Option<Duration> {
    matches
        .get_one::<u64>("timeout")
        .map(|seconds| Duration::from_secs(*seconds))
}

fn usage(message: &str) -> UsageError {
    UsageError::from(
        crate::cli::command().error(clap::error::ErrorKind::MissingRequiredArgument, message),
    )
}
