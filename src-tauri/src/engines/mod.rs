mod protocol;
mod thinking;
use crate::{
    domain::*,
    transport::{self, Failure, Format, Transport},
};
use serde_json::Value;
use std::{collections::HashSet, time::Instant};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Picture {
    pub mime: String,
    pub data: String,
}
pub struct Input {
    pub provider: Provider,
    pub model: String,
    pub secret: Option<String>,
    pub temperature: f64,
    pub reasoning_effort: ReasoningEffort,
    pub system: String,
    pub text: String,
    pub image: Option<Picture>,
}
fn validate_auth(p: &Provider, url: &reqwest::Url, key: Option<&str>) -> Result<(), Failure> {
    if let Some(secret) = key {
        reqwest::header::HeaderValue::from_str(secret)
            .map_err(|_| Failure::config("密钥包含无效字符"))?;
    } else if p.protocol != ProtocolKind::Ollama && !transport::loopback(url) {
        return Err(Failure::config("此云端服务商尚未配置密钥"));
    }
    Ok(())
}
pub async fn generate(
    http: &Transport,
    input: &Input,
    token: &CancellationToken,
    probe: bool,
    mut output: impl FnMut(&str, &str),
) -> Result<(), Failure> {
    let p = &input.provider;
    if input.model.trim().is_empty() {
        return Err(Failure::config("未配置模型"));
    }
    let url = protocol::endpoint(p, Some(&input.model))?;
    validate_auth(p, &url, input.secret.as_deref())?;
    let req = protocol::authorize(
        http.client(&url).post(url),
        p.protocol,
        input.secret.as_deref(),
    )
    .json(&protocol::body(input, probe));
    let resp = transport::send_with_secret(req, token, input.secret.as_deref()).await?;
    let mut splitter = thinking::Thinking::default();
    let mut done = false;
    let mut has_text = false;
    let mut has_reasoning = false;
    let (mut text_filter, mut reason_filter) = (
        thinking::SecretFilter::default(),
        thinking::SecretFilter::default(),
    );
    let default = if p.protocol == ProtocolKind::Ollama {
        Format::Ndjson
    } else {
        Format::Sse
    };
    transport::frames(resp, token, default, |frame| {
        let part = protocol::parse(
            p.protocol,
            frame,
            has_text,
            has_reasoning,
            input.secret.as_deref(),
        )?;
        let (text, tagged) = splitter.push(&part.text, part.done);
        let reasoning = part.reasoning + &tagged;
        has_text |= !text.trim().is_empty();
        has_reasoning |= !reasoning.is_empty();
        let text = text_filter.push(text, input.secret.as_deref(), part.done);
        let reasoning = reason_filter.push(reasoning, input.secret.as_deref(), part.done);
        if !text.is_empty() || !reasoning.is_empty() {
            output(&text, &reasoning);
        }
        done = part.done;
        Ok(done)
    })
    .await
    .map_err(|e| e.redact(input.secret.as_deref()))?;
    if !done {
        return Err(Failure::response("响应流在完成标记前中断"));
    }
    if !has_text {
        return Err(Failure::response("模型未返回正文"));
    }
    Ok(())
}
pub async fn probe(
    http: &Transport,
    p: Provider,
    secret: Result<Option<String>, String>,
    model: Option<String>,
    start: Instant,
) -> ProviderProbeResultDto {
    let result = async {
        let secret = secret.map_err(Failure::config)?;
        let reasoning_effort = p.reasoning_effort;
        let input = Input {
            model: model
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| p.default_model.clone()),
            temperature: p.temperature,
            reasoning_effort,
            provider: p,
            secret,
            system: "Reply with OK.".into(),
            text: "Hi".into(),
            image: None,
        };
        let mut sample = String::new();
        let mut first = None;
        generate(http, &input, &CancellationToken::new(), true, |s, _| {
            if !s.is_empty() {
                first.get_or_insert(start.elapsed().as_millis());
            }
            sample.push_str(s)
        })
        .await?;
        if let Some(key) = &input.secret {
            sample = sample.replace(key, "•••");
        }
        Ok::<_, Failure>((
            sample.chars().take(256).collect::<String>(),
            first.unwrap_or_default(),
        ))
    }
    .await;
    let latency_ms = start.elapsed().as_millis() as u64;
    match result {
        Ok((s, first)) => ProviderProbeResultDto {
            ok: true,
            stage: ProbeStage::Ok,
            latency_ms,
            sample_output: Some(s),
            message: format!("探测成功，首字 {first} ms，总计 {latency_ms} ms"),
        },
        Err(e) => ProviderProbeResultDto {
            ok: false,
            stage: e.stage,
            latency_ms,
            sample_output: None,
            message: e.message,
        },
    }
}
pub async fn models(
    http: &Transport,
    p: &Provider,
    secret: Option<String>,
) -> Result<Vec<String>, Failure> {
    let url = protocol::endpoint(p, None)?;
    validate_auth(p, &url, secret.as_deref())?;
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut page: Option<String> = None;
    loop {
        let mut next_url = url.clone();
        if let Some(cursor) = &page {
            next_url.query_pairs_mut().append_pair(
                if p.protocol == ProtocolKind::Gemini {
                    "pageToken"
                } else {
                    "after_id"
                },
                cursor,
            );
        }
        let req = http.client(&url).get(next_url);
        let token = CancellationToken::new();
        let resp = transport::send_with_secret(
            protocol::authorize(req, p.protocol, secret.as_deref()),
            &token,
            secret.as_deref(),
        )
        .await?;
        let bytes = transport::read_body(resp, &token, transport::BODY_LIMIT, false).await?;
        let v: Value = serde_json::from_slice(&bytes)
            .map_err(|_| Failure::response("模型列表不是有效 JSON"))?;
        let (list, field) = match p.protocol {
            ProtocolKind::Gemini | ProtocolKind::Ollama => ("models", "name"),
            _ => ("data", "id"),
        };
        for item in v[list]
            .as_array()
            .ok_or_else(|| Failure::response("模型列表格式错误"))?
        {
            if let Some(id) = item[field].as_str()
                && !secret.as_ref().is_some_and(|k| id.contains(k))
            {
                ids.push(id.strip_prefix("models/").unwrap_or(id).into());
            }
        }
        let next = match p.protocol {
            ProtocolKind::Gemini => v["nextPageToken"].as_str(),
            ProtocolKind::Anthropic if v["has_more"] == true => v["last_id"].as_str(),
            _ => None,
        };
        let Some(next) = next.filter(|s| !s.is_empty()) else {
            break;
        };
        if !seen.insert(next.to_owned()) || seen.len() > 100 {
            return Err(Failure::response("模型分页异常"));
        }
        page = Some(next.to_owned());
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}
