use super::TestDir;
use crate::{
    config::{Config, ConfigStore},
    domain::*,
    secrets::{Secrets, mask_secret},
};
use serde_json::{Value, json};
use std::fs;

#[test]
fn v2_config_without_reasoning_effort_loads_without_recovery() {
    let dir = TestDir::new();
    let file = dir.path().join("config.json");
    let mut old = serde_json::to_value(Config::default()).unwrap();
    for provider in old["providers"].as_array_mut().unwrap() {
        provider.as_object_mut().unwrap().remove("reasoningEffort");
    }
    for scenario in old["scenarios"].as_array_mut().unwrap() {
        scenario.as_object_mut().unwrap().remove("reasoningEffort");
    }
    fs::write(&file, old.to_string()).unwrap();

    let store = ConfigStore::open(dir.path());
    assert_eq!(store.health, ConfigHealthStatus::Loaded);
    assert!(!store.paused());
    assert!(
        store
            .current
            .providers
            .iter()
            .all(|p| p.reasoning_effort == ReasoningEffort::None)
    );
    assert!(
        store
            .current
            .scenarios
            .iter()
            .all(|s| s.reasoning_effort.is_none())
    );
}

#[test]
fn settings_transaction_recovers_a_missing_or_invalid_primary() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    assert_eq!(s.health, ConfigHealthStatus::FreshInstall);
    let mut c = s.current.clone();
    c.routing.enable_machine = false;
    c.behavior.theme = ThemeMode::Dark;
    s.commit(c, false).unwrap();
    let previous = s.current.revision;
    let mut c = s.current.clone();
    c.behavior.theme = ThemeMode::Light;
    s.commit(c, false).unwrap();
    assert!(
        s.patched(SettingsPatchDto {
            expected_revision: Some(previous),
            ..Default::default()
        })
        .is_err()
    );
    fs::remove_file(&s.path).unwrap();
    for invalid in [false, true] {
        if invalid {
            fs::write(&s.path, "{oops").unwrap();
        }
        let fixed = ConfigStore::open(dir.path());
        assert_eq!(fixed.health, ConfigHealthStatus::RecoveredFromBackup);
        assert_eq!(fixed.current.behavior.theme, ThemeMode::Dark);
        assert!(!fixed.current.routing.enable_machine);
        assert_eq!(fixed.current.revision, previous);
        assert_eq!(
            ConfigStore::open(dir.path()).health,
            ConfigHealthStatus::Loaded
        );
    }
}
#[test]
fn damaged_and_future_configs_pause_outbound_until_explicit_repair() {
    let dir = TestDir::new();
    let file = dir.path().join("config.json");
    fs::write(dir.path().join("config.json.bak"), "bad").unwrap();
    for (input, health) in [
        ("{", ConfigHealthStatus::Corrupted),
        ("{}", ConfigHealthStatus::Corrupted),
        (
            r#"{"schema_version":3}"#,
            ConfigHealthStatus::UnsupportedFutureVersion,
        ),
        (
            r#"{"schemaVersion":500}"#,
            ConfigHealthStatus::UnsupportedFutureVersion,
        ),
    ] {
        fs::write(&file, input).unwrap();
        let mut s = ConfigStore::open(dir.path());
        assert_eq!(s.health, health);
        assert!(s.preferences().cloud_paused_reason.is_some());
        let mut c = s.current.clone();
        c.behavior.theme = ThemeMode::Dark;
        s.commit(c, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), input);
        let s = ConfigStore::open(dir.path());
        assert!(s.paused());
        assert_eq!(s.current.behavior.theme, ThemeMode::Dark);
    }
    let mut s = ConfigStore::open(dir.path());
    let c = s.imported(&s.export().unwrap()).unwrap();
    s.commit(c, true).unwrap();
    assert!(!ConfigStore::open(dir.path()).paused());
    assert!(!dir.path().join("recovery-preferences.json").exists());
}
#[test]
fn failed_save_and_invalid_patch_do_not_advance_revision() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    s.commit(s.current.clone(), false).unwrap();
    let old = s.current.revision;
    let path = s.path.clone();
    let old_raw = fs::read(&path).unwrap();
    let mut c = s.current.clone();
    c.shortcuts.triple_copy_window_ms = 12;
    assert!(s.commit(c, false).is_err());
    let blocker = dir.path().join("not-a-directory");
    fs::write(&blocker, b"x").unwrap();
    s.path = blocker.join("config.json");
    assert!(s.commit(s.current.clone(), false).is_err());
    assert_eq!(s.current.revision, old);
    assert_eq!(fs::read(path).unwrap(), old_raw);
}
#[cfg(windows)]
#[test]
fn dpapi_restart_round_trip_mask_and_delete() {
    let dir = TestDir::new();
    let key = "sk-offline-test-4f9a";
    let mut store = Secrets::open(dir.path()).unwrap();
    store.set_secret("provider", key).unwrap();
    drop(store);
    let mut store = Secrets::open(dir.path()).unwrap();
    assert!(store.has_secret("provider"));
    assert_eq!(store.get_secret("provider").unwrap().as_deref(), Some(key));
    assert_eq!(store.mask("provider").as_deref(), Some("sk-•••4f9a"));
    assert!(
        !fs::read_to_string(dir.path().join("secrets.dpapi.json"))
            .unwrap()
            .contains(key)
    );
    store.delete_secret("provider").unwrap();
    assert_eq!(store.get_secret("provider").unwrap(), None);
}
#[test]
fn proxy_credentials_are_rejected_in_every_mode_and_scrubbed_from_exports() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    for mode in [ProxyMode::Manual, ProxyMode::System, ProxyMode::Direct] {
        for (raw, exported) in [
            (
                "http://proxy-user:private-value@proxy.example:3128",
                "http://proxy.example:3128/",
            ),
            (
                "http://:private-value@proxy.example",
                "http://proxy.example/",
            ),
            (
                "socks5://proxy-user@proxy.example:1080",
                "socks5://proxy.example:1080",
            ),
            ("ftp://proxy-user:private-value@proxy.example", ""),
            ("not a URL with private-value", ""),
            ("https://proxy.example?auth=private-value", ""),
        ] {
            let behavior = BehaviorConfigDto {
                proxy_mode: mode,
                manual_proxy_url: raw.into(),
                ..Default::default()
            };
            assert!(
                s.patched(SettingsPatchDto {
                    behavior: Some(behavior.clone()),
                    ..Default::default()
                })
                .is_err()
            );
            // 模拟升级前保存在非手动模式下的值，直接验证导出边界。
            s.current.behavior = behavior;
            let portable = s.export().unwrap();
            assert!(!portable.contains("private-value") && !portable.contains("proxy-user"));
            let mut v: Value = serde_json::from_str(&portable).unwrap();
            assert_eq!(v["behavior"]["manualProxyUrl"], exported);
            v["behavior"]["manualProxyUrl"] = raw.into();
            assert!(s.imported(&v.to_string()).is_err());
        }
        s.current.behavior.manual_proxy_url = "http://localhost:3128".into();
        assert!(s.patched(SettingsPatchDto::default()).is_ok());
        let v: Value = serde_json::from_str(&s.export().unwrap()).unwrap();
        assert_eq!(v["behavior"]["manualProxyUrl"], "http://localhost:3128");
        s.current.behavior.manual_proxy_url.clear();
        assert_eq!(
            s.patched(SettingsPatchDto::default()).is_ok(),
            mode != ProxyMode::Manual
        );
    }
}

