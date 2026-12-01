use super::*;
struct Keys {
    state: Keyboard,
    b: Bindings,
    start: Instant,
    seq: u32,
}
impl Keys {
    fn new() -> Self {
        Self {
            state: Default::default(),
            b: Bindings::parse(&ShortcutsConfigDto::default()).unwrap(),
            start: Instant::now(),
            seq: 11,
        }
    }
    fn key(&mut self, key: Key, press: bool, ms: u64) -> Option<Trigger> {
        self.state.event(
            key,
            press,
            self.start + Duration::from_millis(ms),
            &self.b,
            || self.seq,
        )
    }
    fn tap(&mut self, ms: u64) -> Option<Trigger> {
        assert!(self.key(Key::KeyC, true, ms).is_none());
        self.key(Key::KeyC, false, ms + 1)
    }
}
#[test]
fn all_supported_keys_meta_space_and_duplicate_bindings() {
    for key in ('A'..='Z').chain('0'..='9') {
        assert!(chord(&format!("Ctrl+{key}")).unwrap().is_some());
    }
    for f in 1..=12 {
        assert!(chord(&format!("Alt+F{f}")).unwrap().is_some());
    }
    assert_eq!(
        chord("Meta + Shift + space").unwrap(),
        Some(Chord {
            mods: 12,
            key: Key::Space
        })
    );
    for invalid in [
        "F13",
        "Ctrl+F13",
        "Ctrl+Ctrl+S",
        "Ctrl+",
        "Alt+W+X",
        "X",
        "Ctrl++S",
    ] {
        assert!(chord(invalid).is_err(), "{invalid}");
    }
    assert_eq!(chord("").unwrap(), None);
    assert!(
        Bindings::parse(&ShortcutsConfigDto {
            workbench_hotkey: "alt+w".into(),
            ..Default::default()
        })
        .is_err()
    );
}
#[test]
fn modifier_sides_release_independently() {
    for (left, right, mod_name) in [
        (Key::ControlLeft, Key::ControlRight, "Ctrl"),
        (Key::ShiftLeft, Key::ShiftRight, "Shift"),
        (Key::Alt, Key::AltGr, "Alt"),
        (Key::MetaLeft, Key::MetaRight, "Meta"),
    ] {
        let mut k = Keys::new();
        k.b.snip = chord(&format!("{mod_name}+Space")).unwrap();
        k.key(left, true, 0);
        k.key(right, true, 1);
        k.key(left, false, 2);
        assert_eq!(k.key(Key::Space, true, 3), Some(Trigger::Snip));
        assert_eq!(k.key(Key::Space, true, 4), None);
        k.key(Key::Space, false, 5);
        k.key(right, false, 6);
        assert_eq!(k.key(Key::Space, true, 7), None);
    }
}
#[test]
fn triple_copy_requires_complete_cycles_within_the_window() {
    let mut k = Keys::new();
    k.key(Key::ControlLeft, true, 0);
    assert_eq!(k.key(Key::KeyC, true, 4), None);
    k.seq = 12;
    assert_eq!(k.key(Key::KeyC, false, 5), None);
    assert_eq!(k.tap(250), None);
    k.seq = 13;
    assert_eq!(
        k.tap(604),
        Some(Trigger::Selection {
            baseline_seq: 11,
            deadline: k.start + Duration::from_millis(605) + COPY_UPDATE_WINDOW,
        })
    );
    assert_eq!(k.tap(900), None);
    assert_eq!(k.tap(1250), None);
    k.seq = 21;
    assert_eq!(k.tap(1501), None);
    assert_eq!(k.tap(1521), None);
    assert!(matches!(
        k.tap(1541),
        Some(Trigger::Selection {
            baseline_seq: 21,
            ..
        })
    ));
}

