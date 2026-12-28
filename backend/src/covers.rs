//! Cover images in the data directory.

use std::path::PathBuf;

use anyhow::Context;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::data_dir::DataDir;

/// Large enough for the detail page on a screen with high resolution.
pub const MAX_EDGE: u32 = 1200;

/// Stores a JPEG and returns the file name for `releases.cover_path`.
///
/// The name depends on the content, so clients can keep a cover forever.
pub async fn store(data_dir: &DataDir, jpeg: &[u8]) -> anyhow::Result<String> {
    let name = format!(
        "{}.jpg",
        URL_SAFE_NO_PAD.encode(&Sha256::digest(jpeg)[..18])
    );
    let path = data_dir.covers().join(&name);
    // Written under another name first, so a crash never leaves half a cover behind.
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = async {
        let mut file = tokio::fs::File::create(&temporary).await?;
        file.write_all(jpeg).await?;
        file.sync_all().await?;
        tokio::fs::rename(&temporary, &path).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result.with_context(|| format!("cannot write {}", path.display()))?;
    Ok(name)
}

pub fn path(data_dir: &DataDir, name: &str) -> PathBuf {
    data_dir.covers().join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn names_covers_by_content() {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::prepare(temp.path()).await.unwrap();
        let first = store(&data_dir, b"one").await.unwrap();
        assert_eq!(store(&data_dir, b"one").await.unwrap(), first);
        assert_ne!(store(&data_dir, b"two").await.unwrap(), first);
        assert_eq!(std::fs::read(path(&data_dir, &first)).unwrap(), b"one");
        assert_eq!(std::fs::read_dir(data_dir.covers()).unwrap().count(), 2);
    }
}