#[cfg(windows)]
#[test]
fn rotated_dpapi_key_is_decryptable_after_restart_and_backup_recovery() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    let provider = s.current.providers[0].clone();
    for key in ["old-offline-key", "new-offline-key"] {
        s.upsert(ProviderInputDto {
            provider: provider.clone(),
            secret_action: SecretAction::Set,
            secret_value: Some(key.into()),
        })
        .unwrap();
    }
    s.prune_secrets().unwrap();
    drop(s);
    let s = ConfigStore::open(dir.path());
    assert_eq!(s.health, ConfigHealthStatus::Loaded);
    assert_eq!(
        s.secret(&provider.id).unwrap().as_deref(),
        Some("new-offline-key")
    );
    fs::write(&s.path, b"{").unwrap();
    drop(s);
    let recovered = ConfigStore::open(dir.path());
    assert_eq!(recovered.health, ConfigHealthStatus::RecoveredFromBackup);
    assert_eq!(
        recovered.secret(&provider.id).unwrap().as_deref(),
        Some("old-offline-key")
    );
}

#[test]
fn pruning_and_explicit_revocation_respect_both_config_generations() {
    for (delete, paused) in [(false, false), (true, false), (false, true)] {
        let dir = TestDir::new();
        let mut primary = serde_json::to_value(crate::config::Config::default()).unwrap();
        primary["secretRefs"] = json!({"qwen": "other"});
        let mut backup = primary.clone();
        backup["secretRefs"]["openai"] = "previous".into();
        if !delete {
            primary["secretRefs"]["openai"] = "current".into();
        }
        let bak = dir.path().join("config.json.bak");
        let main = dir.path().join("config.json");
        let active_path = if paused {
            fs::write(&main, r#"{"schema_version":3}"#).unwrap();
            dir.path().join("recovery-preferences.json")
        } else {
            main.clone()
        };
        fs::write(&active_path, primary.to_string()).unwrap();
        fs::write(&bak, backup.to_string()).unwrap();
        let mut entries = json!({});
        for key in ["current", "previous", "other", "orphan"] {
            entries[key] = json!({ "cipher": "fixture", "mask": "•••" });
        }
        fs::write(dir.path().join("secrets.dpapi.json"), entries.to_string()).unwrap();
        let mut s = ConfigStore::open(dir.path());
        let vault = || Secrets::open(dir.path()).unwrap();
        assert_eq!(s.paused(), paused);
        assert!(vault().has_secret("previous"));
        assert_eq!(vault().has_secret("current"), !delete);
        assert_eq!(vault().has_secret("orphan"), paused);

        if delete {
            s.delete_provider("openai").unwrap();
        } else {
            s.upsert(ProviderInputDto {
                provider: s.current.providers[0].clone(),
                secret_action: SecretAction::Clear,
                secret_value: None,
            })
            .unwrap();
        }
        for path in [&active_path, &bak] {
            let config: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert!(config["secretRefs"].get("openai").is_none());
            assert_eq!(config["secretRefs"]["qwen"], "other");
        }
        assert!(!vault().has_secret("previous") && !vault().has_secret("current"));
        assert!(vault().has_secret("other"));
        if paused {
            assert_eq!(
                fs::read_to_string(&main).unwrap(),
                r#"{"schema_version":3}"#
            );
            assert!(vault().has_secret("orphan"));
        }
        fs::write(&s.path, b"{").unwrap();
        let restored = ConfigStore::open(dir.path());
        assert_eq!(restored.health, ConfigHealthStatus::RecoveredFromBackup);
        assert_eq!(restored.secret("openai").unwrap(), None);
        assert!(vault().has_secret("other"));
    }
}

#[test]
fn masks_do_not_reveal_short_secrets() {
    assert_eq!(mask_secret("sk-1"), "sk-•••");
    assert_eq!(mask_secret("1234"), "•••");
    assert_eq!(mask_secret("sk-example4f9a"), "sk-•••4f9a");
}
#[cfg(windows)]
#[test]
fn legacy_key_migrates_before_plaintext_and_backups_are_replaced() {
    let dir = TestDir::new();
    let key = "sk-legacy-only-4f9a";
    let data=json!({"api_key":key,"api_base":"https://example.org/v1","model":"local-model","temperature":0.7,"system_prompt":"keep my prompt",
        "enable_machine":false,"theme":"dark","snip_hotkey":"Ctrl+F2"}).to_string();
    for name in ["config.json", "config.json.bak", "config.json.tmp"] {
        fs::write(dir.path().join(name), &data).unwrap();
    }
    let mut s = ConfigStore::open(dir.path());
    assert_eq!(s.health, ConfigHealthStatus::Loaded, "{:?}", s.message);
    assert_eq!(s.current.providers.len(), 1);
    assert_eq!(s.current.scenarios[0].system_prompt, "keep my prompt");
    assert_eq!(s.current.providers[0].temperature, 0.7);
    assert_eq!(s.current.routing.text_model, "local-model");
    assert!(!s.current.routing.enable_machine);
    assert_eq!(s.current.shortcuts.snip_hotkey, "Ctrl+F2");
    assert_eq!(s.current.behavior.theme, ThemeMode::Dark);
    assert_eq!(s.secret("legacy").unwrap().as_deref(), Some(key));
    assert!(s.snapshot().providers[0].has_secret);
    assert_eq!(
        s.snapshot().providers[0].secret_mask.as_deref(),
        Some("sk-•••4f9a")
    );
    for entry in fs::read_dir(dir.path()).unwrap() {
        assert!(
            !fs::read_to_string(entry.unwrap().path())
                .unwrap()
                .contains(key)
        );
    }
    let portable = s.export().unwrap();
    assert!(!portable.contains("secret"));
    assert!(!portable.contains(key));
    assert!(
        !serde_json::to_string(&s.preferences())
            .unwrap()
            .contains(key)
    );
    let safe = s.imported(&portable).unwrap();
    s.commit(safe, true).unwrap();
    assert_eq!(s.secret("legacy").unwrap().as_deref(), Some(key));
    let mut changed: Value = serde_json::from_str(&portable).unwrap();
    changed["providers"][0]["baseUrl"] = "https://other.example/v1".into();
    let cfg = s.imported(&changed.to_string()).unwrap();
    s.commit(cfg, true).unwrap();
    s.prune_secrets().unwrap();
    assert_eq!(s.secret("legacy").unwrap(), None);
}
#[cfg(windows)]
#[test]
fn provider_secret_actions_and_deletion_clean_routes() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    let p = s.current.providers[0].clone();
    for (action, value, expected) in [
        (SecretAction::Set, Some("secret-a"), Some("secret-a")),
        (SecretAction::Keep, None, Some("secret-a")),
        (SecretAction::Set, Some("secret-b"), Some("secret-b")),
        (SecretAction::Clear, None, None),
        (SecretAction::Set, Some("secret-c"), Some("secret-c")),
    ] {
        s.upsert(ProviderInputDto {
            provider: p.clone(),
            secret_action: action,
            secret_value: value.map(str::to_owned),
        })
        .unwrap();
        assert_eq!(s.secret(&p.id).unwrap().as_deref(), expected);
    }
    let mut c = s.current.clone();
    c.routing.text_provider_id = Some(p.id.clone());
    c.routing.vision_provider_id = Some(p.id.clone());
    s.commit(c, false).unwrap();
    s.delete_provider(&p.id).unwrap();
    assert_eq!(s.current.routing.text_provider_id, None);
    assert_eq!(s.current.routing.vision_provider_id, None);
    assert_eq!(s.secret(&p.id).unwrap(), None);
    assert_eq!(
        fs::read_to_string(dir.path().join("secrets.dpapi.json")).unwrap(),
        "{}"
    );
}

