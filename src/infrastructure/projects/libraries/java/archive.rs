use crate::infrastructure::paths;
use anyhow::{Context as _, Result, ensure};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

pub(super) fn source_directory(archive: &Path) -> Result<PathBuf> {
    let archive = archive.canonicalize()?;
    let file = fs::File::open(&archive)?;
    let metadata = file.metadata()?;
    let modified = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos();
    let identity = archive.join(format!("{}-{modified}", metadata.len()));
    let cache = paths::get().data.join("java-library-sources");
    let destination = cache.join(paths::project_key(&identity));
    if destination.is_dir() {
        return Ok(destination);
    }

    fs::create_dir_all(&cache)?;
    let staging = tempfile::tempdir_in(cache)?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| format!("无法读取 Java 源码归档 {}", archive.display()))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if !entry.is_file() {
            continue;
        }
        let relative = entry.enclosed_name().context("Java 源码归档包含非法路径")?;
        ensure!(relative.components().all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().contains(':'))), "Java 源码归档包含非法路径");
        if !relative
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext, "java" | "kt" | "scala" | "groovy"))
        {
            continue;
        }
        let path = staging.path().join(relative);
        fs::create_dir_all(path.parent().context("Java 源文件没有父目录")?)?;
        io::copy(&mut entry, &mut fs::File::create_new(&path)?)?;
    }
    match fs::rename(staging.path(), &destination) {
        Ok(()) => {}
        Err(_) if destination.is_dir() => {}
        Err(error) => return Err(error).context("无法保存 Java 源码缓存"),
    }
    Ok(destination)
}
