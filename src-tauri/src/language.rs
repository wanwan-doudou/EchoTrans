use crate::domain::LanguageCode;
pub const TEXT_LIMIT: usize = 8000;
pub fn is_han(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{4dbf}'|'\u{4e00}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{3134f}')
}
pub fn detect(s: &str) -> LanguageCode {
    use LanguageCode::*;
    let mut han = 0;
    let mut cyr = 0;
    let mut latin = 0;
    for c in s.chars() {
        match c {
            '\u{3041}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}' | '\u{ff66}'..='\u{ff9d}' => {
                return Ja;
            }
            '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7af}' => {
                return Ko;
            }
            '\u{0400}'..='\u{052f}' => cyr += 1,
            c if is_han(c) => han += 1,
            c if c.is_alphabetic() => latin += 1,
            _ => {}
        }
    }
    if cyr > han && cyr >= latin {
        return Ru;
    }
    if han > 0 && han * 2 >= latin {
        // 纯汉字短语只有存在新字体、国字或日语特征词时才优先归为日语。
        if s.contains([
            '駅', '込', '畑', '峠', '働', '塀', '栃', '円', '図', '気', '読', '発', '広', '関',
            '辺', '仮', '沢', '転', '売', '実', '専', '総', '営', '帰', '択', '続', '観', '訳',
            '雑', '髪', '鉄', '亀',
        ]) || [
            "取扱",
            "株式会社",
            "受付",
            "案内所",
            "申込",
            "乗車",
            "説明書",
            "図書館",
            "手続",
        ]
        .iter()
        .any(|hint| s.contains(hint))
        {
            return Ja;
        }
        if s.chars().any(|c|"體臺灣譯這國門學說書後語裡測試檔開關電腦網頁與時間資訊歡麵風車為發現義實際廣線處會務麼謝愛".contains(c)){return ZhTw;}
        return ZhCn;
    }
    let words = s.to_lowercase();
    let tokens: Vec<_> = words.split(|c: char| !c.is_alphabetic()).collect();
    if words.contains(['ñ', '¿', '¡'])
        || ["hola", "gracias", "español", "buenos"]
            .iter()
            .any(|w| tokens.contains(w))
    {
        Es
    } else if words.contains(['ß', 'ä', 'ö'])
        || ["der", "das", "und", "guten", "danke", "deutsch"]
            .iter()
            .any(|w| tokens.contains(w))
    {
        De
    } else if words.contains(['ç', 'œ', 'è', 'ê', 'à'])
        || ["bonjour", "merci", "français", "avec", "vous"]
            .iter()
            .any(|w| tokens.contains(w))
    {
        Fr
    } else if latin > 0 {
        En
    } else {
        Auto
    }
}
pub fn target(detected: LanguageCode, explicit: LanguageCode) -> LanguageCode {
    if explicit != LanguageCode::Auto {
        return explicit;
    }
    if matches!(detected, LanguageCode::ZhCn | LanguageCode::ZhTw) {
        LanguageCode::En
    } else {
        LanguageCode::ZhCn
    }
}
pub struct TextInput {
    pub text: String,
    pub detected: LanguageCode,
    pub target: LanguageCode,
    pub original_count: usize,
    pub truncated: bool,
}
pub fn prepare(text: String, requested: LanguageCode) -> Result<TextInput, String> {
    if text.trim().is_empty() {
        return Err("原文为空".into());
    }
    let count = text.chars().count();
    let truncated = count > TEXT_LIMIT;
    let value = if truncated {
        text.chars().take(TEXT_LIMIT).collect()
    } else {
        text
    };
    let detected = detect(&value);
    Ok(TextInput {
        text: value,
        detected,
        target: target(detected, requested),
        original_count: count,
        truncated,
    })
}

/// 图像没有本地原文。视觉模型在同一次请求中给出源语标记，标记只在后端消费。
pub struct ImageLanguage {
    first_line: Option<String>,
}
impl ImageLanguage {
    pub fn new(image: bool) -> Self {
        Self {
            first_line: image.then(String::new),
        }
    }
    pub fn consume(&mut self, chunk: &str, eof: bool) -> (Option<LanguageCode>, String) {
        let Some(buf) = &mut self.first_line else {
            return (None, chunk.into());
        };
        buf.push_str(chunk);
        const PREFIX: &str = "[[source:";
        if !eof
            && (PREFIX.starts_with(buf.as_str())
                || (buf.starts_with(PREFIX) && !buf.contains('\n') && buf.len() < 32))
        {
            return (None, String::new());
        }
        let buf = self.first_line.take().unwrap();
        if let Some((line, rest)) = buf.split_once('\n')
            && let Some(code) = line
                .trim_end_matches('\r')
                .strip_prefix(PREFIX)
                .and_then(|s| s.strip_suffix("]]"))
            && let Ok(lang) =
                serde_json::from_value::<LanguageCode>(serde_json::Value::String(code.into()))
        {
            return (Some(lang), rest.into());
        }
        (None, buf)
    }
}