#[test]
fn legacy_missing_primary_without_a_key_migrates_from_backup() {
    let dir = TestDir::new();
    fs::write(dir.path().join("config.json.bak"),r#"{"theme":"dark","api_base":"","model":"","enable_machine":false,"system_prompt":"my prompt","temperature":0.9,"snip_hotkey":""}"#).unwrap();
    let s = ConfigStore::open(dir.path());
    assert_eq!(s.health, ConfigHealthStatus::RecoveredFromBackup);
    assert_eq!(s.current.scenarios[0].temperature, Some(0.9));
    assert_eq!(s.current.scenarios[0].system_prompt, "my prompt");
    assert!(!s.current.routing.enable_machine);
    assert_eq!(s.current.shortcuts.snip_hotkey, "");
    assert!(!fs::read_to_string(s.path).unwrap().contains("api_key"));
    assert!(!dir.path().join("secrets.dpapi.json").exists());
}
#[test]
fn unavailable_vault_preserves_legacy_primary_and_pauses_cloud() {
    let dir = TestDir::new();
    let legacy = r#"{"api_key":"offline-placeholder","enable_machine":false}"#;
    let file = dir.path().join("config.json");
    fs::write(&file, legacy).unwrap();
    fs::write(
        dir.path().join("secrets.dpapi.json"),
        "broken encrypted store",
    )
    .unwrap();
    let s = ConfigStore::open(dir.path());
    assert!(s.paused());
    assert!(s.preferences().cloud_paused_reason.is_some());
    assert_eq!(fs::read_to_string(file).unwrap(), legacy);
    assert!(!s.export().unwrap().contains("offline-placeholder"));
}

#[test]
fn vision_requires_an_explicit_binding_and_deleting_it_only_disables_vision() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    s.current.routing.text_provider_id = Some("qwen".into());
    s.current.routing.text_model = "qwen3.5-plus".into();
    s.current.routing.vision_provider_id = None;
    s.current.routing.vision_model = "qwen-vl-max".into();
    let route = |s: &ConfigStore, image| {
        let (p, m) = s.current.route(image);
        (p.map(|p| p.id.clone()), m)
    };
    assert_eq!(route(&s, true), (None, String::new()));
    s.current.routing.vision_provider_id = s.current.routing.text_provider_id.clone();
    assert_eq!(route(&s, true), (Some("qwen".into()), "qwen-vl-max".into()));

    s.current.routing.vision_provider_id = Some("ollama".into());
    s.current.routing.vision_model.clear();
    s.commit(s.current.clone(), false).unwrap();
    assert_eq!(route(&s, true), (Some("ollama".into()), "qwen3:8b".into()));
    s.delete_provider("ollama").unwrap();
    let s = ConfigStore::open(dir.path());
    assert_eq!(route(&s, true), (None, String::new()));
    assert_eq!(
        route(&s, false),
        (Some("qwen".into()), "qwen3.5-plus".into())
    );
}

