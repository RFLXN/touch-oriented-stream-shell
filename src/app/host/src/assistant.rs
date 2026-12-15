//! 어시스턴트 대화창: 어시스턴트 서버(`src/server/assistant`, 홈서버의 toss-assistant)에 대화창으로 접속해, 웹 콘솔에서 쓴 말을 보내고 답을 받는다.
//! 대화(LLM 호출, 대화 기록)는 서버가 맡고, 이 PC는 대화창을 보여 준다. 음성(TTS) 합성과 재생도 이 PC가 맡을 자리다(서버가 보내는 `sentence`).
//!
//! 서버 프로토콜은 `src/server/assistant/toss_assistant.py` 머리 주석에 있다. 이 모듈은 `role: "console"`로 접속한다.
//! 접속 설정은 설정 디렉터리의 `assistant.json`(`{"server": "ws://<서버>:7881", "token": "<공유 토큰>"}`, 소유자 전용 0600)에 둔다.
//! 웹 콘솔에서 바꾸며(`POST /api/assistant/config`), 토큰은 저장만 하고 다시 보여 주지 않는다. 지금은 암호화하지 않은 `ws://`만 지원한다.
//!
//! 백그라운드 스레드 하나가 서버에 붙어 있다가 끊기면 3초 뒤 다시 붙는다. 받은 대화는 메모리에만 들고 있다가(서버가 기록을 갖고 있어
//! 다시 붙으면 `history`로 받는다) 웹 콘솔이 가져간다. 웹 콘솔은 `version`을 주고 바뀔 때까지 기다리는 방식(롱 폴링)으로 가져간다.
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// 대화창에 들고 있는 최근 대화 수(서버의 기록 한도와 같다)
const HISTORY_LIMIT: usize = 200;
/// 끊긴 뒤 다시 붙기까지 기다리는 시간
const RETRY: Duration = Duration::from_secs(3);
/// 서버의 `ready`를 기다리는 시간
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// 소켓 읽기를 멈추고 보낼 말이 있는지 확인하는 주기
const POLL: Duration = Duration::from_millis(100);
/// 한 번에 보낼 수 있는 말의 길이(서버 한도와 같다)
const TEXT_LIMIT: usize = 4000;

/// 접속 설정(`assistant.json`)
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
struct Config {
    #[serde(default)]
    server: String,
    #[serde(default)]
    token: String,
}

#[derive(Default)]
struct State {
    /// 상태가 바뀔 때마다 1씩 늘어난다(웹 콘솔의 롱 폴링 기준)
    version: u64,
    connected: bool,
    error: String,
    llm: Value,
    /// 서버가 기억하고 있는 사실 수
    memory: u64,
    messages: Vec<Value>,
    /// 만들고 있는 답: (id, 지금까지의 글)
    reply: Option<(u64, String)>,
    /// 설정이 바뀔 때마다 늘어난다(접속 중인 스레드가 보고 다시 붙는다)
    generation: u64,
    /// 서버로 보낼 요청(JSON 텍스트)
    outbox: Vec<String>,
}

pub struct Assistant {
    dir: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

static GLOBAL: OnceLock<Assistant> = OnceLock::new();

/// 대화창 스레드를 시작한다(데몬이 한 번 부른다). 설정이 없으면 설정될 때까지 기다린다.
pub fn spawn(dir: PathBuf) {
    let me = GLOBAL.get_or_init(|| Assistant { dir, state: Mutex::new(State::default()), changed: Condvar::new() });
    thread::spawn(move || me.run());
}

/// 실행 중인 대화창(데몬이 시작하지 않았으면 None)
pub fn get() -> Option<&'static Assistant> {
    GLOBAL.get()
}

fn config_path(dir: &Path) -> PathBuf {
    dir.join("assistant.json")
}

fn load_config(dir: &Path) -> Config {
    crate::jsonfile::load(&config_path(dir)).ok().flatten().unwrap_or_default()
}

impl Assistant {
    fn update(&self, change: impl FnOnce(&mut State)) {
        let mut s = self.state.lock().unwrap();
        change(&mut s);
        s.version += 1;
        self.changed.notify_all();
    }

