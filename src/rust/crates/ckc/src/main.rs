#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    ck_driver::run()
}
