use crate::{
    domain::LanguageCode,
    transport::{self, Failure, Transport},
};
use reqwest::Url;
use serde_json::Value;
use std::ops::Range;
use tokio_util::sync::CancellationToken;

const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36 Edg/131.0";
const EDGE_MAX_ITEMS: usize = 100;
const EDGE_MAX_CHARS: usize = 4800;
const GOOGLE_MAX_ITEMS: usize = 25;
const GOOGLE_MAX_CHARS: usize = 3200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineOutput {
    pub text: String,
    pub label: &'static str,
}

pub struct Machine {
    edge: Url,
    google: Url,
}
impl Default for Machine {
    fn default() -> Self {
        Self::new(
            Url::parse(
                "https://edge.microsoft.com/translate/translatetext?from=&isEnterpriseClient=false",
            )
            .unwrap(),
            Url::parse(
                "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&dt=t",
            )
            .unwrap(),
        )
    }
}
impl Machine {
    pub fn new(edge: Url, google: Url) -> Self {
        Self { edge, google }
    }

    pub async fn translate(
        &self,
        http: &Transport,
        text: &str,
        target: LanguageCode,
        token: &CancellationToken,
    ) -> Result<MachineOutput, Failure> {
        if target == LanguageCode::Auto {
            return Err(Failure::config("未决议机翻目标语言"));
        }
        let spans = extract_spans(text);
        if spans.is_empty() {
            return Ok(MachineOutput {
                text: text.to_owned(),
                label: "微软翻译",
            });
        }
        match self.edge_translate(http, text, &spans, target, token).await {
            Ok(translated) => Ok(MachineOutput {
                text: translated,
                label: "微软翻译",
            }),
            Err(edge_err) if edge_err.code == "cancelled" || token.is_cancelled() => Err(edge_err),
            Err(edge_err) => {
                // 主通道异常时自动回退至 Google GTX，代理环境下可无缝保障机翻可用性。
                match self
                    .google_translate(http, text, &spans, target, token)
                    .await
                {
                    Ok(translated) => Ok(MachineOutput {
                        text: translated,
                        label: "Google 翻译",
                    }),
                    Err(google_err) if google_err.code == "cancelled" || token.is_cancelled() => {
                        Err(google_err)
                    }
                    Err(google_err) => Err(Failure {
                        stage: edge_err.stage,
                        code: edge_err.code,
                        message: format!(
                            "微软翻译失败（{}）；Google 兜底失败（{}）",
                            edge_err.message, google_err.message
                        ),
                    }),
                }
            }
        }
    }

    async fn edge_translate(
        &self,
        http: &Transport,
        text: &str,
        spans: &[Range<usize>],
        target: LanguageCode,
        token: &CancellationToken,
    ) -> Result<String, Failure> {
        let to = match target {
            LanguageCode::ZhCn => "zh-Hans",
            LanguageCode::ZhTw => "zh-Hant",
            LanguageCode::Auto => return Err(Failure::config("未决议机翻目标语言")),
            l => l.as_str(),
        };
        let mut result = String::with_capacity(text.len());
        let mut copied = 0;
        for group in batch_spans(text, spans, EDGE_MAX_ITEMS, EDGE_MAX_CHARS) {
            let body: Vec<&str> = group.iter().map(|r| &text[r.clone()]).collect();
            let mut url = self.edge.clone();
            url.query_pairs_mut().append_pair("to", to);
            let req = http
                .client(&url)
                .post(url)
                .header("user-agent", AGENT)
                .json(&body);
            let response = transport::send(req, token).await?;
            let translated =
                transport::read_body(response, token, transport::BODY_LIMIT, false).await?;
            let rows: Vec<Value> = serde_json::from_slice(&translated)
                .map_err(|_| Failure::response("微软翻译响应格式错误"))?;
            if rows.len() != group.len() {
                return Err(Failure::response("微软翻译段落数量不一致"));
            }
            for (r, row) in group.iter().zip(rows) {
                let value = row["translations"][0]["text"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| Failure::response("微软翻译缺少译文"))?;
                result.push_str(&text[copied..r.start]);
                result.push_str(value);
                copied = r.end;
            }
        }
        result.push_str(&text[copied..]);
        Ok(result)
    }

