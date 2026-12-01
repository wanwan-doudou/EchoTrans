use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};
use uuid::Uuid;

pub fn write_json<T: Serialize + DeserializeOwned>(
    path: &Path,
    value: &T,
    backup: Option<&Path>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("文件目录无效")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        Uuid::new_v4()
    ));
    let result = (|| {
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut file, value).map_err(|e| e.to_string())?;
        file.flush()
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        serde_json::from_reader::<_, T>(fs::File::open(&tmp).map_err(|e| e.to_string())?)
            .map_err(|_| "临时文件校验失败")?;
        replace(path, &tmp, backup).map_err(|e| format!("原子替换失败：{e}"))
    })();
    if result.is_err() && tmp.exists() {
        fs::remove_file(tmp).map_err(|e| format!("清理临时文件失败：{e}"))?;
    }
    result
}

#[cfg(windows)]
fn replace(path: &Path, tmp: &Path, backup: Option<&Path>) -> std::io::Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    if !path.try_exists()? {
        return fs::rename(tmp, path);
    }
    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }
    let (dst, src, bak) = (wide(path), wide(tmp), backup.map(wide));
    // 所有 UTF-16 缓冲区在调用返回前存活；由系统一次替换主文件与备份。
    if unsafe {
        ReplaceFileW(
            dst.as_ptr(),
            src.as_ptr(),
            bak.as_ref().map_or(ptr::null(), |b| b.as_ptr()),
            0,
            ptr::null(),
            ptr::null(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(windows))]
fn replace(path: &Path, tmp: &Path, backup: Option<&Path>) -> std::io::Result<()> {
    if let Some(bak) = backup
        && path.try_exists()?
    {
        let stage = bak.with_extension(format!("{}.tmp", Uuid::new_v4()));
        fs::hard_link(path, &stage)?;
        if let Err(e) = fs::rename(&stage, bak) {
            fs::remove_file(stage)?;
            return Err(e);
        }
    }
    fs::rename(tmp, path)?;
    fs::File::open(path.parent().unwrap())?.sync_all()
}
