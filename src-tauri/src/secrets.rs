use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[cfg(windows)]
pub const BACKEND: &str = "windows-dpapi";
#[cfg(not(windows))]
pub const BACKEND: &str = "unavailable";

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    cipher: String,
    mask: String,
}

pub struct Secrets {
    path: PathBuf,
    entries: BTreeMap<String, Entry>,
}
impl Secrets {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let path = dir.join("secrets.dpapi.json");
        let entries = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "凭据文件损坏")?,
            Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(format!("读取凭据文件失败：{e}")),
        };
        Ok(Self { path, entries })
    }
    fn persist(&mut self, entries: BTreeMap<String, Entry>) -> Result<(), String> {
        crate::atomic_file::write_json(&self.path, &entries, None)?;
        self.entries = entries;
        Ok(())
    }
    pub fn set_secret(&mut self, id: &str, value: &str) -> Result<(), String> {
        if value.trim().is_empty() || value.len() > 16384 {
            return Err("密钥为空或过长".into());
        }
        let mut next = self.entries.clone();
        next.insert(
            id.into(),
            Entry {
                cipher: STANDARD.encode(crypt(value.as_bytes(), true)?),
                mask: mask_secret(value),
            },
        );
        self.persist(next)
    }
    pub fn get_secret(&self, id: &str) -> Result<Option<String>, String> {
        self.entries
            .get(id)
            .map(|entry| {
                let bytes = STANDARD.decode(&entry.cipher).map_err(|_| "凭据编码损坏")?;
                String::from_utf8(crypt(&bytes, false)?).map_err(|_| "凭据解密结果无效".into())
            })
            .transpose()
    }
    pub fn delete_secret(&mut self, id: &str) -> Result<(), String> {
        if !self.has_secret(id) {
            return Ok(());
        }
        let mut next = self.entries.clone();
        next.remove(id);
        self.persist(next)
    }
    pub fn has_secret(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }
    pub fn mask(&self, id: &str) -> Option<String> {
        self.entries.get(id).map(|e| e.mask.clone())
    }
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) -> Result<(), String> {
        let mut next = self.entries.clone();
        next.retain(|k, _| keep(k));
        if next.len() != self.entries.len() {
            self.persist(next)?;
        }
        Ok(())
    }
}

pub fn mask_secret(s: &str) -> String {
    let prefix = if s.starts_with("sk-") { "sk-" } else { "" };
    if s.chars().count() < prefix.len() + 5 {
        return format!("{prefix}•••");
    }
    let tail: String = s
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}•••{tail}")
}

#[cfg(windows)]
fn crypt(input: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    use std::{ptr, slice};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let data = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(input.len()).map_err(|_| "凭据过长")?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // DPAPI 只读取输入，由 LocalAlloc 分配输出。用户范围与 UI 禁止标志适用于两个方向。
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &data,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(format!(
                "Windows DPAPI 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        if out.pbData.is_null() || out.cbData == 0 {
            LocalFree(out.pbData.cast());
            return Err("DPAPI 返回了空凭据".into());
        }
        let bytes = slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        if !protect {
            for i in 0..out.cbData as usize {
                ptr::write_volatile(out.pbData.add(i), 0);
            }
        }
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}
#[cfg(not(windows))]
fn crypt(_: &[u8], _: bool) -> Result<Vec<u8>, String> {
    Err("此平台尚未提供系统凭据存储".into())
}
