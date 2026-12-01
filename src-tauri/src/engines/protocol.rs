use super::Input;
use crate::{
    domain::{ProtocolKind, Provider},
    transport::{Failure, Frame, provider_url},
};
use reqwest::{RequestBuilder, Url};
use serde_json::{Value, json};

pub(super) fn endpoint(p: &Provider, model: Option<&str>) -> Result<Url, Failure> {
    use ProtocolKind::*;
    let mut u = provider_url(&p.base_url).map_err(Failure::config)?;
    let mut path = u.path().trim_end_matches('/');
    for suffix in [
        "/chat/completions",
        "/responses",
        "/messages",
        "/api/chat",
        "/models",
        "/api/tags",
    ] {
        if let Some(base) = path.strip_suffix(suffix) {
            path = base;
            break;
        }
    }
    let mut path = path.to_owned();
    let suffix = match p.protocol {
        OpenaiChat | OpenaiResponses if model.is_none() => "/models",
        OpenaiChat => "/chat/completions",
        OpenaiResponses => "/responses",
        Anthropic => {
            if !path.ends_with("/v1") {
                path.push_str("/v1");
            }
            if model.is_none() {
                "/models"
            } else {
                "/messages"
            }
        }
        Gemini => {
            if !path.ends_with("/v1beta") && !path.ends_with("/v1") {
                path.push_str("/v1beta");
            }
            "/models"
        }
        Ollama => {
            if !path.ends_with("/api") {
                path.push_str("/api");
            }
            if model.is_none() { "/tags" } else { "/chat" }
        }
    };
    path.push_str(suffix);
    u.set_path(&path);
    if p.protocol == Gemini
        && let Some(m) = model
    {
        let m = m.strip_prefix("models/").unwrap_or(m);
        if m.contains('/') || matches!(m, "" | "." | "..") {
            return Err(Failure::config("Gemini 模型 ID 无效"));
        }
        u.path_segments_mut()
            .map_err(|_| Failure::config("地址无效"))?
            .push(&format!("{m}:streamGenerateContent"));
        u.query_pairs_mut().append_pair("alt", "sse");
    }
    Ok(u)
}
pub(super) fn authorize(
    req: RequestBuilder,
    protocol: ProtocolKind,
    key: Option<&str>,
) -> RequestBuilder {
    let req = if protocol == ProtocolKind::Anthropic {
        req.header("anthropic-version", "2023-06-01")
    } else {
        req
    };
    let Some(key) = key else { return req };
    match protocol {
        ProtocolKind::Anthropic => req.header("x-api-key", key),
        ProtocolKind::Gemini => req.header("x-goog-api-key", key),
        _ => req.bearer_auth(key),
    }
}
pub(super) fn body(input: &Input, probe: bool) -> Value {
    let Input {
        provider,
        model,
        system,
        text,
        image,
        temperature,
        ..
    } = input;
    let data_url = || {
        image
            .as_ref()
            .map(|i| format!("data:{};base64,{}", i.mime, i.data))
    };
    let max = if probe { 64 } else { 4096 };
    match provider.protocol {
        ProtocolKind::OpenaiChat => {
            let content = if image.is_some() {
                json!([
                    {"type":"text","text":text},
                    {"type":"image_url","image_url":{"url":data_url()}}
                ])
            } else {
                json!(text)
            };
            let mut v = json!({"model":model,"temperature":temperature,"stream":true,"messages":[{"role":"system","content":system},{"role":"user","content":content}]});
            if probe {
                let limit = if provider.preset_id == "openai" {
                    "max_completion_tokens"
                } else {
                    "max_tokens"
                };
                v[limit] = max.into();
            }
            v
        }
        ProtocolKind::OpenaiResponses => {
            let mut parts = vec![json!({"type":"input_text","text":text})];
            if image.is_some() {
                parts.push(json!({"type":"input_image","image_url":data_url()}));
            }
            let mut v = json!({"model":model,"stream":true,"instructions":system,"temperature":temperature,"input":[{"role":"user","content":parts}]});
            if probe {
                v["max_output_tokens"] = max.into();
            }
            v
        }
        ProtocolKind::Anthropic => {
            let mut parts = vec![json!({"type":"text","text":text})];
            if let Some(i) = image {
                parts.push(json!({"type":"image","source":{"type":"base64","media_type":i.mime,"data":i.data}}));
            }
            json!({"model":model,"system":system,"max_tokens":max,"temperature":temperature,"stream":true,"messages":[{"role":"user","content":parts}]})
        }
        ProtocolKind::Gemini => {
            let mut parts = vec![json!({"text":text})];
            if let Some(i) = image {
                parts.push(json!({"inline_data":{"mime_type":i.mime,"data":i.data}}));
            }
            let mut gen_cfg = json!({"temperature":temperature});
            if probe {
                gen_cfg["maxOutputTokens"] = max.into();
            }
            json!({"systemInstruction":{"parts":[{"text":system}]},"contents":[{"role":"user","parts":parts}],"generationConfig":gen_cfg})
        }
        ProtocolKind::Ollama => {
            let mut user = json!({"role":"user","content":text});
            if let Some(i) = image {
                user["images"] = json!([i.data]);
            }
            let mut options = json!({"temperature":temperature});
            if probe {
                options["num_predict"] = max.into();
            }
            json!({"model":model,"stream":true,"messages":[{"role":"system","content":system},user],"options":options})
        }
    }
}

