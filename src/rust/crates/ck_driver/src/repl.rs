//! The `ck --interactive` REPL: boot the floor, spawn actors, observe the stream.
//!
//! The interactive loop is a thin wrapper over [`parse_command`] / [`run_command`],
//! which are pure and unit-tested. With a loaded module, `spawn <Name>` resolves
//! against its actor decls (slice N8) — unknown names and non-actor kinds are
//! reported, only `actor` decls actually run; without one, every `spawn` reports
//! "no module loaded". The behavior body itself stays trivial at order 1
//! (`docs/impl/runtime/substrate-and-supervisor.md`); evaluating real bodies is
//! order 2.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use ck_rt::{AssertKind, DespawnReason, MetaEvent, Runtime, RuntimeState};

use crate::app::{ActorLookup, lookup_actor, run_test_fn, TestLookup};
use crate::load::{LoadedProgram, load_program};

const BANNER: &str = "\
ck interactive — the runtime floor is live (root supervisor #0).
commands: spawn <Name> · run <test> · stream · state · help · quit";

const HELP: &str = "\
commands:
  spawn <Name>   spawn an actor under the root and run it to completion
  run <test>     spawn an actor that evaluates a top-level `test fn` body
  stream         print every meta event recorded so far
  state          print the live actors and arena high-water
  help           print this help
  quit | exit    leave";

