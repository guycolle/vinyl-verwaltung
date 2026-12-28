//! Cover images in the data directory, each in two sizes.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::{data_dir::DataDir, error::ApiError, images};

/// Large enough for the detail page on a screen with high resolution.
const LARGE_EDGE: u32 = 1200;
/// For lists. With hundreds of covers on one page the size matters.
const SMALL_EDGE: u32 = 400;

/// Converts an image and stores it. Returns the file name for `releases.cover_path`.
///
/// The name depends on the content, so clients can keep a cover forever.
pub async fn store(data_dir: &DataDir, image: Vec<u8>) -> Result<String, ApiError> {
    let large = images::to_jpeg(image, LARGE_EDGE).await?;
    let hash = Sha256::digest(&large);
    let name = format!("{}.jpg", URL_SAFE_NO_PAD.encode(&hash[..18]));
    let small = images::to_jpeg(large.clone(), SMALL_EDGE).await?;
    write(data_dir.covers().join(small_name(&name)), &small).await?;
    write(data_dir.covers().join(&name), &large).await?;
    Ok(name)
}

/// Writes under another name first, so a crash never leaves half a cover behind.
async fn write(path: PathBuf, content: &[u8]) -> anyhow::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = async {
        let mut file = tokio::fs::File::create(&temporary).await?;
        file.write_all(content).await?;
        file.sync_all().await?;
        tokio::fs::rename(&temporary, &path).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result.with_context(|| format!("cannot write {}", path.display()))
}

/// File name of the small version.
fn small_name(name: &str) -> String {
    format!("{}.small.jpg", name.trim_end_matches(".jpg"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Large,
    Small,
}

/// Returns `None` if the file is missing.
pub async fn load(data_dir: &DataDir, name: &str, size: Size) -> anyhow::Result<Option<Vec<u8>>> {
    let file = match size {
        Size::Large => name.to_owned(),
        Size::Small => small_name(name),
    };
    let path = data_dir.covers().join(file);
    match tokio::fs::read(&path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub async fn exists(data_dir: &DataDir, name: &str) -> bool {
    let path = data_dir.covers().join(name);
    tokio::fs::try_exists(path).await.unwrap_or_default()
}

const DAY: Duration = Duration::from_secs(24 * 3600);
/// The release of a new cover may not be saved yet, or somebody tries out an old backup.
const MIN_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

/// Deletes old files that are not in `used`.
pub async fn delete_unused(data_dir: &DataDir, used: &HashSet<String>) -> anyhow::Result<u64> {
    let mut deleted = 0;
    let mut files = tokio::fs::read_dir(data_dir.covers()).await?;
    while let Some(file) = files.next_entry().await? {
        let name = file.file_name().to_string_lossy().into_owned();
        // `abc.jpg`, `abc.small.jpg` and `abc.<uuid>.tmp` belong together.
        let stem = name.split('.').next().unwrap_or_default();
        let metadata = file.metadata().await?;
        let age = metadata.modified()?.elapsed().unwrap_or_default();
        let is_tmp = Path::new(&name)
            .extension()
            .is_some_and(|extension| extension == "tmp");
        let is_unused = if is_tmp {
            age > DAY
        } else {
            age > MIN_AGE && !used.contains(&format!("{stem}.jpg"))
        };
        if metadata.is_file() && is_unused {
            tokio::fs::remove_file(file.path()).await?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/fixtures/images/rotated.jpg");
    const PNG: &[u8] = include_bytes!("../tests/fixtures/images/transparent.png");

    async fn data_dir() -> (tempfile::TempDir, DataDir) {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::prepare(temp.path()).await.unwrap();
        (temp, data_dir)
    }

    fn files(data_dir: &DataDir) -> usize {
        std::fs::read_dir(data_dir.covers()).unwrap().count()
    }

    #[tokio::test]
    async fn names_covers_by_content() {
        let (_temp, data_dir) = data_dir().await;
        let first = store(&data_dir, JPEG.to_vec()).await.unwrap();
        assert_eq!(store(&data_dir, JPEG.to_vec()).await.unwrap(), first);
        assert_ne!(store(&data_dir, PNG.to_vec()).await.unwrap(), first);
        assert_eq!(files(&data_dir), 4);
        for size in [Size::Large, Size::Small] {
            assert!(load(&data_dir, &first, size).await.unwrap().is_some());
        }
        assert_eq!(
            load(&data_dir, "missing.jpg", Size::Large).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn deletes_only_old_unused_covers() {
        let (_temp, data_dir) = data_dir().await;
        let used = store(&data_dir, JPEG.to_vec()).await.unwrap();
        store(&data_dir, PNG.to_vec()).await.unwrap();
        std::fs::write(data_dir.covers().join("half.1234.tmp"), b"x").unwrap();
        let keep = HashSet::from([used.clone()]);
        assert_eq!(delete_unused(&data_dir, &keep).await.unwrap(), 0);

        let make_older = |days| {
            let time = std::time::SystemTime::now() - DAY * days;
            for file in std::fs::read_dir(data_dir.covers()).unwrap() {
                let path = file.unwrap().path();
                let file = std::fs::File::options().write(true).open(path).unwrap();
                file.set_modified(time).unwrap();
            }
        };
        make_older(2);
        assert_eq!(delete_unused(&data_dir, &keep).await.unwrap(), 1);
        make_older(31);
        assert_eq!(delete_unused(&data_dir, &keep).await.unwrap(), 2);
        assert_eq!(files(&data_dir), 2);
        assert!(load(&data_dir, &used, Size::Small).await.unwrap().is_some());
    }
}
