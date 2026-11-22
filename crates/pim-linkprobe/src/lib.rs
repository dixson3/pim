//! EXP-010 cdylib link spike. Throwaway.
//!
//! Exercises the pinned LadybugDB engine and gix inside a Node or Python cdylib.

#[cfg(feature = "napi")]
#[macro_use]
extern crate napi_derive;

/// Core probe: shared by every binding layer.
pub fn probe_impl() -> Result<String, String> {
    let engine = pim_ladybug::Engine::in_memory(&Default::default()).map_err(|e| e.to_string())?;
    let ver = &engine.identity().crate_version;

    // (2) gix::init_bare in a tempdir, read back the git dir
    let dir = tempfile::tempdir().map_err(|e| format!("tempdir: {e}"))?;
    let repo = gix::init_bare(dir.path()).map_err(|e| format!("gix init_bare: {e}"))?;
    let git_dir = repo.git_dir().to_path_buf();
    if !git_dir.exists() || !git_dir.join("HEAD").exists() {
        return Err(format!(
            "gix: git dir missing after init_bare: {}",
            git_dir.display()
        ));
    }

    Ok(format!("ladybug={ver};gix=ok"))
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
        assert_eq!(
            s,
            format!(
                "ladybug={};gix=ok",
                pim_ladybug::linked_identity().crate_version
            )
        );
    }
}
