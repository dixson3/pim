fn main() {
    // Emits the cdylib link args a Node addon needs (on macOS:
    // `-undefined dynamic_lookup`, so N-API symbols bind at load time).
    napi_build::setup();
}
