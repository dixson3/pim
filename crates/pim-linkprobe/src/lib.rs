//! EXP-010 cdylib link spike. Throwaway.
//!
//! Exercises rusqlite (bundled SQLite) and gix from inside a cdylib loaded by
//! Node (napi-rs 3) or Python (pyo3 0.30). Returns "sqlite=<ver>;gix=ok".

#[cfg(feature = "napi")]
#[macro_use]
extern crate napi_derive;

/// Core probe: shared by every binding layer.
pub fn probe_impl() -> Result<String, String> {
    // (1) in-memory sqlite + version query
    let conn = rusqlite::Connection::open_in_memory().map_err(|e| format!("sqlite open: {e}"))?;
    let ver: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .map_err(|e| format!("sqlite query: {e}"))?;

    // (2) gix::init_bare in a tempdir, read back the git dir
    let dir = tempfile::tempdir().map_err(|e| format!("tempdir: {e}"))?;
    let repo = gix::init_bare(dir.path()).map_err(|e| format!("gix init_bare: {e}"))?;
    let git_dir = repo.git_dir().to_path_buf();
    if !git_dir.exists() || !git_dir.join("HEAD").exists() {
        return Err(format!("gix: git dir missing after init_bare: {}", git_dir.display()));
    }

    Ok(format!("sqlite={ver};gix=ok"))
}

#[cfg(feature = "napi")]
#[napi]
pub fn probe() -> napi::Result<String> {
    probe_impl().map_err(|e| napi::Error::from_reason(e))
}

#[cfg(feature = "python")]
mod py {
    use pyo3::exceptions::PyRuntimeError;
    use pyo3::prelude::*;

    #[pyfunction]
    fn probe() -> PyResult<String> {
        super::probe_impl().map_err(PyRuntimeError::new_err)
    }

    #[pymodule]
    fn pim_linkprobe(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add_function(wrap_pyfunction!(probe, m)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn probe_works() {
        let s = super::probe_impl().unwrap();
        assert!(s.starts_with("sqlite=3."), "{s}");
        assert!(s.ends_with(";gix=ok"), "{s}");
    }
}