/// Boot the floor and run the read-eval-print loop over stdin/stdout. If
/// `program` is given, load it before entering the loop; a load failure aborts
/// before the REPL starts.
pub(crate) fn run_interactive(program: Option<&Path>) -> ExitCode {
    let mut state = ReplState {
        runtime: Runtime::boot(),
        program: None,
    };
    if let Some(path) = program {
        match load_program(path) {
            Ok(loaded) => {
                println!(
                    "loaded module `{}` from {}",
                    loaded.module_name, loaded.path
                );
                state.program = Some(loaded);
            }
            Err(report) => {
                eprint!("{report}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        println!("(no module loaded — `spawn <Name>` will report it)");
    }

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
        let output = run_command(&mut state, &command);
        if !output.is_empty() && writeln!(stdout, "{output}").is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// The REPL's owned state: the live runtime and (optionally) a loaded module
/// to resolve `spawn <Name>` against.
pub(crate) struct ReplState {
    pub(crate) runtime: Runtime,
    pub(crate) program: Option<LoadedProgram>,
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Spawn(String),
    Run(String),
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
        Some("run") => parts.next().map_or_else(
            || Command::Unknown("run needs a test name".to_owned()),
            |name| Command::Run(name.to_owned()),
        ),
        Some("stream") => Command::Stream,
        Some("state") => Command::State,
        Some("help") => Command::Help,
        Some("quit" | "exit") => Command::Quit,
        Some(_) => Command::Unknown(line.to_owned()),
    }
}

fn run_command(state: &mut ReplState, command: &Command) -> String {
    match command {
        Command::Spawn(name) => spawn_actor(state, name),
        Command::Run(name) => run_test(state, name),
        Command::Stream => format_events(state.runtime.meta().events()),
        Command::State => format_state(state.runtime.state()),
        Command::Help => HELP.to_owned(),
        Command::Empty | Command::Quit => String::new(),
        Command::Unknown(what) => format!("? {what} (try `help`)"),
    }
}

/// Spawn an actor that evaluates the top-level `test fn` named `name`. The
/// resolver / lower / evaluate pipeline runs end to end, emitting
/// `TestStarted`, every `AssertEvaluated`, and `TestPassed` / `TestFailed`
/// onto the floor's meta stream. The result is then formatted for the REPL.
fn run_test(state: &mut ReplState, name: &str) -> String {
    let Some(program) = state.program.as_mut() else {
        return format!("error: no module loaded — cannot resolve `{name}`");
    };
    match run_test_fn(program, name, &mut state.runtime) {
        TestLookup::Unknown => format!(
            "error: no test fn named `{name}` in module `{}`",
            program.module_name,
        ),
        TestLookup::NotATest(kind) => format!(
            "error: `{name}` is a {kind}, not a `test fn` (module `{}`)",
            program.module_name,
        ),
        TestLookup::Ran { actor, events } => {
            let new_events = format_events(&events);
            format!("ran `{name}` as #{}\n{new_events}", actor.0)
        }
    }
}

/// Resolve `name` against the loaded module's symbol table, then spawn — or
/// report exactly why we can't. The behavior is the order-1 trivial one;
/// running the actor's real body comes with the evaluator (order 2).
fn spawn_actor(state: &mut ReplState, name: &str) -> String {
    let Some(program) = state.program.as_mut() else {
        return format!("error: no module loaded — cannot resolve `{name}`");
    };
    match lookup_actor(program, name) {
        ActorLookup::Unknown => format!(
            "error: no actor named `{name}` in module `{}`",
            program.module_name,
        ),
        ActorLookup::WrongKind(kind) => format!(
            "error: `{name}` is a {kind}, not an actor (module `{}`)",
            program.module_name,
        ),
        ActorLookup::Actor => {
            let before = state.runtime.meta().events().len();
            let id = state.runtime.spawn(name, Box::new(|_ctx| {}));
            let new_events = format_events(&state.runtime.meta().events()[before..]);
            format!("spawned `{name}` as #{}\n{new_events}", id.0)
        }
    }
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
        MetaEvent::AssertEvaluated {
            actor,
            kind,
            predicate,
            passed,
            hint,
            ..
        } => {
            let verdict = if *passed { "PASS" } else { "FAIL" };
            let kind_label = match kind {
                AssertKind::Soft => "soft",
                AssertKind::Guard => "guard",
            };
            let hint = hint
                .as_deref()
                .map(|h| format!(" — {h}"))
                .unwrap_or_default();
            format!(
                "  AssertEvaluated #{} {verdict} {kind_label} `{predicate}`{hint}",
                actor.0
            )
        }
        MetaEvent::TestStarted { actor, test_name } => {
            format!("  TestStarted     #{} `{test_name}`", actor.0)
        }
        MetaEvent::TestPassed { actor, test_name } => {
            format!("  TestPassed      #{} `{test_name}`", actor.0)
        }
        MetaEvent::TestFailed {
            actor,
            test_name,
            failed,
        } => format!(
            "  TestFailed      #{} `{test_name}` ({} failed)",
            actor.0,
            failed.len()
        ),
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
    use super::{Command, ReplState, parse_command, run_command};
    use crate::load::{LoadedProgram, load_program};
    use ck_rt::Runtime;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Write `content` to a unique `.ck` file in the temp dir and run the real
    /// loader over it. Driving every lookup-path test through the real
    /// front-end (lex / parse / link / body resolution) is the whole point of
    /// having tightened `load_program` past `collect_module` — a hand-rolled
    /// fixture would skip the very passes those gates rely on.
    fn temp_program(content: &str) -> LoadedProgram {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path: PathBuf = std::env::temp_dir().join(format!(
            "ck-repl-{}-{}.ck",
            std::process::id(),
            n
        ));
        std::fs::write(&path, content).expect("write temp .ck");
        let program = load_program(&path).unwrap_or_else(|err| {
            panic!("temp program failed to load:\n{err}\nsource:\n{content}")
        });
        let _ = std::fs::remove_file(&path);
        program
    }

    fn state_with_program(program: LoadedProgram) -> ReplState {
        ReplState {
            runtime: Runtime::boot(),
            program: Some(program),
        }
    }

    fn empty_state() -> ReplState {
        ReplState {
            runtime: Runtime::boot(),
            program: None,
        }
    }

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
    fn spawn_without_a_loaded_module_reports_it() {
        let mut state = empty_state();
        let out = run_command(&mut state, &Command::Spawn("Greeter".to_owned()));
        assert!(out.contains("no module loaded"), "got: {out}");
        // Nothing was actually spawned — only the root supervisor lives.
        assert_eq!(state.runtime.state().live_count(), 1);
        // No spurious meta events.
        assert_eq!(state.runtime.meta().events().len(), 1);
    }

    #[test]
    fn spawn_resolves_a_known_actor_and_runs_its_lifecycle() {
        let program = temp_program(
            "mod Sample\n\nactor Greeter {\n  spawn() {}\n  test {}\n}\n",
        );
        let mut state = state_with_program(program);

        let out = run_command(&mut state, &Command::Spawn("Greeter".to_owned()));

        assert!(out.contains("spawned `Greeter` as #1"), "got: {out}");
        assert!(out.contains("ActorSpawned"), "got: {out}");
        assert!(out.contains("ActorDespawned"), "got: {out}");
        // Ran to completion and was reclaimed; only the root supervisor remains.
        assert_eq!(state.runtime.state().live_count(), 1);
    }

    #[test]
    fn spawn_unknown_name_reports_module_and_does_not_emit_events() {
        let program = temp_program(
            "mod Sample\n\nactor Greeter {\n  spawn() {}\n  test {}\n}\n",
        );
        let mut state = state_with_program(program);

        let out = run_command(&mut state, &Command::Spawn("Nope".to_owned()));

        assert!(out.contains("no actor named `Nope`"), "got: {out}");
        assert!(out.contains("module `Sample`"), "got: {out}");
        // No actor spawned, no meta events past the root supervisor's spawn.
        assert_eq!(state.runtime.state().live_count(), 1);
        assert_eq!(state.runtime.meta().events().len(), 1);
    }

    #[test]
    fn spawn_wrong_kind_reports_the_kind_and_does_not_emit_events() {
        let program = temp_program("mod Sample\n\nfn helper() {}\n");
        let mut state = state_with_program(program);

        let out = run_command(&mut state, &Command::Spawn("helper".to_owned()));

        assert!(
            out.contains("`helper` is a function, not an actor"),
            "got: {out}"
        );
        assert_eq!(state.runtime.state().live_count(), 1);
        assert_eq!(state.runtime.meta().events().len(), 1);
    }

    #[test]
    fn body_resolution_failure_blocks_the_load() {
        // The whole point of lifting `load_program` past `collect_module`:
        // a spawn body that calls an undeclared name must fire E0301 and the
        // loader must refuse to start, instead of passing the garbage through
        // to a "successful" spawn.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path: PathBuf = std::env::temp_dir().join(format!(
            "ck-repl-garbage-{}-{}.ck",
            std::process::id(),
            n
        ));
        std::fs::write(
            &path,
            "mod Sample\n\nactor Main {\n  spawn() { undeclared_thing() }\n  test {}\n}\n",
        )
        .expect("write garbage .ck");

        let result = load_program(&path);
        let _ = std::fs::remove_file(&path);

        let err = result.expect_err("garbage body must block the load");
        assert!(
            err.contains("E0301"),
            "expected E0301 on the undeclared name, got: {err}"
        );
    }

    #[test]
    fn state_command_reports_live_actors() {
        let mut state = empty_state();
        let out = run_command(&mut state, &Command::State);
        assert!(out.contains("live actors: 1"), "got: {out}");
    }

    #[test]
    fn unknown_command_is_reported_not_fatal() {
        let mut state = empty_state();
        let out = run_command(&mut state, &Command::Unknown("wat".to_owned()));
        assert!(out.contains("wat"), "got: {out}");
    }
}
