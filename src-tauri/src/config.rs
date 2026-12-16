use crate::{atomic_file, domain::*, secrets::Secrets};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    #[serde(rename = "schema_version", alias = "schemaVersion")]
    pub schema_version: u32,
    pub revision: u64,
    pub providers: Vec<Provider>,
    pub routing: ModelRoutingDto,
    pub scenarios: Vec<ScenarioDto>,
    pub behavior: BehaviorConfigDto,
    pub shortcuts: ShortcutsConfigDto,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    secret_refs: BTreeMap<String, String>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 2,
            revision: 0,
            providers: provider_presets(),
            routing: Default::default(),
            scenarios: default_scenarios(),
            behavior: Default::default(),
            shortcuts: Default::default(),
            secret_refs: BTreeMap::new(),
        }
    }
}
impl Config {
    pub fn route(&self, image: bool) -> (Option<&Provider>, String) {
        let (id, model) = if image {
            (&self.routing.vision_provider_id, &self.routing.vision_model)
        } else {
            (&self.routing.text_provider_id, &self.routing.text_model)
        };
        let provider = self.providers.iter().find(|p| Some(&p.id) == id.as_ref());
        if image && provider.is_none() {
            return (None, String::new());
        }
        let model = match model.trim() {
            "" => provider.map_or("", |p| p.default_model.as_str()),
            selected => selected,
        };
        (provider, model.into())
    }
    pub fn model_label(&self, image: bool) -> String {
        let (p, m) = self.route(image);
        p.map_or_else(|| "未配置模型".into(), |p| format!("{} · {m}", p.name))
    }
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 2 {
            return Err("仅支持版本 2 配置".into());
        }
        let mut ids = HashSet::new();
        for p in &self.providers {
            p.validate()?;
            if !ids.insert(&p.id) {
                return Err("服务商 ID 重复".into());
            }
        }
        if [
            &self.routing.text_provider_id,
            &self.routing.vision_provider_id,
        ]
        .into_iter()
        .flatten()
        .any(|id| !ids.contains(id))
            || self.secret_refs.keys().any(|id| !ids.contains(id))
        {
            return Err("配置引用了不存在的服务商".into());
        }
        ids.clear();
        for s in &self.scenarios {
            if s.id.trim().is_empty()
                || !ids.insert(&s.id)
                || s.name.trim().is_empty()
                || s.system_prompt.trim().is_empty()
                || s.temperature.is_some_and(|v| !(0.0..=2.0).contains(&v))
            {
                return Err("场景 ID、提示词或温度无效".into());
            }
        }
        if !ids.contains(&self.behavior.default_scenario_id)
            || !ids.iter().any(|s| s.as_str() == "ocr")
            || !ids.iter().any(|s| s.as_str() == "translate")
        {
            return Err("缺少默认、翻译或 OCR 场景".into());
        }
        crate::platform::hotkey::Bindings::parse(&self.shortcuts)?;
        crate::transport::validate_proxy(&self.behavior)?;
        Ok(())
    }
}
impl Provider {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || !(0.0..=2.0).contains(&self.temperature)
            || !matches!(
                self.preset_id.as_str(),
                "openai"
                    | "deepseek"
                    | "qwen"
                    | "zhipu"
                    | "kimi"
                    | "anthropic"
                    | "gemini"
                    | "openrouter"
                    | "ollama"
                    | "custom"
            )
        {
            return Err("服务商标识、预设、名称或温度无效".into());
        }
        if !self.base_url.is_empty() {
            crate::transport::provider_url(&self.base_url)?;
        }
        Ok(())
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Legacy {
    api_base: String,
    api_key: String,
    model: String,
    system_prompt: Option<String>,
    temperature: Option<f64>,
    enable_machine: Option<bool>,
    theme: Option<ThemeMode>,
    snip_hotkey: Option<String>,
}
enum File {
    Missing,
    Invalid,
    Future,
    Current(Box<Config>),
    Legacy(Legacy),
}
fn read(path: &Path) -> Result<File, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(parse_config(&bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(File::Missing),
        Err(e) => Err(format!("读取配置文件失败：{e}")),
    }
}
fn parse_config(bytes: &[u8]) -> File {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return File::Invalid;
    };
    if let Some(version) = v.get("schema_version").or_else(|| v.get("schemaVersion")) {
        if version.as_u64().is_some_and(|n| n > 2) {
            return File::Future;
        }
        return serde_json::from_value::<Config>(v)
            .ok()
            .filter(|c| c.validate().is_ok())
            .map_or(File::Invalid, |c| File::Current(Box::new(c)));
    }
    if v.as_object().is_some_and(|o| !o.is_empty())
        && let Ok(old) = serde_json::from_value(v)
    {
        return File::Legacy(old);
    }
    File::Invalid
}