#[test]
fn updating_provider_default_model_syncs_routes_following_previous_default_only() {
    let dir = TestDir::new();
    let mut s = ConfigStore::open(dir.path());
    let mut c = s.current.clone();
    c.routing.text_provider_id = Some("qwen".into());
    c.routing.text_model = "qwen3.5-plus".into();
    c.routing.vision_provider_id = Some("qwen".into());
    c.routing.vision_model = "qwen-vl-max".into();
    s.commit(c, false).unwrap();

    let mut qwen = s
        .current
        .providers
        .iter()
        .find(|p| p.id == "qwen")
        .unwrap()
        .clone();
    qwen.default_model = "qwen3.6-plus".into();
    s.upsert(ProviderInputDto {
        provider: qwen,
        secret_action: SecretAction::Keep,
        secret_value: None,
    })
    .unwrap();
    assert_eq!(s.current.routing.text_model, "qwen3.6-plus");
    assert_eq!(s.current.routing.vision_model, "qwen-vl-max");

    let mut c = s.current.clone();
    c.routing.text_provider_id = Some("ollama".into());
    c.routing.text_model = "qwen3:8b".into();
    c.routing.vision_provider_id = Some("ollama".into());
    c.routing.vision_model = String::new();
    s.commit(c, false).unwrap();

    let mut ollama = s
        .current
        .providers
        .iter()
        .find(|p| p.id == "ollama")
        .unwrap()
        .clone();
    ollama.default_model = "qwen3:14b".into();
    s.upsert(ProviderInputDto {
        provider: ollama,
        secret_action: SecretAction::Keep,
        secret_value: None,
    })
    .unwrap();
    assert_eq!(s.current.routing.text_model, "qwen3:14b");
    assert_eq!(s.current.routing.vision_model, "");
    assert_eq!(s.current.route(true).1, "qwen3:14b");
}
