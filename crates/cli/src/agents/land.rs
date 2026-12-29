//! Running `pr`, `cleanup`, `overlap` and `finish`: getting a task's work merged and its
//! leftovers removed.

use std::io::Write;

use tools_core::application::agents::{
    CleanupRequest, Failure, FinishError, FinishRequest, Gate, SendError, check,
    cleanup as clean_up, finish as finish_task, merge, overlap as find_overlaps,
};
use tools_core::domain::agents::Run;

use super::cli::{Cleanup, Finish, Pr};
use super::{Ports, code_of, report, waits};
use crate::Exit;

pub fn pr(verb: &Pr, json: bool, ports: &Ports<'_>, out: &mut dyn Write) -> Result<Exit, Exit> {
    let run = load(ports)?;
    let gate = Gate {
        task: verb.task,
        sha: verb.sha.clone(),
        allow_no_checks: verb.allow_no_checks,
        wait: verb.wait,
        poll: ports.poll,
    };
    if verb.merge {
        let merged = merge(ports.forge, &run, &gate).map_err(exit)?;
        if json {
            report::write(out, &report::merged(verb.task, &merged))?;
        }
        let code = u8::from(!merged.still_open.is_empty());
        return Ok(Exit::new(report::merged_text(&merged), code));
    }
    let verdict = check(ports.forge, &run, &gate).map_err(exit)?;
    if json {
        report::write(out, &report::checked(verb.task, &verdict))?;
    }
    let code = u8::from(!verdict.refusals.is_empty());
    Ok(Exit::new(report::checked_text(&verdict), code))
}

pub fn cleanup(
    verb: &Cleanup,
    json: bool,
    ports: &Ports<'_>,
    out: &mut dyn Write,
) -> Result<Exit, Exit> {
    let request = CleanupRequest {
        task: verb.task,
        unused: verb.unused,
        keep_branches: verb.keep_branches,
        cwd: ports.cwd.clone(),
        temp: ports.temp.clone(),
    };
    let done =
        clean_up(ports.herdr, ports.git, ports.forge, ports.store, &request).map_err(exit)?;
    if json {
        report::write(out, &report::cleaned(verb.task, &done))?;
    }
    let code = u8::from(done.unproven);
    Ok(Exit::new(report::cleaned_text(verb.task, &done), code))
}

pub fn overlap(json: bool, ports: &Ports<'_>, out: &mut dyn Write) -> Result<Exit, Exit> {
    let run = load(ports)?;
    let found = find_overlaps(ports.git, ports.forge, &run).map_err(exit)?;
    if json {
        report::write(out, &report::overlaps(&found))?;
    }
    Ok(Exit::new(report::overlaps_text(&found), 0))
}

pub fn finish(
    verb: &Finish,
    json: bool,
    ports: &Ports<'_>,
    out: &mut dyn Write,
) -> Result<Exit, Exit> {
    let body = verb
        .body_file
        .as_ref()
        .map(|path| {
            std::fs::read_to_string(path)
                .map_err(|error| Exit::failed(format!("body {}: {error}", path.display())))
        })
        .transpose()?;
    let request = FinishRequest {
        task: verb.task,
        title: verb.title.clone(),
        body,
        checks: verb.checks.clone(),
        to: verb.to.clone(),
        worktree: ports.cwd.display().to_string(),
    };
    let finished = finish_task(
        ports.herdr,
        ports.store,
        ports.forge,
        ports.git,
        &request,
        waits(verb.timeout),
    )
    .map_err(|error| match &error {
        FinishError::Verb(failure) => Exit::new(error.to_string(), code_of_failure(failure)),
        FinishError::Missing(_) | FinishError::Message(_) => Exit::new(error.to_string(), 1),
        FinishError::Delivery {
            error: SendError::Delivery(delivery),
            ..
        } => Exit::new(error.to_string(), code_of(delivery)),
        FinishError::Delivery { .. } => Exit::failed(&error),
    })?;
    if json {
        report::write(out, &report::finished(verb.task, &finished))?;
    }
    Ok(Exit::new(report::finished_text(&finished), 0))
}

fn load(ports: &Ports<'_>) -> Result<Run, Exit> {
    ports.store.load().map_err(Exit::failed)?.ok_or_else(|| {
        Exit::failed(format!(
            "no run is recorded in {}",
            ports.state_path.display()
        ))
    })
}

const fn code_of_failure(failure: &Failure) -> u8 {
    match failure {
        Failure::Refused(_) => 1,
        _ => 2,
    }
}

fn exit(failure: Failure) -> Exit {
    Exit::new(failure.to_string(), code_of_failure(&failure))
}
