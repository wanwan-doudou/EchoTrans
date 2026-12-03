use super::TestDir;
use crate::{domain::*, storage::*};
fn item(id: &str, source: &str) -> HistoryItemDto {
    HistoryItemDto {
        id: id.into(),
        created_at_ms: now_ms(),
        source_kind: SourceKind::Workbench,
        source_text: source.into(),
        detected_lang: LanguageCode::En,
        target_lang: LanguageCode::ZhCn,
        scenario_id: "translate".into(),
        scenario_name: "翻译".into(),
        mt_text: Some("机器翻译".into()),
        ai_text: "answer 100%_".into(),
        reasoning_text: None,
        provider_name: "p".into(),
        model_id: "model".into(),
        latency_ms: Some(11),
        starred: false,
        tags: vec![],
    }
}
fn cache() -> Cached {
    Cached {
        detected_lang: None,
        text: "answer".into(),
        reasoning: String::new(),
        machine: None,
    }
}
#[test]
fn sqlite_fts_short_cjk_pagination_and_literal_queries() {
    let dir = TestDir::new();
    let path = dir.path().join("history.db");
    let db = Storage::open(&path, false, 0).unwrap();
    db.record(&item("1", "dictionary 蝴蝶与猫"), None, db.access())
        .unwrap();
    db.record(&item("2", "other words"), None, db.access())
        .unwrap();
    for query in ["dictionary", "ction", "蝴蝶与", "猫", "蝴蝶", "蝶与", "%_"] {
        let page = db
            .query(&HistoryQueryDto {
                query: Some(query.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, if query == "%_" { 2 } else { 1 }, "{query}");
    }
    db.star("1", true).unwrap();
    let page = db
        .query(&HistoryQueryDto {
            starred_only: Some(true),
            source_kind: Some(SourceKind::Workbench),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.starred_total, 1);
    assert!(page.items[0].starred);
    let page = db
        .query(&HistoryQueryDto {
            limit: Some(1),
            offset: Some(1),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((page.total, page.items.len()), (2, 1));
    let exported: Vec<HistoryItemDto> =
        serde_json::from_str(&db.export(ExportFormat::Json, true).unwrap()).unwrap();
    assert_eq!(exported.len(), 1);
    assert!(
        db.export(ExportFormat::Markdown, true)
            .unwrap()
            .contains("dictionary")
    );
    db.star("1", false).unwrap();
    db.delete("1").unwrap();
    assert_eq!(
        db.query(&HistoryQueryDto {
            query: Some("dictionary".into()),
            ..Default::default()
        })
        .unwrap()
        .total,
        0
    );
    drop(db);
    assert_eq!(
        Storage::open(&path, false, 0).unwrap().counts().unwrap(),
        (1, 0)
    );
}
#[test]
fn cache_privacy_and_clear_epoch_survive_running_tasks() {
    let dir = TestDir::new();
    let path = dir.path().join("data.db");
    let db = Storage::open(&path, false, 0).unwrap();
    let original = db.access();
    db.record(&item("s", "starred"), Some(("k", cache())), original)
        .unwrap();
    db.star("s", true).unwrap();
    assert!(db.lookup("k", original, false).unwrap().is_some());
    assert!(db.lookup("k", original, true).unwrap().is_none());
    db.set_private(true).unwrap();
    let private = db.access();
    assert!(db.lookup("k", private, false).unwrap().is_none());
    assert!(
        !db.record(
            &item("n", "secret phrase"),
            Some(("private", cache())),
            private
        )
        .unwrap()
    );
    assert!(!db.record(&item("old", "old"), None, original).unwrap());
    db.set_private(false).unwrap();
    assert!(
        !db.record(&item("n", "secret phrase"), None, private)
            .unwrap()
    );
    let before = db.access();
    db.record(&item("2", "discard"), None, before).unwrap();
    db.clear(false).unwrap();
    assert_eq!(db.counts().unwrap(), (1, 0));
    assert!(
        !db.record(&item("late", "late"), Some(("stale", cache())), before)
            .unwrap()
    );
    db.clear(true).unwrap();
    assert_eq!(db.counts().unwrap(), (0, 0));
    let wal = path.with_file_name("data.db-wal");
    assert_eq!(std::fs::metadata(wal).unwrap().len(), 0);
    assert!(
        !std::fs::read(path)
            .unwrap()
            .windows(13)
            .any(|v| v == b"secret phrase")
    );
}
#[test]
fn retention_removes_expired_unstarred_rows_and_cache() {
    let dir = TestDir::new();
    let path = dir.path().join("history.db");
    let db = Storage::open(&path, false, 0).unwrap();
    let mut stale = item("old", "stale");
    stale.created_at_ms = 1;
    db.record(&stale, Some(("old", cache())), db.access())
        .unwrap();
    stale.id = "keep".into();
    stale.starred = true;
    db.record(&stale, None, db.access()).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("UPDATE translation_cache SET created=1", [])
        .unwrap();
    db.prune(90).unwrap();
    assert_eq!(db.counts().unwrap(), (1, 0));
    assert_eq!(db.query(&Default::default()).unwrap().items[0].id, "keep");
}
#[test]
fn cache_key_includes_every_routing_input_and_unambiguous_boundaries() {
    let p = provider_presets().remove(0);
    let other = provider_presets().remove(1);
    let key = CacheKey {
        source: "ab",
        kind: SourceKind::Selection,
        target: LanguageCode::Ja,
        scenario: "c",
        provider: &p,
        reasoning_effort: ReasoningEffort::None,
        model: "m",
        prompt: "p",
        temperature: 0.3,
        machine: true,
    };
    let base = key.hash();
    for different in [
        CacheKey {
            source: "a",
            scenario: "bc",
            ..key
        },
        CacheKey {
            kind: SourceKind::Clipboard,
            ..key
        },
        CacheKey {
            target: LanguageCode::Ko,
            ..key
        },
        CacheKey {
            scenario: "polish",
            ..key
        },
        CacheKey {
            provider: &other,
            ..key
        },
        CacheKey { model: "m2", ..key },
        CacheKey {
            reasoning_effort: ReasoningEffort::Low,
            ..key
        },
        CacheKey {
            prompt: "new",
            ..key
        },
        CacheKey {
            temperature: 0.5,
            ..key
        },
        CacheKey {
            machine: false,
            ..key
        },
    ] {
        assert_ne!(base, different.hash());
    }
}

#[test]
fn fresh_incognito_creates_no_database_wal_or_fts_files() {
    let dir = TestDir::new();
    let path = dir.path().join("private.db");
    let db = Storage::open(&path, true, 90).unwrap();
    assert!(
        !db.record(
            &item("hidden", "do not persist"),
            Some(("k", cache())),
            db.access()
        )
        .unwrap()
    );
    assert!(db.lookup("k", db.access(), false).unwrap().is_none());
    assert_eq!(db.query(&Default::default()).unwrap().total, 0);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    db.set_private(false).unwrap();
    assert!(path.exists());
    assert_eq!(db.counts().unwrap(), (0, 0));
}
