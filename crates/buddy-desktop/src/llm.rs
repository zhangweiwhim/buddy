use crate::config::{LlmConfig, Provider};
pub use buddy_core::llm_types::{ChatMessage, LlmChunk, Role};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};

/// Hard cap on bytes read from a single streaming LLM response. Generous for any
/// legitimate reply (a 4k-token answer is ~16 KiB) but bounds a runaway/hostile
/// server: a never-terminated stream (or one giant newline-less line) is
/// truncated here instead of growing the worker's memory without limit.
const MAX_STREAM_BYTES: u64 = 2 * 1024 * 1024;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub struct LlmClient {
    config: LlmConfig,
    streaming: Option<mpsc::Receiver<LlmChunk>>,
}

impl LlmClient {
    pub fn new(config: LlmConfig) -> Self {
        Self {
            config,
            streaming: None,
        }
    }

    pub fn update_config(&mut self, config: LlmConfig) {
        self.config = config;
    }

    pub fn provider(&self) -> Provider {
        self.config.provider
    }

    pub fn is_configured(&self) -> bool {
        // A local server (Ollama, LM Studio, …) needs no API key, so the shipped
        // "Ollama (local)" preset must count as configured even with a blank key
        // — otherwise it silently falls back to canned replies.
        self.config.provider != Provider::Local
            && (!self.config.api_key.is_empty() || is_local_endpoint(&self.config.base_url))
    }

    pub fn busy(&self) -> bool {
        self.streaming.is_some()
    }

    pub fn send(&mut self, history: Vec<ChatMessage>, ctx: eframe::egui::Context) {
        let cfg = self.config.clone();
        let (tx, rx) = mpsc::channel();
        self.streaming = Some(rx);
        thread::spawn(move || match cfg.provider {
            Provider::OpenAiCompat => stream_openai(&cfg, &history, &tx, &ctx),
            Provider::Anthropic => stream_anthropic(&cfg, &history, &tx, &ctx),
            Provider::Local => {
                let _ = tx.send(LlmChunk::Err("local mode".into()));
                ctx.request_repaint();
            }
        });
    }

    /// Drain all currently available chunks. Terminal chunks (Done/Err) clear
    /// the streaming receiver so `busy()` returns false on the next frame. If
    /// the worker drops its sender without ever sending a terminal chunk (a
    /// panic / abnormal exit mid-stream), a synthetic `Err` is produced so the
    /// consumer always sees exactly one terminal event and never leaves a reply
    /// stuck "pending".
    pub fn drain(&mut self) -> Vec<LlmChunk> {
        let mut out = Vec::new();
        let Some(rx) = &self.streaming else { return out };
        let mut terminal = false;
        loop {
            match rx.try_recv() {
                Ok(c) => {
                    let is_term = matches!(c, LlmChunk::Done | LlmChunk::Err(_));
                    out.push(c);
                    if is_term {
                        terminal = true;
                        break;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    // Sender gone with no terminal chunk this stream (a terminal
                    // Ok would have broken the loop above). Synthesize one so the
                    // consumer finalizes the pending bubble and persists whatever
                    // partial text streamed, instead of wedging it forever.
                    out.push(LlmChunk::Err("stream interrupted".into()));
                    terminal = true;
                    break;
                }
            }
        }
        if terminal {
            self.streaming = None;
        }
        out
    }
}

/// True for loopback API endpoints (Ollama / LM Studio / local proxies) that
/// don't require an API key.
fn is_local_endpoint(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    let after_scheme = u
        .strip_prefix("http://")
        .or_else(|| u.strip_prefix("https://"))
        .unwrap_or(u.as_str());
    // Bracketed IPv6 loopback: http://[::1]:port
    if after_scheme.starts_with("[::1]") {
        return true;
    }
    // Compare the HOST exactly (split off any :port or /path) so a remote host
    // like "localhost.evil.com" or "127.0.0.1.nip.io" isn't treated as local.
    let host = after_scheme.split(['/', ':']).next().unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0")
}

#[cfg(test)]
mod tests {
    use super::is_local_endpoint;

