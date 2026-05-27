//! The `ck --interactive` REPL: boot the floor, spawn actors, observe the stream.
//!
//! The interactive loop is a thin wrapper over [`parse_command`] / [`run_command`],
//! which are pure and unit-tested. Order 1 spawns a built-in trivial behavior;
//! resolving `<Name>` to a declared actor (and running its real behavior over the
//! lowered HIR) is the next increment.

use std::io::{self, Write};
use std::process::ExitCode;

use ck_rt::{DespawnReason, MetaEvent, Runtime, RuntimeState};

const BANNER: &str = "\
ck interactive — the runtime floor is live (root supervisor #0).
commands: spawn <Name> · stream · state · help · quit";

const HELP: &str = "\
commands:
  spawn <Name>   spawn an actor under the root and run it to completion
  stream         print every meta event recorded so far
  state          print the live actors and arena high-water
  help           print this help
  quit | exit    leave";

/// Boot the floor and run the read-eval-print loop over stdin/stdout.
pub fn run_interactive() -> ExitCode {
    let mut runtime = Runtime::boot();
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut line = String::new();

    if writeln!(stdout, "{BANNER}").is_err() {
        return ExitCode::FAILURE;
    }
    loop {
        if write!(stdout, "ck> ")
            .and_then(|()| stdout.flush())
            .is_err()
        {
            return ExitCode::FAILURE;
        }
        line.clear();
        match stdin.read_line(&mut line) {
            Ok(0) => break, // EOF (Ctrl-D)
            Ok(_) => {}
            Err(_) => return ExitCode::FAILURE,
        }
        let command = parse_command(line.trim());
        if matches!(command, Command::Quit) {
            break;
        }
        let output = run_command(&mut runtime, &command);
        if !output.is_empty() && writeln!(stdout, "{output}").is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Spawn(String),
    Stream,
    State,
    Help,
    Empty,
    Quit,
    Unknown(String),
}

fn parse_command(line: &str) -> Command {
    let mut parts = line.split_whitespace();
    match parts.next() {
        None => Command::Empty,
        Some("spawn") => parts.next().map_or_else(
            || Command::Unknown("spawn needs an actor name".to_owned()),
            |name| Command::Spawn(name.to_owned()),
        ),
        Some("stream") => Command::Stream,
        Some("state") => Command::State,
        Some("help") => Command::Help,
        Some("quit" | "exit") => Command::Quit,
        Some(_) => Command::Unknown(line.to_owned()),
    }
}

fn run_command(runtime: &mut Runtime, command: &Command) -> String {
    match command {
        Command::Spawn(name) => spawn_actor(runtime, name),
        Command::Stream => format_events(runtime.meta().events()),
        Command::State => format_state(runtime.state()),
        Command::Help => HELP.to_owned(),
        Command::Empty | Command::Quit => String::new(),
        Command::Unknown(what) => format!("? {what} (try `help`)"),
    }
}

fn spawn_actor(runtime: &mut Runtime, name: &str) -> String {
    let before = runtime.meta().events().len();
    // Order 1: a built-in trivial behavior, run to completion. Resolving `<Name>`
    // to a declared actor and running its real behavior is the next increment.
    let id = runtime.spawn(name, Box::new(|_ctx| {}));
    let new_events = format_events(&runtime.meta().events()[before..]);
    format!("spawned `{name}` as #{}\n{new_events}", id.0)
}

fn format_events(events: &[MetaEvent]) -> String {
    events
        .iter()
        .map(format_event)
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_event(event: &MetaEvent) -> String {
    match event {
        MetaEvent::ActorSpawned {
            actor,
            kind,
            parent,
        } => {
            let parent = parent.map_or_else(|| "root".to_owned(), |p| format!("#{}", p.0));
            format!("  ActorSpawned    #{} `{kind}` (parent {parent})", actor.0)
        }
        MetaEvent::ActorDespawned { actor, reason } => {
            format!("  ActorDespawned  #{} {}", actor.0, reason_label(*reason))
        }
        MetaEvent::MessageSent {
            from,
            to,
            type_name,
        } => format!("  MessageSent     #{} -> #{} `{type_name}`", from.0, to.0),
        MetaEvent::MessageReceived { by, type_name } => {
            format!("  MessageReceived #{} `{type_name}`", by.0)
        }
    }
}

fn reason_label(reason: DespawnReason) -> &'static str {
    match reason {
        DespawnReason::Normal => "Normal",
        DespawnReason::Stopped => "Stopped",
        DespawnReason::Crashed => "Crashed",
        DespawnReason::SupervisorKilled => "SupervisorKilled",
        DespawnReason::ProgramExit => "ProgramExit",
    }
}

fn format_state(state: &RuntimeState) -> String {
    format!(
        "live actors: {} · arena high-water: {}",
        state.live_count(),
        state.arena_high_water()
    )
}

#[cfg(test)]
mod tests {
    use super::{Command, parse_command, run_command};
    use ck_rt::Runtime;

    #[test]
    fn parses_each_command() {
        assert_eq!(
            parse_command("spawn Greeter"),
            Command::Spawn("Greeter".to_owned())
        );
        assert_eq!(parse_command(""), Command::Empty);
        assert_eq!(parse_command("   "), Command::Empty);
        assert_eq!(parse_command("quit"), Command::Quit);
        assert_eq!(parse_command("exit"), Command::Quit);
        assert_eq!(parse_command("stream"), Command::Stream);
        assert_eq!(parse_command("state"), Command::State);
        assert_eq!(parse_command("help"), Command::Help);
        assert!(matches!(parse_command("spawn"), Command::Unknown(_)));
        assert!(matches!(parse_command("frobnicate"), Command::Unknown(_)));
    }

    #[test]
    fn spawn_command_runs_an_actor_and_reports_its_lifecycle() {
        let mut runtime = Runtime::boot();
        let out = run_command(&mut runtime, &Command::Spawn("Greeter".to_owned()));

        assert!(out.contains("spawned `Greeter` as #1"), "got: {out}");
        assert!(out.contains("ActorSpawned"), "got: {out}");
        assert!(out.contains("ActorDespawned"), "got: {out}");
        // Ran to completion and was reclaimed; only the root supervisor remains.
        assert_eq!(runtime.state().live_count(), 1);
    }

    #[test]
    fn state_command_reports_live_actors() {
        let mut runtime = Runtime::boot();
        let out = run_command(&mut runtime, &Command::State);
        assert!(out.contains("live actors: 1"), "got: {out}");
    }

    #[test]
    fn unknown_command_is_reported_not_fatal() {
        let mut runtime = Runtime::boot();
        let out = run_command(&mut runtime, &Command::Unknown("wat".to_owned()));
        assert!(out.contains("wat"), "got: {out}");
    }
}