    fn run(&self) {
        loop {
            let generation = self.state.lock().unwrap().generation;
            let cfg = load_config(&self.dir);
            if cfg.server.is_empty() || cfg.token.is_empty() {
                self.update(|s| {
                    s.connected = false;
                    s.error.clear();
                });
                self.wait_for_config(generation, Duration::from_secs(5));
                continue;
            }
            let why = match self.session(&cfg, generation) {
                Ok(()) => String::new(),
                Err(why) => why,
            };
            if !why.is_empty() {
                eprintln!("어시스턴트 서버({}): {why}", cfg.server);
            }
            self.update(|s| {
                s.connected = false;
                s.reply = None;
                s.error = why;
            });
            self.wait_for_config(generation, RETRY);
        }
    }

    /// 설정이 바뀌거나 `timeout`이 지날 때까지 기다린다.
    fn wait_for_config(&self, generation: u64, timeout: Duration) {
        let s = self.state.lock().unwrap();
        let _ = self.changed.wait_timeout_while(s, timeout, |s| s.generation == generation).unwrap();
    }

    /// 서버에 한 번 붙어 끊길 때까지 주고받는다. 설정이 바뀌면 Ok로 끝낸다.
    fn session(&self, cfg: &Config, generation: u64) -> Result<(), String> {
        let (mut ws, _) = tungstenite::connect(cfg.server.as_str()).map_err(|e| format!("접속할 수 없습니다: {e}"))?;
        if let MaybeTlsStream::Plain(tcp) = ws.get_ref() {
            tcp.set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
        }
        let hello = json!({ "type": "hello", "token": cfg.token, "role": "console" });
        ws.send(Message::Text(hello.to_string().into())).map_err(|e| format!("인사를 보내지 못했습니다: {e}"))?;
        let deadline = Instant::now() + HELLO_TIMEOUT;
        loop {
            match read(&mut ws)? {
                Some(v) if v["type"] == "ready" => break,
                Some(_) => {}
                None if Instant::now() > deadline => return Err("서버가 응답하지 않습니다".into()),
                None => {}
            }
        }
        eprintln!("어시스턴트 서버에 연결됨: {}", cfg.server);
        self.update(|s| {
            s.connected = true;
            s.error.clear();
            s.outbox.clear();
        });
        loop {
            let outgoing = {
                let mut s = self.state.lock().unwrap();
                if s.generation != generation {
                    let _ = ws.close(None);
                    return Ok(());
                }
                std::mem::take(&mut s.outbox)
            };
            for text in outgoing {
                ws.send(Message::Text(text.into())).map_err(|e| format!("보내지 못했습니다: {e}"))?;
            }
            if let Some(event) = read(&mut ws)? {
                self.apply(event);
            }
        }
    }

    /// 서버가 보낸 이벤트를 상태에 반영한다.
    fn apply(&self, e: Value) {
        let id = e["id"].as_u64().unwrap_or(0);
        match e["type"].as_str().unwrap_or_default() {
            "history" => self.update(|s| {
                s.messages = e["messages"].as_array().cloned().unwrap_or_default();
                s.llm = e["llm"].clone();
                s.memory = e["memory"].as_u64().unwrap_or(0);
                s.reply = e["reply"]["id"].as_u64().map(|id| (id, e["reply"]["text"].as_str().unwrap_or_default().to_string()));
            }),
            "message" => self.update(|s| {
                s.messages.retain(|m| m["id"].as_u64() != Some(id));
                s.messages.push(e.clone());
                let extra = s.messages.len().saturating_sub(HISTORY_LIMIT);
                s.messages.drain(..extra);
            }),
            "reply_start" => self.update(|s| s.reply = Some((id, String::new()))),
            "reply" => self.update(|s| {
                if let Some((rid, text)) = s.reply.as_mut() {
                    if *rid == id {
                        text.push_str(e["delta"].as_str().unwrap_or_default());
                    }
                }
            }),
            "reply_end" => self.update(|s| s.reply = None),
            "error" => self.update(|s| s.error = e["text"].as_str().unwrap_or_default().to_string()),
            "memory" => self.update(|s| s.memory = e["count"].as_u64().unwrap_or(0)),
            "llm" => self.update(|s| s.llm = e.clone()),
            "reset" => self.update(|s| {
                s.messages.clear();
                s.reply = None;
                s.error.clear();
            }),
            _ => {}
        }
    }