    #[test]
    fn local_endpoints_match_exact_host_only() {
        assert!(is_local_endpoint("http://localhost:11434"));
        assert!(is_local_endpoint("http://127.0.0.1:1234/v1"));
        assert!(is_local_endpoint("https://0.0.0.0"));
        assert!(is_local_endpoint("http://[::1]:8080"));
        // Must NOT over-match remote hosts that merely start with a loopback token.
        assert!(!is_local_endpoint("https://localhost.evil.com"));
        assert!(!is_local_endpoint("https://127.0.0.1.nip.io"));
        assert!(!is_local_endpoint("https://api.openai.com"));
    }
}

fn stream_openai(
    cfg: &LlmConfig,
    history: &[ChatMessage],
    tx: &mpsc::Sender<LlmChunk>,
    ctx: &eframe::egui::Context,
) {
    let base = if cfg.base_url.trim().is_empty() {
        "https://api.openai.com"
    } else {
        cfg.base_url.trim_end_matches('/')
    };
    // A local server (Ollama/LM Studio) accepts requests with no key; a remote
    // one needs one. Only hard-fail the keyless case for remote endpoints.
    if cfg.api_key.is_empty() && !is_local_endpoint(base) {
        let _ = tx.send(LlmChunk::Err("missing API key".into()));
        ctx.request_repaint();
        return;
    }
    let url = format!("{}/v1/chat/completions", base);
    let model = if cfg.model.trim().is_empty() {
        "gpt-4o-mini"
    } else {
        cfg.model.as_str()
    };

    let mut messages: Vec<Value> = Vec::new();
    if !cfg.system_prompt.trim().is_empty() {
        messages.push(json!({"role": "system", "content": cfg.system_prompt}));
    }
    for m in history {
        messages.push(json!({"role": m.role.as_str(), "content": m.content}));
    }

    let body = json!({
        "model": model,
        "messages": messages,
        "temperature": cfg.temperature,
        "stream": true,
    });

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(180))
        .build();

    let mut req = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream");
    // Only attach the bearer token when there is one (a keyless local server
    // would reject or be confused by an empty `Bearer ` header).
    if !cfg.api_key.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", cfg.api_key));
    }
    let resp = match req.send_json(body) {
        Ok(r) => r,
        Err(e) => {
            let _ = tx.send(LlmChunk::Err(format_err(e)));
            ctx.request_repaint();
            return;
        }
    };

    let reader = BufReader::new(resp.into_reader().take(MAX_STREAM_BYTES));
    let mut read_err: Option<String> = None;
    let mut saw_data = false;
    let mut body_head = String::new();
    for line in reader.lines() {
        // A read error here (timeout / connection reset) is NOT a clean end of
        // stream — record it so we report an error instead of silently
        // truncating the reply and marking it Done.
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                read_err = Some(e.to_string());
                break;
            }
        };
        if !line.starts_with("data:") {
            // Capture a little of any non-SSE body so a 200-OK error envelope
            // (a JSON error returned with no `data:` frames, which some gateways
            // do) can be surfaced instead of silently swallowed as empty.
            if !saw_data && body_head.len() < 2048 && !line.trim().is_empty() {
                body_head.push_str(line.trim());
                body_head.push('\n');
            }
            continue;
        }
        saw_data = true;
        let payload = line.trim_start_matches("data:").trim();
        if payload.is_empty() {
            continue;
        }
        if payload == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(payload) else { continue };
        if let Some(text) = v["choices"][0]["delta"]["content"].as_str() {
            if !text.is_empty() {
                if tx.send(LlmChunk::Delta(text.to_string())).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    }
    let _ = tx.send(end_chunk(read_err, saw_data, &body_head));
    ctx.request_repaint();
}

/// Decide the terminal chunk for a stream. A genuine read error → Err; a 200 OK
/// whose body was never an SSE stream (no `data:` frames) but carried a JSON
/// error envelope → Err with that message (otherwise the user just sees an empty
/// reply); a clean end (with or without `[DONE]`) → Done.
fn end_chunk(read_err: Option<String>, saw_data: bool, body_head: &str) -> LlmChunk {
    if let Some(e) = read_err {
        return LlmChunk::Err(format!("network: stream interrupted ({e})"));
    }
    if !saw_data && !body_head.trim().is_empty() {
        return LlmChunk::Err(body_to_error(body_head));
    }
    LlmChunk::Done
}

/// Best-effort human message from a non-SSE response body.
fn body_to_error(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        for cand in [&v["error"]["message"], &v["message"]] {
            if let Some(s) = cand.as_str() {
                if !s.is_empty() {
                    return s.to_string();
                }
            }
        }
    }
    // char-safe truncation (never slice mid-codepoint)
    body.trim().chars().take(200).collect()
}