pub struct ConfigStore {
    pub path: PathBuf,
    pub current: Config,
    pub health: ConfigHealthStatus,
    pub message: Option<String>,
    secrets: Result<Secrets, String>,
}
impl ConfigStore {
    fn backup(&self) -> PathBuf {
        self.path.with_file_name("config.json.bak")
    }
    fn recovery(&self) -> PathBuf {
        self.path.with_file_name("recovery-preferences.json")
    }
    pub fn open(dir: &Path) -> Self {
        let mut s = Self {
            path: dir.join("config.json"),
            current: Config::default(),
            health: ConfigHealthStatus::FreshInstall,
            message: None,
            secrets: Secrets::open(dir),
        };
        if let Err(e) = s.load() {
            s.pause(ConfigHealthStatus::Corrupted, &e);
        }
        if let Err(e) = &s.secrets {
            let msg = e.clone();
            s.pause(ConfigHealthStatus::Corrupted, &msg);
        }
        if s.paused()
            && let Ok(File::Current(c)) = read(&s.recovery())
        {
            s.current = *c;
        }
        s
    }
    fn pause(&mut self, health: ConfigHealthStatus, reason: &str) {
        self.health = health;
        self.message = Some(reason.into());
        self.current.routing.enable_machine = false;
    }
    pub fn paused(&self) -> bool {
        matches!(
            self.health,
            ConfigHealthStatus::Corrupted | ConfigHealthStatus::UnsupportedFutureVersion
        )
    }
    fn load(&mut self) -> Result<(), String> {
        let primary = read(&self.path)?;
        let missing = matches!(primary, File::Missing);
        let backup = matches!(primary, File::Invalid | File::Missing);
        let file = if backup {
            read(&self.backup())?
        } else {
            primary
        };
        match file {
            File::Missing if missing => return Ok(()),
            File::Future => {
                self.pause(
                    ConfigHealthStatus::UnsupportedFutureVersion,
                    "配置来自更高版本。导入受支持的配置可恢复云端请求。",
                );
                return Ok(());
            }
            File::Missing | File::Invalid => {
                return Err(
                    "配置与备份无法读取，已暂停云端请求。请检查文件或导入有效配置。".into(),
                );
            }
            File::Current(c) => {
                if backup {
                    atomic_file::write_json(&self.path, &*c, None)?;
                }
                self.current = *c;
            }
            File::Legacy(old) => self.migrate(old)?,
        }
        self.health = if backup {
            ConfigHealthStatus::RecoveredFromBackup
        } else {
            ConfigHealthStatus::Loaded
        };
        self.message = backup.then(|| "已从备份恢复配置".into());
        // 上次迁移可能在原子提交后、清理旧明文前中断。
        self.clean_legacy_files()?;
        self.prune_secrets()
    }
    fn clean_legacy_files(&self) -> Result<(), String> {
        let backup = self.backup();
        if matches!(read(&backup)?, File::Legacy(_)) {
            atomic_file::write_json(&backup, &self.current, None)?;
        }
        let tmp = self.path.with_file_name("config.json.tmp");
        if tmp.try_exists().map_err(|e| e.to_string())? {
            fs::remove_file(tmp).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn migrate(&mut self, old: Legacy) -> Result<(), String> {
        let mut cfg = Config::default();
        let mut p = provider_presets().pop().unwrap();
        p.id = "legacy".into();
        p.name = "原有服务商".into();
        p.base_url = old.api_base.trim().into();
        p.default_model = old.model;
        p.temperature = old.temperature.unwrap_or(0.3);
        cfg.routing = ModelRoutingDto {
            text_provider_id: Some(p.id.clone()),
            vision_provider_id: Some(p.id.clone()),
            text_model: p.default_model.clone(),
            vision_model: p.default_model.clone(),
            enable_machine: old.enable_machine.unwrap_or(true),
        };
        cfg.behavior.theme = old.theme.unwrap_or(ThemeMode::Light);
        if let Some(key) = old.snip_hotkey {
            cfg.shortcuts.snip_hotkey = key;
        }
        if let Some(prompt) = old.system_prompt.filter(|p| !p.trim().is_empty()) {
            cfg.scenarios[0].system_prompt = prompt;
        }
        cfg.scenarios[0].temperature = Some(p.temperature);
        cfg.providers = vec![p];
        cfg.revision = 1;
        cfg.validate()?;
        if !old.api_key.trim().is_empty() {
            let key = Uuid::new_v4().to_string();
            self.secrets
                .as_mut()
                .map_err(|e| e.clone())?
                .set_secret(&key, &old.api_key)?;
            cfg.secret_refs.insert("legacy".into(), key);
        }
        // 先替换可能包含明文的备份，再提交主文件。任一步骤中断都至少留有一个可恢复的版本。
        atomic_file::write_json(&self.backup(), &cfg, None)?;
        self.clean_legacy_files()?;
        atomic_file::write_json(&self.path, &cfg, None)?;
        self.current = cfg;
        Ok(())
    }
    pub fn preferences(&self) -> UiPreferencesDto {
        let c = &self.current;
        let b = &c.behavior;
        UiPreferencesDto {
            theme: b.theme,
            font_scale: b.font_scale,
            enable_machine: c.routing.enable_machine,
            incognito: b.incognito,
            popup_auto_hide: b.popup_auto_hide,
            snip_behavior: b.snip_behavior,
            default_target_lang: b.default_target_lang,
            default_scenario_id: b.default_scenario_id.clone(),
            scenarios: c.scenarios.clone(),
            active_text_model_label: c.model_label(false),
            active_vision_model_label: c.model_label(true),
            cloud_paused_reason: self.message.clone().filter(|_| self.paused()),
        }
    }
    pub fn snapshot(&self) -> SettingsSnapshotDto {
        let c = &self.current;
        SettingsSnapshotDto {
            schema_version: 2,
            revision: c.revision,
            config_health: self.health,
            health_message: self.message.clone(),
            routing: c.routing.clone(),
            scenarios: c.scenarios.clone(),
            shortcuts: c.shortcuts.clone(),
            behavior: c.behavior.clone(),
            providers: c
                .providers
                .iter()
                .map(|p| {
                    let mask = c
                        .secret_refs
                        .get(&p.id)
                        .and_then(|r| self.secrets.as_ref().ok()?.mask(r));
                    ProviderDto {
                        provider: p.clone(),
                        has_secret: mask.is_some(),
                        secret_mask: mask,
                    }
                })
                .collect(),
        }
    }
    pub fn patched(&self, p: SettingsPatchDto) -> Result<Config, String> {
        if p.expected_revision
            .is_some_and(|r| r != self.current.revision)
        {
            return Err("revision_conflict".into());
        }
        let mut c = self.current.clone();
        if let Some(v) = p.routing {
            c.routing = v;
        }
        if let Some(v) = p.shortcuts {
            c.shortcuts = v;
        }
        if let Some(v) = p.behavior {
            c.behavior = v;
        }
        if let Some(v) = p.scenarios {
            c.scenarios = v;
        }
        c.validate()?;
        Ok(c)
    }
    pub fn commit(&mut self, c: Config, repair: bool) -> Result<(), String> {
        self.save(c, repair, None)
    }
    fn save(
        &mut self,
        mut c: Config,
        repair: bool,
        revoked_provider: Option<&str>,
    ) -> Result<(), String> {
        c.validate()?;
        c.revision = self
            .current
            .revision
            .checked_add(1)
            .ok_or("配置修订号已耗尽")?;
        let recovering = repair && self.paused();
        if repair {
            self.secrets.as_ref().map_err(Clone::clone)?;
        }
        if self.paused() && !repair {
            if let Some(id) = revoked_provider {
                self.revoke_recovery_secret(id)?;
            }
            atomic_file::write_json(&self.recovery(), &c, None)?;
        } else {
            // 修复和主动撤销先写入可安全恢复的备份，避免主文件提交后旧凭据仍可被回滚。
            let backup = self.backup();
            let mirror = recovering || revoked_provider.is_some();
            if mirror {
                atomic_file::write_json(&backup, &c, None)?;
            }
            atomic_file::write_json(&self.path, &c, (!mirror).then_some(backup.as_path()))?;
            self.health = ConfigHealthStatus::Loaded;
            self.message = None;
        }
        self.current = c;
        if recovering
            && let Err(e) = fs::remove_file(self.recovery())
            && e.kind() != ErrorKind::NotFound
        {
            self.message = Some(format!("配置已修复，旧恢复偏好未能清理：{e}"));
        }
        Ok(())
    }
    pub fn secret(&self, id: &str) -> Result<Option<String>, String> {
        let Some(key) = self.current.secret_refs.get(id) else {
            return Ok(None);
        };
        self.secrets.as_ref().map_err(Clone::clone)?.get_secret(key)
    }
    fn matching_endpoint(&self, p: &Provider) -> bool {
        self.current.providers.iter().any(|old| {
            old.id == p.id
                && old.protocol == p.protocol
                && old.base_url.trim_end_matches('/') == p.base_url.trim_end_matches('/')
        })
    }
    pub fn draft_secret(&self, input: &ProviderInputDto) -> Result<Option<String>, String> {
        input.provider.validate()?;
        match input.secret_action {
            SecretAction::Set => input
                .secret_value
                .clone()
                .filter(|s| !s.trim().is_empty() && s.len() <= 16384)
                .map(Some)
                .ok_or("请输入有效密钥".into()),
            SecretAction::Clear => Ok(None),
            SecretAction::Keep
                if self.current.secret_refs.contains_key(&input.provider.id)
                    && !self.matching_endpoint(&input.provider) =>
            {
                Err("服务地址或协议已更改，请重新输入密钥".into())
            }
            SecretAction::Keep => self.secret(&input.provider.id),
        }
    }
    pub fn upsert(&mut self, input: ProviderInputDto) -> Result<(), String> {
        let secret = self.draft_secret(&input)?;
        let mut c = self.current.clone();
        let id = input.provider.id.clone();
        let previous_default = c
            .providers
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.default_model.trim().to_owned());
        let next_default = input.provider.default_model.trim().to_owned();
        if let Some(p) = c.providers.iter_mut().find(|p| p.id == id) {
            *p = input.provider;
        } else {
            c.providers.push(input.provider);
        }
        // 已绑定路由若沿用旧默认模型，随服务商默认模型一并切换；显式指定的不同模型保持不变。
        if let Some(old_default) = previous_default
            && old_default != next_default
        {
            for (route_provider, route_model) in [
                (&c.routing.text_provider_id, &mut c.routing.text_model),
                (&c.routing.vision_provider_id, &mut c.routing.vision_model),
            ] {
                if route_provider.as_deref() == Some(id.as_str()) {
                    let current = route_model.trim();
                    if !current.is_empty() && current == old_default {
                        *route_model = next_default.clone();
                    }
                }
            }
        }
        if input.secret_action == SecretAction::Clear {
            return self.revoke(c, &id);
        }
        let old = c.secret_refs.get(&id).cloned();
        let staged = if input.secret_action == SecretAction::Set {
            let r = Uuid::new_v4().to_string();
            self.secrets
                .as_mut()
                .map_err(|e| e.clone())?
                .set_secret(&r, secret.as_deref().ok_or("缺少密钥")?)?;
            c.secret_refs.insert(id, r.clone());
            Some(r)
        } else {
            None
        };
        if let Err(e) = self.commit(c, false) {
            if let Some(r) = staged {
                self.secrets
                    .as_mut()
                    .map_err(|e| e.clone())?
                    .delete_secret(&r)?;
            }
            return Err(e);
        }
        if self.paused() {
            // 主文件无法解释时，只回收本次轮换替换的恢复偏好密钥。
            if let Some(r) = old
                && !self.referenced_secrets()?.contains(&r)
            {
                self.secrets
                    .as_mut()
                    .map_err(|e| e.clone())?
                    .delete_secret(&r)?;
            }
            return Ok(());
        }
        self.prune_secrets()
    }
    pub fn delete_provider(&mut self, id: &str) -> Result<(), String> {
        let mut c = self.current.clone();
        c.providers.retain(|p| p.id != id);
        for (route, model) in [
            (&mut c.routing.text_provider_id, &mut c.routing.text_model),
            (
                &mut c.routing.vision_provider_id,
                &mut c.routing.vision_model,
            ),
        ] {
            if route.as_deref() == Some(id) {
                *route = None;
                model.clear();
            }
        }
        self.revoke(c, id)
    }

    fn revoke(&mut self, mut c: Config, id: &str) -> Result<(), String> {
        c.secret_refs.remove(id);
        self.save(c, false, Some(id))?;
        if !self.paused() {
            self.prune_secrets()?;
        }
        Ok(())
    }
    fn revoke_recovery_secret(&mut self, id: &str) -> Result<(), String> {
        // 恢复模式保留原始主文件及备份中的其他服务商，仅撤销已知的目标凭据。
        let path = self.backup();
        let mut file = read(&path)?;
        let backup_key = match &mut file {
            File::Current(b) => b.secret_refs.remove(id),
            _ => None,
        };
        let current_key = self.current.secret_refs.get(id).map(String::as_str);
        if current_key.is_some() || backup_key.is_some() {
            self.secrets
                .as_mut()
                .map_err(|e| e.clone())?
                .retain(|key| Some(key) != current_key && Some(key) != backup_key.as_deref())?;
        }
        if backup_key.is_some()
            && let File::Current(b) = file
        {
            atomic_file::write_json(&path, &*b, None)?;
        }
        Ok(())
    }
    pub fn export(&self) -> Result<String, String> {
        let mut c = self.current.clone();
        c.secret_refs.clear();
        c.behavior.manual_proxy_url =
            crate::transport::export_proxy_url(&c.behavior.manual_proxy_url);
        let mut v = serde_json::to_value(c).map_err(|e| e.to_string())?;
        let obj = v.as_object_mut().unwrap();
        obj.remove("schema_version");
        obj.insert("schemaVersion".into(), 2.into());
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
    }
    pub fn imported(&self, raw: &str) -> Result<Config, String> {
        let mut c: Config = serde_json::from_str(raw).map_err(|_| "导入配置格式无效")?;
        if !c.secret_refs.is_empty() {
            return Err("导入文件包含本机凭据引用".into());
        }
        for p in &c.providers {
            if self.matching_endpoint(p)
                && let Some(r) = self.current.secret_refs.get(&p.id)
            {
                c.secret_refs.insert(p.id.clone(), r.clone());
            }
        }
        c.validate()?;
        Ok(c)
    }
    fn referenced_secrets(&self) -> Result<HashSet<String>, String> {
        let mut refs: HashSet<_> = self.current.secret_refs.values().cloned().collect();
        if let File::Current(backup) = read(&self.backup())? {
            refs.extend(backup.secret_refs.into_values());
        }
        Ok(refs)
    }
    pub fn prune_secrets(&mut self) -> Result<(), String> {
        let refs = self.referenced_secrets()?;
        self.secrets
            .as_mut()
            .map_err(|e| e.clone())?
            .retain(|key| refs.contains(key))
    }
}
