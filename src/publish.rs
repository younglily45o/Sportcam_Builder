use anyhow::{Context, Result};
use std::path::Path;

/// Publish a prepared directory without replacing another export.
pub(crate) fn directory(stage: &Path, destination: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    rustix::fs::renameat_with(
        rustix::fs::CWD,
        stage,
        rustix::fs::CWD,
        destination,
        rustix::fs::RenameFlags::NOREPLACE,
    )
    .with_context(|| format!("publish to {}", destination.display()))?;
    #[cfg(not(target_os = "linux"))]
    {
        anyhow::ensure!(
            !destination.try_exists()?,
            "Output already exists: {}",
            destination.display()
        );
        std::fs::rename(stage, destination)
            .with_context(|| format!("publish to {}", destination.display()))?;
    }
    Ok(())
}
