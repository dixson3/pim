//! `pim-owner`: the private per-store owner executable and its
//! administrative / diagnostic entrypoints (also reachable as `pim owner`).

fn main() -> std::process::ExitCode {
    pim_owner::cli::main_entry()
}