    /// 웹 콘솔용 상태. `since`가 지금 버전과 같으면 바뀌거나 `wait`가 지날 때까지 기다린다.
    pub fn snapshot(&self, since: Option<u64>, wait: Duration) -> Value {
        let s = self.state.lock().unwrap();
        let s = match since {
            Some(v) => self.changed.wait_timeout_while(s, wait, |s| s.version == v).unwrap().0,
            None => s,
        };
        let cfg = load_config(&self.dir);
        json!({
            "version": s.version,
            "server": cfg.server,
            "configured": !cfg.server.is_empty() && !cfg.token.is_empty(),
            "connected": s.connected,
            "error": s.error,
            "llm": s.llm,
            "memory": s.memory,
            "messages": s.messages,
            "reply": s.reply.as_ref().map(|(id, text)| json!({ "id": id, "text": text })),
        })
    }

    fn send(&self, request: Value) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if !s.connected {
            return Err("어시스턴트 서버에 연결되어 있지 않습니다".into());
        }
        s.outbox.push(request.to_string());
        Ok(())
    }

    /// 사용자 말을 서버에 보낸다(답은 상태로 돌아온다).
    pub fn say(&self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("보낼 말이 없습니다".into());
        }
        if text.chars().count() > TEXT_LIMIT {
            return Err(format!("한 번에 {TEXT_LIMIT}자까지 보낼 수 있습니다"));
        }
        self.send(json!({ "type": "say", "text": text }))
    }

    /// 대화를 처음부터 다시 시작한다(서버의 기록과 LLM 세션도 지운다).
    pub fn reset(&self) -> Result<(), String> {
        self.send(json!({ "type": "reset" }))
    }

    /// 서버가 기억한 사실을 모두 지운다(대화 맥락은 남는다).
    pub fn forget(&self) -> Result<(), String> {
        self.send(json!({ "type": "forget" }))
    }

    /// 접속 설정을 바꾼다. `token`이 None이면 저장된 토큰을 유지한다. 바꾸면 다시 접속한다.
    pub fn configure(&self, server: &str, token: Option<&str>) -> Result<(), String> {
        let server = server.trim().trim_end_matches('/').to_string();
        if !server.is_empty() && !server.starts_with("ws://") {
            return Err("서버 주소는 ws://<호스트>:<포트> 형식이어야 합니다(wss://는 아직 지원하지 않습니다)".into());
        }
        crate::jsonfile::edit(&config_path(&self.dir), |cfg: &mut Config| -> std::io::Result<()> {
            cfg.server = server.clone();
            if let Some(t) = token {
                cfg.token = t.trim().to_string();
            }
            Ok(())
        })
        .map_err(|e| format!("설정을 저장할 수 없습니다: {e}"))?;
        self.update(|s| {
            s.generation += 1;
            s.messages.clear();
            s.reply = None;
            s.error.clear();
        });
        Ok(())
    }
}

/// 메시지 하나를 읽는다. 읽을 것이 없으면(읽기 시간 초과) None, 연결이 끊기면 Err.
fn read(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> Result<Option<Value>, String> {
    match ws.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
        Ok(Message::Close(frame)) => Err(match frame {
            Some(f) if f.code == tungstenite::protocol::frame::coding::CloseCode::from(4001) => "토큰이 맞지 않습니다".into(),
            Some(f) if !f.reason.is_empty() => format!("서버가 연결을 끊었습니다({})", f.reason),
            _ => "서버가 연결을 끊었습니다".into(),
        }),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(format!("연결이 끊겼습니다: {e}")),
    }
}