#[test]
fn triple_copy_without_a_new_external_sequence_never_reads_text_for_translation() {
    let mut k = Keys::new();
    k.key(Key::ControlLeft, true, 0);
    k.tap(1);
    k.tap(3);
    let Some(Trigger::Selection {
        baseline_seq,
        deadline,
    }) = k.tap(5)
    else {
        panic!("第三次复制应进入新鲜度校验");
    };
    let mut seqs = [0, k.seq, k.seq + 1].into_iter().cycle();
    let result = fresh_selection(
        baseline_seq,
        deadline,
        || seqs.next().unwrap(),
        |s| s == k.seq + 1,
        || panic!("无更新或应用自己的剪贴板不得读取"),
    )
    .unwrap();
    assert_eq!(result, None);
}

#[test]
fn selection_waits_for_a_stable_external_copy_before_submitting() {
    let mut seqs = [9, 10, 11, 12, 12].into_iter();
    let mut texts = ["读取期间被覆盖", "新选区"].into_iter();
    let result = fresh_selection(
        9,
        Instant::now() + COPY_UPDATE_WINDOW,
        || seqs.next().unwrap(),
        |seq| seq == 11,
        || Ok(texts.next().unwrap().into()),
    )
    .unwrap();
    assert_eq!(result, Some((12, "新选区".into())));
}
#[test]
fn repeat_intervening_key_and_missing_releases_reset_state() {
    let mut k = Keys::new();
    k.key(Key::ControlLeft, true, 0);
    k.tap(2);
    k.key(Key::KeyC, true, 50);
    k.key(Key::KeyC, true, 60);
    k.key(Key::KeyC, true, 70);
    assert_eq!(k.key(Key::KeyC, false, 80), None);
    k.tap(90);
    k.tap(100);
    k.key(Key::KeyA, true, 110);
    k.key(Key::KeyA, false, 115);
    assert_eq!(k.tap(120), None);
    k.key(Key::KeyC, true, 130);
    k.key(Key::KeyC, false, 900);
    assert_eq!(k.tap(910), None);
    // 丢失 Ctrl 抬起时，超时后的普通 C 不能继续累计。
    for ms in [4000, 4040, 4080] {
        assert_eq!(k.tap(ms), None);
    }
}
#[test]
fn configurable_shortcuts_and_disabled_triple() {
    let mut k = Keys::new();
    k.b = Bindings::parse(&ShortcutsConfigDto {
        clipboard_hotkey: "Ctrl+F12".into(),
        triple_copy_enabled: false,
        ..Default::default()
    })
    .unwrap();
    k.key(Key::Alt, true, 0);
    assert_eq!(k.key(Key::KeyE, true, 1), Some(Trigger::Workbench));
    k.key(Key::KeyE, false, 2);
    k.key(Key::Alt, false, 3);
    k.key(Key::ControlRight, true, 4);
    assert_eq!(k.key(Key::F12, true, 5), Some(Trigger::Clipboard));
    k.key(Key::F12, false, 6);
    for ms in [10, 20, 30] {
        assert_eq!(k.tap(ms), None);
    }
}

#[test]
fn clipboard_fallback_requires_three_distinct_matching_sequences_and_skips_own_write() {
    let mut c = CopySequence::default();
    let t = Instant::now();
    let window = Duration::from_millis(600);
    let tap = |c: &mut CopySequence, seq, hash: &str, ms| {
        c.observe(seq, hash.into(), t + Duration::from_millis(ms), window)
    };
    assert!(!tap(&mut c, 1, "a", 0));
    assert!(!tap(&mut c, 1, "a", 5));
    assert!(!tap(&mut c, 2, "b", 10));
    assert!(!tap(&mut c, 3, "b", 20));
    c.skip(4);
    assert!(!tap(&mut c, 4, "b", 30));
    assert!(!tap(&mut c, 5, "b", 50));
    assert!(!tap(&mut c, 6, "b", 80));
    assert!(tap(&mut c, 7, "b", 100));
    assert!(!tap(&mut c, 8, "b", 200));
    assert!(!tap(&mut c, 9, "b", 300));
    assert!(!tap(&mut c, 10, "b", 820));
}
