//! Test support: the owner executable (`pim_owner::cli::main_entry`, the
//! same code and engine as `pim-owner`) built with this crate so its
//! integration tests can assemble a bundled-owner directory without
//! building another package. Packages ship the real `pim-owner` binary.

fn main() -> std::process::ExitCode {
    pim_owner::cli::main_entry()
}
