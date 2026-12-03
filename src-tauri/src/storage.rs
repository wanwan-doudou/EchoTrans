use crate::domain::*;
use rusqlite::{Connection, OptionalExtension, params, types::Value};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

pub struct Storage {
    db: Mutex<Connection>,
    path: PathBuf,
    deferred: AtomicBool,
    storage_epoch: AtomicU64,
    incognito: AtomicBool,
}
#[derive(Clone, Copy)]
pub struct Access {
    epoch: u64,
    private: bool,
}
#[derive(Serialize, Deserialize)]
pub struct Cached {
    pub detected_lang: Option<LanguageCode>,
    pub text: String,
    pub reasoning: String,
    pub machine: Option<String>,
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").unwrap();
    }
    out
}
pub fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
pub struct CacheKey<'a> {
    pub source: &'a str,
    pub kind: SourceKind,
    pub target: LanguageCode,
    pub scenario: &'a str,
    pub provider: &'a Provider,
    pub reasoning_effort: ReasoningEffort,
    pub model: &'a str,
    pub prompt: &'a str,
    pub temperature: f64,
    pub machine: bool,
}
impl CacheKey<'_> {
    pub fn hash(&self) -> String {
        let mut h = Sha256::new();
        // 长度前缀区分相邻字段边界，地址与协议防止同一 ID 热切换至其他服务命中旧结果。
        for s in [
            self.source,
            self.kind.as_str(),
            self.target.as_str(),
            self.scenario,
            &self.provider.id,
            self.model,
            &digest(self.prompt.as_bytes()),
            &self.temperature.to_bits().to_string(),
            self.provider.protocol.as_str(),
            self.reasoning_effort.as_str(),
            &self.provider.base_url,
            if self.machine { "mt+ai" } else { "ai" },
        ] {
            h.update((s.len() as u64).to_be_bytes());
            h.update(s.as_bytes());
        }
        hex(&h.finalize())
    }
}
fn err(e: rusqlite::Error) -> String {
    format!("历史数据库错误：{e}")
}
impl Storage {
    pub fn open(path: &Path, private: bool, days: u32) -> Result<Self, String> {
        let deferred = private && !path.try_exists().map_err(|e| e.to_string())?;
        let db = if deferred {
            Connection::open_in_memory()
        } else {
            Connection::open(path)
        }
        .map_err(err)?;
        let s = Self {
            db: Mutex::new(Self::initialize(db)?),
            path: path.into(),
            deferred: AtomicBool::new(deferred),
            storage_epoch: AtomicU64::new(0),
            incognito: AtomicBool::new(private),
        };
        s.prune(days)?;
        Ok(s)
    }
    fn initialize(db: Connection) -> Result<Connection, String> {
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS history_items(
                id TEXT PRIMARY KEY, item TEXT NOT NULL CHECK(json_valid(item)),
                created INTEGER GENERATED ALWAYS AS (json_extract(item,'$.createdAtMs')),
                starred INTEGER GENERATED ALWAYS AS (json_extract(item,'$.starred')),
                kind TEXT GENERATED ALWAYS AS (json_extract(item,'$.sourceKind')),
                source_text TEXT GENERATED ALWAYS AS (json_extract(item,'$.sourceText')),
                ai_text TEXT GENERATED ALWAYS AS (json_extract(item,'$.aiText')),
                mt_text TEXT GENERATED ALWAYS AS (json_extract(item,'$.mtText'))
            );
            CREATE INDEX IF NOT EXISTS history_created ON history_items(created DESC);
            CREATE VIRTUAL TABLE IF NOT EXISTS history_fts USING fts5(source_text,ai_text,mt_text,content='history_items',content_rowid='rowid',tokenize='trigram');
            INSERT INTO history_fts(history_fts,rank) VALUES('secure-delete',1);
            CREATE TRIGGER IF NOT EXISTS history_ai AFTER INSERT ON history_items BEGIN
                INSERT INTO history_fts(rowid,source_text,ai_text,mt_text) VALUES(new.rowid,new.source_text,new.ai_text,new.mt_text); END;
            CREATE TRIGGER IF NOT EXISTS history_ad AFTER DELETE ON history_items BEGIN
                INSERT INTO history_fts(history_fts,rowid,source_text,ai_text,mt_text) VALUES('delete',old.rowid,old.source_text,old.ai_text,old.mt_text); END;
            CREATE TRIGGER IF NOT EXISTS history_au AFTER UPDATE ON history_items BEGIN
                INSERT INTO history_fts(history_fts,rowid,source_text,ai_text,mt_text) VALUES('delete',old.rowid,old.source_text,old.ai_text,old.mt_text);
                INSERT INTO history_fts(rowid,source_text,ai_text,mt_text) VALUES(new.rowid,new.source_text,new.ai_text,new.mt_text); END;
            CREATE TABLE IF NOT EXISTS translation_cache(key TEXT PRIMARY KEY,created INTEGER NOT NULL,result TEXT NOT NULL);").map_err(err)?;
        Ok(db)
    }
    fn lock(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(|_| "历史数据库锁异常".into())
    }
    pub fn access(&self) -> Access {
        Access {
            epoch: self.storage_epoch.load(Ordering::Acquire),
            private: self.incognito.load(Ordering::Acquire),
        }
    }
    fn allowed(&self, a: Access) -> bool {
        !a.private
            && !self.incognito.load(Ordering::Acquire)
            && a.epoch == self.storage_epoch.load(Ordering::Acquire)
    }
    pub fn set_private(&self, v: bool) -> Result<(), String> {
        let mut db = self.lock()?;
        if !v && self.deferred.load(Ordering::Acquire) {
            *db = Self::initialize(Connection::open(&self.path).map_err(err)?)?;
            self.deferred.store(false, Ordering::Release);
        }
        if self.incognito.swap(v, Ordering::AcqRel) != v {
            self.storage_epoch.fetch_add(1, Ordering::AcqRel);
        }
        Ok(())
    }
    pub fn prune(&self, days: u32) -> Result<(), String> {
        if days == 0 || self.incognito.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut db = self.lock()?;
        let tx = db.transaction().map_err(err)?;
        let cutoff = now_ms().saturating_sub(days as u64 * 86400000) as i64;
        tx.execute(
            "DELETE FROM history_items WHERE created < ?1 AND NOT starred",
            [cutoff],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM translation_cache WHERE created < ?1", [cutoff])
            .map_err(err)?;
        tx.commit().map_err(err)
    }
    pub fn lookup(&self, key: &str, a: Access, bypass: bool) -> Result<Option<Cached>, String> {
        if bypass || a.private {
            return Ok(None);
        }
        let db = self.lock()?;
        if !self.allowed(a) {
            return Ok(None);
        }
        let value: Option<String> = db
            .query_row(
                "SELECT result FROM translation_cache WHERE key=?1",
                [key],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        value
            .map(|s| serde_json::from_str(&s).map_err(|_| "缓存记录损坏".into()))
            .transpose()
    }
    pub fn record(
        &self,
        item: &HistoryItemDto,
        cache: Option<(&str, Cached)>,
        a: Access,
    ) -> Result<bool, String> {
        if a.private {
            return Ok(false);
        }
        let mut db = self.lock()?;
        if !self.allowed(a) {
            return Ok(false);
        }
        let tx = db.transaction().map_err(err)?;
        let json = serde_json::to_string(item).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO history_items(id,item) VALUES(?1,?2)",
            params![item.id, json],
        )
        .map_err(err)?;
        if let Some((key, value)) = cache {
            let raw = serde_json::to_string(&value).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT OR REPLACE INTO translation_cache(key,created,result) VALUES(?1,?2,?3)",
                params![key, now_ms() as i64, raw],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(true)
    }
    pub fn clear(&self, include_starred: bool) -> Result<(), String> {
        let mut db = self.lock()?;
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "DELETE FROM history_items WHERE ?1 OR NOT starred",
            [include_starred],
        )
        .map_err(err)?;
        tx.execute("DELETE FROM translation_cache", [])
            .map_err(err)?;
        tx.commit().map_err(err)?;
        self.storage_epoch.fetch_add(1, Ordering::AcqRel);
        let busy: i64 = db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
            .map_err(err)?;
        if busy != 0 {
            return Err("历史已清空，WAL 正被其他连接占用".into());
        }
        Ok(())
    }
    pub fn star(&self, id: &str, v: bool) -> Result<(), String> {
        let n = self
            .lock()?
            .execute(
                "UPDATE history_items SET item=json_set(item,'$.starred',json(?2)) WHERE id=?1",
                params![id, if v { "true" } else { "false" }],
            )
            .map_err(err)?;
        if n == 0 {
            return Err("历史记录不存在".into());
        }
        Ok(())
    }
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.lock()?
            .execute("DELETE FROM history_items WHERE id=?1", [id])
            .map_err(err)?;
        Ok(())
    }
    pub fn counts(&self) -> Result<(u64, u64), String> {
        self.lock()?.query_row("SELECT (SELECT count(*) FROM history_items),(SELECT count(*) FROM translation_cache)",[],|r|Ok((r.get::<_,i64>(0)? as u64,r.get::<_,i64>(1)? as u64))).map_err(err)
    }
    pub fn query(&self, q: &HistoryQueryDto) -> Result<HistoryPageDto, String> {
        let mut filter = " FROM history_items WHERE 1".to_owned();
        let mut args = Vec::<Value>::new();
        if q.starred_only == Some(true) {
            filter.push_str(" AND starred");
        }
        if let Some(k) = q.source_kind {
            filter.push_str(" AND kind=?");
            args.push(k.as_str().to_string().into());
        }
        if let Some(s) = q.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if s.chars().count() < 3 {
                let like = format!(
                    "%{}%",
                    s.replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_")
                );
                filter.push_str(" AND (source_text LIKE ? ESCAPE '\\' OR ai_text LIKE ? ESCAPE '\\' OR mt_text LIKE ? ESCAPE '\\')");
                args.extend([like.clone().into(), like.clone().into(), like.into()]);
            } else {
                filter.push_str(
                    " AND rowid IN (SELECT rowid FROM history_fts WHERE history_fts MATCH ?)",
                );
                args.push(format!("\"{}\"", s.replace('"', "\"\"")).into());
            }
        }
        let db = self.lock()?;
        let total = db
            .query_row(
                &format!("SELECT count(*){filter}"),
                rusqlite::params_from_iter(&args),
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)? as u64;
        let starred_total = db
            .query_row(
                "SELECT count(*) FROM history_items WHERE starred",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)? as u64;
        args.push(i64::from(q.limit.unwrap_or(50).min(250)).into());
        args.push(i64::from(q.offset.unwrap_or(0)).into());
        let mut stmt = db
            .prepare(&format!(
                "SELECT item{filter} ORDER BY created DESC,rowid DESC LIMIT ? OFFSET ?"
            ))
            .map_err(err)?;
        let items = decode_rows(
            stmt.query_map(rusqlite::params_from_iter(&args), |r| r.get(0))
                .map_err(err)?,
        )?;
        Ok(HistoryPageDto {
            items,
            total,
            starred_total,
        })
    }
    pub fn export(&self, format: ExportFormat, starred: bool) -> Result<String, String> {
        let db = self.lock()?;
        let mut stmt=db.prepare("SELECT item FROM history_items WHERE NOT ?1 OR starred ORDER BY created DESC,rowid DESC").map_err(err)?;
        let rows = decode_rows(stmt.query_map([starred], |r| r.get(0)).map_err(err)?)?;
        match format {
            ExportFormat::Json => serde_json::to_string_pretty(&rows).map_err(|e| e.to_string()),
            ExportFormat::Markdown => Ok(rows
                .iter()
                .map(|r| {
                    format!(
                        "## {}\n\n{}\n\n{}\n\n{}\n",
                        r.scenario_name,
                        r.source_text,
                        r.mt_text.as_deref().unwrap_or(""),
                        r.ai_text
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")),
        }
    }
}
fn decode_rows(
    rows: impl Iterator<Item = rusqlite::Result<String>>,
) -> Result<Vec<HistoryItemDto>, String> {
    rows.map(|s| serde_json::from_str(&s.map_err(err)?).map_err(|_| "历史记录损坏".into()))
        .collect()
}