#[derive(Default)]
pub(super) struct Part {
    pub text: String,
    pub reasoning: String,
    pub done: bool,
}
fn string(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn contents(part: &mut Part, parts: &Value) {
    for v in items(parts) {
        match string(&v["type"]) {
            "thinking" => part.reasoning.push_str(string(&v["thinking"])),
            "summary_text" | "reasoning_text" => part.reasoning.push_str(string(&v["text"])),
            "text" | "output_text" => part.text.push_str(string(&v["text"])),
            _ => {}
        }
    }
}
pub(super) fn parse(
    protocol: ProtocolKind,
    frame: Frame,
    had_text: bool,
    had_reasoning: bool,
) -> Result<Part, Failure> {
    if frame.data.trim() == "[DONE]" {
        return Ok(Part {
            done: true,
            ..Default::default()
        });
    }
    if frame.data.is_empty() {
        return Ok(Part::default());
    }
    let v: Value =
        serde_json::from_str(&frame.data).map_err(|_| Failure::response("服务返回了无效 JSON"))?;
    if !v["error"].is_null() || frame.event == "error" || v["type"] == "error" {
        return Err(Failure::response("服务返回流式错误"));
    }
    let kind = v["type"].as_str().unwrap_or(&frame.event);
    let full = frame.event == "json";
    let mut p = Part::default();
    use ProtocolKind::*;
    match protocol {
        OpenaiChat => {
            let c = &v["choices"][0];
            if matches!(
                c["finish_reason"].as_str(),
                Some("length" | "content_filter")
            ) {
                return Err(Failure::response("模型输出被截断或过滤"));
            }
            let msg = if c["delta"].is_object() {
                &c["delta"]
            } else {
                &c["message"]
            };
            if msg["content"].is_array() {
                contents(&mut p, &msg["content"]);
            } else {
                p.text = string(&msg["content"]).into();
            }
            p.reasoning.push_str(string(&msg["reasoning_content"]));
            p.done = c["finish_reason"] == "stop" || full;
        }
        OpenaiResponses => match kind {
            "response.output_text.delta" => p.text = string(&v["delta"]).into(),
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                p.reasoning = string(&v["delta"]).into()
            }
            "response.failed" | "response.incomplete" => {
                return Err(Failure::response("Responses 请求失败或未完成"));
            }
            "response.completed" | "json" | "response" => {
                let r = v.get("response").unwrap_or(&v);
                if matches!(
                    r["status"].as_str(),
                    Some("failed" | "incomplete" | "cancelled")
                ) {
                    return Err(Failure::response("Responses 请求未完成"));
                }
                for item in items(&r["output"]) {
                    contents(&mut p, &item["content"]);
                    contents(&mut p, &item["summary"]);
                }
                if had_text {
                    p.text.clear();
                }
                if had_reasoning {
                    p.reasoning.clear();
                }
                p.done = true;
            }
            _ => {}
        },
        Anthropic => {
            match kind {
                "content_block_start" => contents(&mut p, &json!([v["content_block"]])),
                "content_block_delta" => match string(&v["delta"]["type"]) {
                    "text_delta" => p.text = string(&v["delta"]["text"]).into(),
                    "thinking_delta" => p.reasoning = string(&v["delta"]["thinking"]).into(),
                    _ => {}
                },
                "message_stop" => p.done = true,
                _ if full => {
                    contents(&mut p, &v["content"]);
                    p.done = true;
                }
                _ => {}
            }
            if v["stop_reason"] == "max_tokens" || v["delta"]["stop_reason"] == "max_tokens" {
                return Err(Failure::response("模型输出已截断"));
            }
        }
        Gemini => {
            let c = &v["candidates"][0];
            for item in items(&c["content"]["parts"]) {
                if item["thought"] == true {
                    &mut p.reasoning
                } else {
                    &mut p.text
                }
                .push_str(string(&item["text"]));
            }
            if let Some(reason) = c["finishReason"].as_str()
                && reason != "STOP"
            {
                return Err(Failure::response("Gemini 输出被截断或过滤"));
            }
            p.done = c["finishReason"] == "STOP" || full;
        }
        Ollama => {
            p.text = string(&v["message"]["content"]).into();
            p.reasoning = string(&v["message"]["thinking"]).into();
            if v["done_reason"] == "length" {
                return Err(Failure::response("模型输出已截断"));
            }
            p.done = v["done"] == true;
        }
    }
    Ok(p)
}
