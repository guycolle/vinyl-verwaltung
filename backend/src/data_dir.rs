//! Layout of the data directory (`/data` in the container).

use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct DataDir {
    root: PathBuf,
}

#[derive(Debug, thiserror::Error)]
#[error(
    "cannot write to the data directory {path}: {source}. Check that it exists and belongs to the user running the app"
)]
pub struct DataDirError {
    path: String,
    source: io::Error,
}

impl DataDir {
    /// Creates the subdirectories and checks that they are writable.
    pub async fn prepare(root: &Path) -> Result<Self, DataDirError> {
        let dir = Self {
            root: root.to_owned(),
        };
        for path in [dir.root().to_owned(), dir.covers(), dir.backups()] {
            Self::check(&path).await.map_err(|source| DataDirError {
                path: path.display().to_string(),
                source,
            })?;
        }
        Ok(dir)
    }

    async fn check(path: &Path) -> io::Result<()> {
        tokio::fs::create_dir_all(path).await?;
        let probe = path.join(".write-test");
        tokio::fs::write(&probe, b"").await?;
        tokio::fs::remove_file(&probe).await
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn covers(&self) -> PathBuf {
        self.root.join("covers")
    }

    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn creates_missing_directories() {
        let temp = tempfile::tempdir().unwrap();
        let dir = DataDir::prepare(&temp.path().join("data")).await.unwrap();
        assert!(dir.covers().is_dir());
        assert!(dir.backups().is_dir());
        assert_eq!(std::fs::read_dir(dir.covers()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn names_the_path_that_is_not_writable() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        std::fs::write(&file, b"").unwrap();
        let error = DataDir::prepare(&file).await.unwrap_err();
        assert!(error.to_string().contains(&file.display().to_string()));
    }
}