fn stream_anthropic(
    cfg: &LlmConfig,
    history: &[ChatMessage],
    tx: &mpsc::Sender<LlmChunk>,
    ctx: &eframe::egui::Context,
) {
    if cfg.api_key.is_empty() {
        let _ = tx.send(LlmChunk::Err("missing API key".into()));
        ctx.request_repaint();
        return;
    }
    let base = if cfg.base_url.trim().is_empty() {
        "https://api.anthropic.com"
    } else {
        cfg.base_url.trim_end_matches('/')
    };
    let url = format!("{}/v1/messages", base);
    let model = if cfg.model.trim().is_empty() {
        "claude-haiku-4-5"
    } else {
        cfg.model.as_str()
    };

    let messages: Vec<Value> = history
        .iter()
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .collect();

    let mut body = json!({
        "model": model,
        "max_tokens": 1024,
        "messages": messages,
        "temperature": cfg.temperature,
        "stream": true,
    });
    if !cfg.system_prompt.trim().is_empty() {
        body["system"] = json!(cfg.system_prompt);
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(180))
        .build();

    let resp = match agent
        .post(&url)
        .set("x-api-key", &cfg.api_key)
        .set("anthropic-version", "2023-06-01")
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream")
        .send_json(body)
    {
        Ok(r) => r,
        Err(e) => {
            let _ = tx.send(LlmChunk::Err(format_err(e)));
            ctx.request_repaint();
            return;
        }
    };

    let reader = BufReader::new(resp.into_reader().take(MAX_STREAM_BYTES));
    let mut read_err: Option<String> = None;
    let mut saw_data = false;
    let mut body_head = String::new();
    for line in reader.lines() {
        // A read error mid-stream is not a clean completion — record and report.
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                read_err = Some(e.to_string());
                break;
            }
        };
        if !line.starts_with("data:") {
            // Capture a non-SSE body (200-OK JSON error envelope) to surface.
            if !saw_data && body_head.len() < 2048 && !line.trim().is_empty() {
                body_head.push_str(line.trim());
                body_head.push('\n');
            }
            continue;
        }
        saw_data = true;
        let payload = line.trim_start_matches("data:").trim();
        if payload.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(payload) else { continue };
        let ty = v["type"].as_str().unwrap_or("");
        match ty {
            "content_block_delta" => {
                if let Some(text) = v["delta"]["text"].as_str() {
                    if !text.is_empty() {
                        if tx.send(LlmChunk::Delta(text.to_string())).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            "message_stop" => break,
            "error" => {
                let msg = v["error"]["message"]
                    .as_str()
                    .unwrap_or("anthropic error")
                    .to_string();
                let _ = tx.send(LlmChunk::Err(msg));
                ctx.request_repaint();
                return;
            }
            _ => {}
        }
    }
    let _ = tx.send(end_chunk(read_err, saw_data, &body_head));
    ctx.request_repaint();
}

/// Non-streaming completion. Used for short, one-shot calls like
/// generating a session title — avoids interfering with the main streaming
/// receiver and lets the caller block on a worker thread.
pub fn complete_sync(cfg: &LlmConfig, history: &[ChatMessage]) -> Result<String, String> {
    match cfg.provider {
        Provider::Local => Err("local mode".into()),
        Provider::OpenAiCompat => complete_openai_sync(cfg, history),
        Provider::Anthropic => complete_anthropic_sync(cfg, history),
    }
}

fn complete_openai_sync(cfg: &LlmConfig, history: &[ChatMessage]) -> Result<String, String> {
    if cfg.api_key.is_empty() {
        return Err("missing API key".into());
    }
    let base = if cfg.base_url.trim().is_empty() {
        "https://api.openai.com"
    } else {
        cfg.base_url.trim_end_matches('/')
    };
    let url = format!("{}/v1/chat/completions", base);
    let model = if cfg.model.trim().is_empty() {
        "gpt-4o-mini"
    } else {
        cfg.model.as_str()
    };

    let messages: Vec<Value> = history
        .iter()
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .collect();

    let body = json!({
        "model": model,
        "messages": messages,
        "temperature": 0.3,
        "max_tokens": 64,
        "stream": false,
    });

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .build();
    let resp = agent
        .post(&url)
        .set("Authorization", &format!("Bearer {}", cfg.api_key))
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(format_err)?;
    let json: Value = resp.into_json().map_err(|e| format!("decode: {e}"))?;
    json["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("bad response: {json}"))
}

fn complete_anthropic_sync(cfg: &LlmConfig, history: &[ChatMessage]) -> Result<String, String> {
    if cfg.api_key.is_empty() {
        return Err("missing API key".into());
    }
    let base = if cfg.base_url.trim().is_empty() {
        "https://api.anthropic.com"
    } else {
        cfg.base_url.trim_end_matches('/')
    };
    let url = format!("{}/v1/messages", base);
    let model = if cfg.model.trim().is_empty() {
        "claude-haiku-4-5"
    } else {
        cfg.model.as_str()
    };

    let messages: Vec<Value> = history
        .iter()
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .collect();

    let body = json!({
        "model": model,
        "max_tokens": 64,
        "messages": messages,
        "temperature": 0.3,
        "stream": false,
    });

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .build();
    let resp = agent
        .post(&url)
        .set("x-api-key", &cfg.api_key)
        .set("anthropic-version", "2023-06-01")
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(format_err)?;
    let json: Value = resp.into_json().map_err(|e| format!("decode: {e}"))?;
    if let Some(arr) = json["content"].as_array() {
        let combined: String = arr
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        if !combined.is_empty() {
            return Ok(combined);
        }
    }
    Err(format!("bad response: {json}"))
}

fn format_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            if let Ok(j) = serde_json::from_str::<Value>(&body) {
                let msg = j["error"]["message"]
                    .as_str()
                    .or_else(|| j["message"].as_str())
                    .unwrap_or("");
                if !msg.is_empty() {
                    return format!("HTTP {code}: {msg}");
                }
            }
            format!("HTTP {code}: {}", truncate(&body, 200))
        }
        ureq::Error::Transport(t) => format!("network: {t}"),
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(n).collect();
        out.push('…');
        out
    }
}
