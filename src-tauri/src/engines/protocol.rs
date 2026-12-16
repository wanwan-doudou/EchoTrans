use super::Input;
use crate::{
    domain::{ProtocolKind, Provider, ReasoningEffort},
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
fn active_budget(effort: ReasoningEffort) -> Option<u64> {
    match effort {
        ReasoningEffort::Minimal => Some(1024),
        ReasoningEffort::Low => Some(2048),
        ReasoningEffort::Medium => Some(4096),
        ReasoningEffort::High => Some(8192),
        ReasoningEffort::None | ReasoningEffort::Default => None,
    }
}

fn is_openai_reasoning_family(model: &str) -> bool {
    let name = model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    let o_series = ["o1", "o3", "o4"].iter().any(|prefix| {
        name == *prefix
            || name
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(['-', '.', '_']))
    });
    o_series || name.starts_with("gpt-5") || name.starts_with("gpt-6")
}

fn uses_max_completion_tokens(provider: &Provider, model: &str) -> bool {
    provider.preset_id == "openai" || is_openai_reasoning_family(model)
}

pub(super) fn body(input: &Input, probe: bool) -> Value {
    let Input {
        provider,
        model,
        system,
        text,
        image,
        temperature,
        reasoning_effort,
        ..
    } = input;
    let data_url = || {
        image
            .as_ref()
            .map(|i| format!("data:{};base64,{}", i.mime, i.data))
    };
    let max = if probe {
        if active_budget(*reasoning_effort).is_some() {
            1024
        } else {
            64
        }
    } else {
        4096
    };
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
            let mut v = json!({"model":model,"stream":true,"messages":[{"role":"system","content":system},{"role":"user","content":content}]});
            // OpenAI 推理模型在非 none 推理档位下不允许传 temperature，与 Anthropic 保持一致。
            if active_budget(*reasoning_effort).is_none() {
                v["temperature"] = (*temperature).into();
            }
            if *reasoning_effort != ReasoningEffort::Default {
                v["reasoning_effort"] = reasoning_effort.as_str().into();
            }
            if probe {
                let limit = if uses_max_completion_tokens(provider, model) {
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
            let mut v = json!({"model":model,"stream":true,"instructions":system,"input":[{"role":"user","content":parts}]});
            if active_budget(*reasoning_effort).is_none() {
                v["temperature"] = (*temperature).into();
            }
            if *reasoning_effort != ReasoningEffort::Default {
                v["reasoning"] = json!({"effort":reasoning_effort.as_str()});
            }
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
            let mut v = json!({"model":model,"system":system,"max_tokens":max,"stream":true,"messages":[{"role":"user","content":parts}]});
            match reasoning_effort {
                ReasoningEffort::Default => v["temperature"] = (*temperature).into(),
                ReasoningEffort::None => {
                    v["temperature"] = (*temperature).into();
                    v["thinking"] = json!({"type":"disabled"});
                }
                effort => {
                    let budget =
                        active_budget(*effort).expect("active reasoning effort has a budget");
                    v["max_tokens"] = (budget + if probe { 256 } else { 4096 }).into();
                    v["thinking"] = json!({"type":"enabled","budget_tokens":budget});
                }
            }
            v
        }
        ProtocolKind::Gemini => {
            let mut parts = vec![json!({"text":text})];
            if let Some(i) = image {
                parts.push(json!({"inline_data":{"mime_type":i.mime,"data":i.data}}));
            }
            let mut gen_cfg = json!({"temperature":temperature});
            if probe {
                gen_cfg["maxOutputTokens"] = active_budget(*reasoning_effort)
                    .map_or(max, |budget| budget + 256)
                    .into();
            }
            match reasoning_effort {
                ReasoningEffort::Default => {}
                ReasoningEffort::None => gen_cfg["thinkingConfig"] = json!({"thinkingBudget":0}),
                effort => {
                    let budget =
                        active_budget(*effort).expect("active reasoning effort has a budget");
                    gen_cfg["thinkingConfig"] = json!({"thinkingBudget":budget});
                }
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
            let mut v = json!({"model":model,"stream":true,"messages":[{"role":"system","content":system},user],"options":options});
            match reasoning_effort {
                ReasoningEffort::Default => {}
                ReasoningEffort::None => v["think"] = json!(false),
                ReasoningEffort::Minimal | ReasoningEffort::Low => v["think"] = json!("low"),
                ReasoningEffort::Medium => v["think"] = json!("medium"),
                ReasoningEffort::High => v["think"] = json!("high"),
            }
            v
        }
    }
}

#[cfg(test)]
mod reasoning_body_tests {
    use super::{active_budget, body};
    use crate::{domain::*, engines::Input};
    use serde_json::json;

    fn input(protocol: ProtocolKind, effort: ReasoningEffort) -> Input {
        let mut provider = provider_presets().remove(0);
        provider.protocol = protocol;
        provider.reasoning_effort = effort;
        Input {
            provider,
            model: "test-model".into(),
            secret: None,
            temperature: 0.3,
            reasoning_effort: effort,
            system: "system".into(),
            text: "hello".into(),
            image: None,
        }
    }

    #[test]
    fn every_protocol_maps_all_reasoning_efforts() {
        use ProtocolKind::*;
        use ReasoningEffort::*;
        for protocol in [OpenaiChat, OpenaiResponses, Anthropic, Gemini, Ollama] {
            for effort in [None, Default, Minimal, Low, Medium, High] {
                let request = body(&input(protocol, effort), false);
                match protocol {
                    OpenaiChat => {
                        if effort == Default {
                            assert!(request.get("reasoning_effort").is_none());
                        } else {
                            assert_eq!(request["reasoning_effort"], effort.as_str());
                        }
                        if matches!(effort, None | Default) {
                            assert_eq!(request["temperature"], 0.3);
                        } else {
                            assert!(request.get("temperature").is_none());
                        }
                    }
                    OpenaiResponses => {
                        if effort == Default {
                            assert!(request.get("reasoning").is_none());
                        } else {
                            assert_eq!(request["reasoning"]["effort"], effort.as_str());
                        }
                        if matches!(effort, None | Default) {
                            assert_eq!(request["temperature"], 0.3);
                        } else {
                            assert!(request.get("temperature").is_none());
                        }
                    }
                    Anthropic => match effort {
                        Default => {
                            assert!(request.get("thinking").is_none());
                            assert_eq!(request["temperature"], 0.3);
                            assert_eq!(request["max_tokens"], 4096);
                        }
                        None => {
                            assert_eq!(request["thinking"], json!({"type":"disabled"}));
                            assert_eq!(request["temperature"], 0.3);
                            assert_eq!(request["max_tokens"], 4096);
                        }
                        Minimal | Low | Medium | High => {
                            let budget = active_budget(effort).unwrap();
                            assert_eq!(request["thinking"]["type"], "enabled");
                            assert_eq!(request["thinking"]["budget_tokens"], budget);
                            assert!(request.get("temperature").is_none());
                            assert_eq!(request["max_tokens"], budget + 4096);
                        }
                    },
                    Gemini => match effort {
                        Default => {
                            assert!(request["generationConfig"].get("thinkingConfig").is_none())
                        }
                        None => assert_eq!(
                            request["generationConfig"]["thinkingConfig"]["thinkingBudget"],
                            0
                        ),
                        Minimal | Low | Medium | High => assert_eq!(
                            request["generationConfig"]["thinkingConfig"]["thinkingBudget"],
                            active_budget(effort).unwrap()
                        ),
                    },
                    Ollama => match effort {
                        Default => assert!(request.get("think").is_none()),
                        None => assert_eq!(request["think"], false),
                        Minimal | Low => assert_eq!(request["think"], "low"),
                        Medium => assert_eq!(request["think"], "medium"),
                        High => assert_eq!(request["think"], "high"),
                    },
                }
            }
        }
    }

    #[test]
    fn reasoning_probes_get_room_for_thought_tokens() {
        use ProtocolKind::*;
        use ReasoningEffort::*;
        for protocol in [OpenaiChat, OpenaiResponses, Gemini, Ollama] {
            for effort in [Minimal, Low, Medium, High] {
                let request = body(&input(protocol, effort), true);
                match protocol {
                    OpenaiChat => assert_eq!(request["max_completion_tokens"], 1024),
                    OpenaiResponses => assert_eq!(request["max_output_tokens"], 1024),
                    Gemini => assert_eq!(
                        request["generationConfig"]["maxOutputTokens"],
                        active_budget(effort).unwrap() + 256
                    ),
                    Ollama => assert_eq!(request["options"]["num_predict"], 1024),
                    Anthropic => unreachable!(),
                }
            }
        }
        for effort in [None, Default] {
            for protocol in [OpenaiChat, OpenaiResponses, Gemini, Ollama] {
                let request = body(&input(protocol, effort), true);
                match protocol {
                    OpenaiChat => assert_eq!(request["max_completion_tokens"], 64),
                    OpenaiResponses => assert_eq!(request["max_output_tokens"], 64),
                    Gemini => assert_eq!(request["generationConfig"]["maxOutputTokens"], 64),
                    Ollama => assert_eq!(request["options"]["num_predict"], 64),
                    Anthropic => unreachable!(),
                }
            }
            let anthropic = body(&input(Anthropic, effort), true);
            assert_eq!(anthropic["max_tokens"], 64);
        }
        for effort in [Minimal, Low, Medium, High] {
            let request = body(&input(Anthropic, effort), true);
            let budget = active_budget(effort).unwrap();
            assert_eq!(request["max_tokens"], budget + 256);
            assert!(request.get("temperature").is_none());
        }
    }

    #[test]
    fn custom_openai_reasoning_models_use_max_completion_tokens_for_probes() {
        for model in [
            "gpt-6.1-sol",
            "gpt-5.6-terra",
            "openai/gpt-6-sol",
            "o3-mini",
            "o4-mini",
        ] {
            let mut req_input = input(ProtocolKind::OpenaiChat, ReasoningEffort::Low);
            req_input.provider.preset_id = "custom".into();
            req_input.model = model.into();
            let request = body(&req_input, true);
            assert_eq!(request["max_completion_tokens"], 1024, "{model}");
            assert!(request.get("max_tokens").is_none(), "{model}");
            assert!(request.get("temperature").is_none(), "{model}");
        }
        for model in ["deepseek-v4-flash", "qwen3.5-plus", "LongCat-2.5"] {
            let mut req_input = input(ProtocolKind::OpenaiChat, ReasoningEffort::None);
            req_input.provider.preset_id = "custom".into();
            req_input.model = model.into();
            let request = body(&req_input, true);
            assert_eq!(request["max_tokens"], 64, "{model}");
            assert!(request.get("max_completion_tokens").is_none(), "{model}");
            assert_eq!(request["temperature"], 0.3, "{model}");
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
    secret: Option<&str>,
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
        let msg = match crate::transport::error_detail(&v, secret) {
            Some(detail) => format!("服务返回流式错误：{detail}"),
            None => "服务返回流式错误".into(),
        };
        return Err(Failure::response(msg));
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
                let r = v.get("response").unwrap_or(&v);
                let msg = match crate::transport::error_detail(r, secret)
                    .or_else(|| crate::transport::error_detail(&v, secret))
                {
                    Some(detail) => format!("Responses 请求失败或未完成：{detail}"),
                    None => "Responses 请求失败或未完成".into(),
                };
                return Err(Failure::response(msg));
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
