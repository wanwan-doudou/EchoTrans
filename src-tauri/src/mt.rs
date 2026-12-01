use crate::{
    domain::LanguageCode,
    transport::{self, Failure, Transport},
};
use reqwest::Url;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36 Edg/131.0";
pub struct Machine {
    auth: Url,
    api: Url,
    token: Mutex<Option<(String, Instant)>>,
}
impl Default for Machine {
    fn default() -> Self {
        Self::new(
            Url::parse("https://edge.microsoft.com/translate/auth").unwrap(),
            Url::parse(
                "https://api-edge.cognitive.microsofttranslator.com/translate?api-version=3.0",
            )
            .unwrap(),
        )
    }
}
impl Machine {
    pub fn new(auth: Url, api: Url) -> Self {
        Self {
            auth,
            api,
            token: Mutex::new(None),
        }
    }
    async fn jwt(
        &self,
        http: &Transport,
        token: &CancellationToken,
        rejected: Option<Instant>,
    ) -> Result<(String, Instant), Failure> {
        let mut slot = tokio::select! {biased;_=token.cancelled()=>return Err(Failure::cancelled()),g=self.token.lock()=>g};
        if let Some((key, time)) = &*slot
            && time.elapsed() < Duration::from_secs(480)
            && rejected != Some(*time)
        {
            return Ok((key.clone(), *time));
        }
        let req = http
            .client(&self.auth)
            .get(self.auth.clone())
            .header("user-agent", AGENT);
        let r = transport::send(req, token).await?;
        let bytes = transport::read_body(r, token, 16384, false).await?;
        let value = std::str::from_utf8(&bytes)
            .ok()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Failure::response("机器翻译授权无效"))?
            .to_owned();
        let entry = (value, Instant::now());
        *slot = Some(entry.clone());
        Ok(entry)
    }
    pub async fn translate(
        &self,
        http: &Transport,
        text: &str,
        target: LanguageCode,
        token: &CancellationToken,
    ) -> Result<String, Failure> {
        let to = match target {
            LanguageCode::ZhCn => "zh-Hans",
            LanguageCode::ZhTw => "zh-Hant",
            LanguageCode::Auto => return Err(Failure::config("未决议机翻目标语言")),
            l => l.as_str(),
        };
        // 用原文中的字节区间回填，保留 CR/LF/CRLF、行首缩进与行尾空白。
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
        let mut result = String::new();
        let mut copied = 0;
        for group in spans.chunks(100) {
            let body: Vec<_> = group
                .iter()
                .map(|r| json!({"Text":&text[r.clone()]}))
                .collect();
            let (jwt, issued) = self.jwt(http, token, None).await?;
            let mut url = self.api.clone();
            url.query_pairs_mut().append_pair("to", to);
            let req = |jwt: &str| {
                http.client(&url)
                    .post(url.clone())
                    .header("user-agent", AGENT)
                    .bearer_auth(jwt)
                    .json(&body)
            };
            let response = match transport::send(req(&jwt), token).await {
                Err(e) if e.code == "auth" => {
                    let (refreshed, _) = self.jwt(http, token, Some(issued)).await?;
                    transport::send(req(&refreshed), token).await?
                }
                result => result?,
            };
            let translated =
                transport::read_body(response, token, transport::BODY_LIMIT, false).await?;
            let rows: Vec<Value> = serde_json::from_slice(&translated)
                .map_err(|_| Failure::response("机器翻译响应格式错误"))?;
            if rows.len() != group.len() {
                return Err(Failure::response("机器翻译段落数量不一致"));
            }
            for (r, row) in group.iter().zip(rows) {
                let value = row["translations"][0]["text"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| Failure::response("机器翻译缺少译文"))?;
                result.push_str(&text[copied..r.start]);
                result.push_str(value);
                copied = r.end;
            }
        }
        result.push_str(&text[copied..]);
        Ok(result)
    }
}
