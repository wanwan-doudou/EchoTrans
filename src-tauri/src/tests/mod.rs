mod config;
mod http;
mod pipeline;
mod session;
mod storage;

use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;
pub(super) struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-data")
            .join(Uuid::new_v4().to_string());
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn language_routing_and_unicode_truncation_preserve_layout() {
    use crate::{domain::LanguageCode::*, language::*};
    for (s, expected) in [
        ("取扱説明書", Ja),
        ("漢字の文章", Ja),
        ("カタカナ", Ja),
        ("한글 漢字", Ko),
        ("Привет", Ru),
        ("繁體中文說明", ZhTw),
        ("简体中文教程 API", ZhCn),
        ("English technical documentation 中文", En),
        ("bonjour", Fr),
        ("gracias", Es),
        ("guten Tag", De),
    ] {
        assert_eq!(detect(s), expected, "{s}");
    }
    assert_eq!(target(ZhTw, Auto), En);
    assert_eq!(target(Ja, Auto), ZhCn);
    for l in [ZhCn, ZhTw, En, Ja, Ko, Fr, De, Es, Ru] {
        assert_eq!(target(En, l), l);
    }
    let layout = "\t  hello\r\n\n  word  \n";
    let t = prepare(layout.into(), Auto).unwrap();
    assert_eq!(t.text, layout);
    assert!(!t.truncated);
    let t = prepare("😀".repeat(TEXT_LIMIT + 3), Ja).unwrap();
    assert!(t.truncated);
    assert_eq!(t.original_count, TEXT_LIMIT + 3);
    assert_eq!(t.text.chars().count(), TEXT_LIMIT);
    assert_eq!(t.target, Ja);
}
#[test]
fn normalized_crop_intersects_half_open_physical_frame() {
    use crate::platform::snip::Rect;
    let crop = |x, y, w, h| Rect { x, y, w, h }.pixels(100, 80);
    assert_eq!(crop(-0.1, 0.125, 0.155, 0.125).unwrap(), (0, 10, 6, 10));
    assert_eq!(crop(0.25, 0.5, 1.0, 1.0).unwrap(), (25, 40, 75, 40));
    assert_eq!(crop(0.101, 0.126, 0.20, 0.1).unwrap(), (10, 10, 21, 9));
    for r in [
        (0., 0., 0.01, 1.),
        (1.2, 0., 1., 1.),
        (f64::NAN, 0., 1., 1.),
        (0., 0., -1., 1.),
    ] {
        assert!(crop(r.0, r.1, r.2, r.3).is_err());
    }
}
#[test]
fn screenshot_preview_and_model_payload_have_separate_bounds() {
    use crate::platform::snip::{decode, prepare_image};
    use image::{DynamicImage, GenericImageView};
    let (image, preview) = prepare_image(DynamicImage::new_rgba8(2200, 440)).unwrap();
    assert_eq!(
        decode(&image.data, &image.mime).unwrap().dimensions(),
        (2048, 410)
    );
    assert_eq!(
        decode(
            preview.strip_prefix("data:image/jpeg;base64,").unwrap(),
            "image/jpeg"
        )
        .unwrap()
        .width(),
        480
    );
    assert!(decode(&image.data, "image/jpeg").is_err());
    assert!(decode("not-base64", "image/png").is_err());
}