    async fn google_translate(
        &self,
        http: &Transport,
        text: &str,
        spans: &[Range<usize>],
        target: LanguageCode,
        token: &CancellationToken,
    ) -> Result<String, Failure> {
        let tl = match target {
            LanguageCode::ZhCn => "zh-CN",
            LanguageCode::ZhTw => "zh-TW",
            LanguageCode::Auto => return Err(Failure::config("未决议机翻目标语言")),
            l => l.as_str(),
        };
        let mut result = String::with_capacity(text.len());
        let mut copied = 0;
        for group in batch_spans(text, spans, GOOGLE_MAX_ITEMS, GOOGLE_MAX_CHARS) {
            let joined = group
                .iter()
                .map(|r| &text[r.clone()])
                .collect::<Vec<_>>()
                .join("\n");
            let mut url = self.google.clone();
            url.query_pairs_mut().append_pair("tl", tl);
            let req = http
                .client(&url)
                .post(url)
                .header("user-agent", AGENT)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(form_encode_query(&joined));
            let response = transport::send(req, token).await?;
            let payload =
                transport::read_body(response, token, transport::BODY_LIMIT, false).await?;
            let root: Value = serde_json::from_slice(&payload)
                .map_err(|_| Failure::response("Google 翻译响应格式错误"))?;
            let segments = root
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_array())
                .ok_or_else(|| Failure::response("Google 翻译响应缺少译文分段"))?;
            let mut translated = String::new();
            for seg in segments {
                if let Some(piece) = seg
                    .as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_str())
                {
                    translated.push_str(piece);
                }
            }
            if translated.trim().is_empty() {
                return Err(Failure::response("Google 翻译缺少译文"));
            }
            if group.len() == 1 {
                let r = &group[0];
                result.push_str(&text[copied..r.start]);
                result.push_str(translated.trim());
                copied = r.end;
            } else {
                let normalized = translated.replace("\r\n", "\n");
                let lines: Vec<&str> = normalized.split('\n').collect();
                if lines.len() == group.len() && lines.iter().all(|l| !l.trim().is_empty()) {
                    for (r, line) in group.iter().zip(lines) {
                        result.push_str(&text[copied..r.start]);
                        result.push_str(line.trim());
                        copied = r.end;
                    }
                } else {
                    let first = &group[0];
                    let last = group.last().unwrap();
                    result.push_str(&text[copied..first.start]);
                    result.push_str(translated.trim());
                    copied = last.end;
                }
            }
        }
        result.push_str(&text[copied..]);
        Ok(result)
    }
}

/// 用原文中的字节区间回填，保留 CR/LF/CRLF、行首缩进与行尾空白。
fn extract_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let part = line.trim();
        if !part.is_empty() {
            let start = offset + line.len() - line.trim_start().len();
            spans.push(start..start + part.len());
        }
        offset += line.len();
    }
    spans
}

fn batch_spans<'a>(
    text: &str,
    spans: &'a [Range<usize>],
    max_items: usize,
    max_chars: usize,
) -> Vec<&'a [Range<usize>]> {
    let mut groups = Vec::new();
    let mut start = 0;
    while start < spans.len() {
        let mut end = start;
        let mut chars = 0;
        while end < spans.len() && end - start < max_items {
            let len = text[spans[end].clone()].chars().count();
            if end > start && chars + len > max_chars {
                break;
            }
            chars += len;
            end += 1;
        }
        groups.push(&spans[start..end]);
        start = end;
    }
    groups
}

fn form_encode_query(q: &str) -> String {
    let mut u = Url::parse("https://example.invalid").unwrap();
    u.query_pairs_mut().append_pair("q", q);
    u.query().unwrap_or_default().to_owned()
}
