use std::{
    io::{self, Write},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
fn dispatch(args: Vec<std::ffi::OsString>) -> (u8, serde_json::Value) {
    let Ok(args) = args
        .into_iter()
        .map(|s| s.into_string())
        .collect::<Result<Vec<_>, _>>()
    else {
        return bakekeel::cli_error("", "INVALID_ARGUMENTS", "Expected UTF-8 arguments");
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(op) = args.first().filter(|op| op.as_str() != "describe") {
        let flag = cancel.clone();
        if let Err(e) = ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed)) {
            return bakekeel::cli_error(op, "CANCEL_SETUP_FAILED", e);
        }
    }
    bakekeel::cli(&args, &cancel)
}
fn main() -> ExitCode {
    let version = env!("CARGO_PKG_VERSION");
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == ["--version"] {
        println!("bakekeel {version}");
        return ExitCode::SUCCESS;
    }
    if args == ["--help"] || args == ["-h"] {
        println!(
            "bakekeel {version}\n  describe --json\n  describe --features --json\n  describe --feature <name> --json\n  describe <op> --schema --json\n  <op> --request job.json|- --json\nOperations: plan, run, check\nFeature index: docs/usage.md"
        );
        return ExitCode::SUCCESS;
    }
    let (code, out) = std::panic::catch_unwind(|| dispatch(args)).unwrap_or_else(|_| {
        bakekeel::cli_error("", "INTERNAL_ERROR", "Unexpected failure during job")
    });
    if writeln!(io::stdout().lock(), "{out}").is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(code)
}
