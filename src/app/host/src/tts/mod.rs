//! 어시스턴트 음성(TTS): 어시스턴트 서버가 보내는 문장(`sentence`)을 이 PC에서 합성해 기본 출력 장치로 재생한다.
//! 대화는 서버가, 목소리는 이 PC가 맡는다(서버는 답을 문장으로 나눠 링크·기호·이모지를 지운 읽을 글만 보낸다).
//!
//! 모듈 구성
//!   mod.rs        설정(`tts.json`), 문장 대기열, 합성 스레드, 웹 콘솔용 상태, CLI(`toss-connector tts ...`)
//!   qwen3.rs      Qwen3-TTS(12Hz) ONNX 추론(모델 형식과 합성 순서는 그 파일 머리 주석)
//!   onnx_patch.rs GPU가 지원하지 않는 연산을 바꾸는 모델 고치기
//!   out.rs        재생(Linux PulseAudio, Windows WASAPI)
//!
//! 설정은 설정 디렉터리의 `tts.json`(`enabled`, `model`(모델 폴더), `speaker`, `language`, `device`("gpu"|"cpu"), `volume`(0~100))에 두고
//! 웹 콘솔에서 바꾼다(`POST /api/tts/config`). 켜기, 모델 폴더, 장치가 바뀌면 합성 스레드가 모델을 다시 불러온다.
//!
//! 순서: 같은 답의 문장은 받은 차례로 읽는다. 새 답이 시작되면(`reply_start`) 이전 답의 남은 문장과 재생 중인 소리를 버리고,
//! 대화를 초기화해도 버린다. 문장 하나는 조각으로 나눠 합성하는 대로 재생한다(GPU에서 첫 소리까지 약 0.4~0.5초).
//! 직전 문장의 합성이 실시간에 가까우면 소리를 2초쯤 모았다가(앞 문장 소리가 아직 그만큼 남아 있으면 바로), 실시간보다 느리면(CPU 등)
//! 문장을 다 만든 뒤 재생해 조각 사이가 끊기지 않게 한다.
//! 문장마다 소리가 실제로 들리기 시작한 순간과 다 들린 순간을 어시스턴트 서버에 알린다(`playback`, 덱이 자막을 재생에 맞춘다).
//! 모델을 불러 둔 동안은 서버에 목소리로 읽는다고 알린다(`voice`).

mod onnx_patch;
mod out;
mod qwen3;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use qwen3::{Device, Engine, Voice, SAMPLE_RATE};

/// 시험 재생 문장의 최대 길이
const TEST_LIMIT: usize = 300;

/// 음성 설정(`tts.json`)
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub model: String,
    pub speaker: String,
    pub language: String,
    pub device: String,
    pub volume: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: false, model: String::new(), speaker: String::new(), language: "auto".into(), device: "gpu".into(), volume: 80 }
    }
}

impl Settings {
    fn device(&self) -> Device {
        if self.device == "cpu" { Device::Cpu } else { Device::Gpu }
    }

    /// 모델을 다시 불러와야 하는 변경인지
    fn reload_for(&self, other: &Settings) -> bool {
        (self.enabled, &self.model, &self.device) != (other.enabled, &other.model, &other.device)
    }
}

/// 읽을 문장 하나
struct Job {
    reply: u64,
    /// 답 안의 문장 번호(서버의 `sentence.index`)
    index: u64,
    text: String,
}

#[derive(Default)]
struct State {
    settings: Settings,
    /// 설정이 바뀔 때마다 는다(합성 스레드가 보고 모델을 다시 불러온다)
    generation: u64,
    queue: VecDeque<Job>,
    /// 지금 읽고 있는(또는 읽을) 답
    reply: u64,
    /// 늘어나면 합성 중인 문장을 멈춘다
    cut: u64,
    /// "off", "loading", "ready", "error"
    status: &'static str,
    error: String,
    device: String,
    speakers: Vec<String>,
    languages: Vec<String>,
    speaking: bool,
    last: Value,
}

impl State {
    /// 목소리로 읽지 못하는 상태가 되었다고 대화창(어시스턴트 서버)에 알린다.
    fn voice_off(&self) {
        if let Some(a) = crate::assistant::get() {
            a.set_voice(false);
        }
    }
}

/// 문장 소리가 들리기 시작했거나(`start`) 다 들렸을 때(`end`) 어시스턴트 서버에 알리는 표지 알림(시험 재생은 알리지 않는다)
fn playback(job: &Job, state: &'static str) -> out::Notice {
    let (reply, index) = (job.reply, job.index);
    Box::new(move || {
        if reply != 0 {
            if let Some(a) = crate::assistant::get() {
                a.playback(reply, index, state);
            }
        }
    })
}

pub struct Tts {
    dir: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
    player: out::Player,
}

static GLOBAL: OnceLock<Tts> = OnceLock::new();

fn settings_path(dir: &Path) -> PathBuf {
    dir.join("tts.json")
}

/// 음성 스레드를 시작한다(데몬이 한 번 부른다).
pub fn spawn(dir: PathBuf) {
    let settings: Settings = crate::jsonfile::load(&settings_path(&dir)).ok().flatten().unwrap_or_default();
    let state = State { settings, status: "off", ..State::default() };
    let me = GLOBAL.get_or_init(|| Tts { dir, state: Mutex::new(state), changed: Condvar::new(), player: out::Player::start() });
    thread::Builder::new().name("tts".into()).spawn(move || me.run()).expect("음성 스레드");
}

/// 실행 중인 음성(데몬이 시작하지 않았으면 None)
pub fn get() -> Option<&'static Tts> {
    GLOBAL.get()
}

impl Tts {
    fn update(&self, change: impl FnOnce(&mut State)) {
        let mut s = self.state.lock().unwrap();
        change(&mut s);
        self.changed.notify_all();
    }

    /// 지금 읽는 답을 `reply`로 바꾼다. 다른 답이었으면 그 답의 남은 문장과 소리를 버린다.
    fn switch_to(&self, s: &mut State, reply: u64) {
        if s.reply != reply {
            s.reply = reply;
            s.queue.retain(|j| j.reply == reply);
            s.cut += 1;
            self.player.stop();
        }
    }

    /// 새 답이 시작되었다.
    pub fn begin(&self, reply: u64) {
        let mut s = self.state.lock().unwrap();
        self.switch_to(&mut s, reply);
    }

    /// 답의 문장 하나를 읽는다(꺼져 있으면 버린다).
    pub fn say(&self, reply: u64, index: u64, text: &str) {
        let text = text.trim();
        let mut s = self.state.lock().unwrap();
        if !s.settings.enabled || text.is_empty() {
            return;
        }
        self.switch_to(&mut s, reply);
        s.queue.push_back(Job { reply, index, text: text.to_string() });
        self.changed.notify_all();
    }

    /// 읽고 있는 것을 모두 멈춘다.
    pub fn stop(&self) {
        self.update(|s| {
            s.queue.clear();
            s.cut += 1;
        });
        self.player.stop();
    }

    /// 웹 콘솔의 시험 재생
    pub fn test(&self, text: &str) -> Result<(), String> {
        let text: String = text.trim().chars().take(TEST_LIMIT).collect();
        if text.is_empty() {
            return Err("읽을 문장이 없습니다".into());
        }
        let mut s = self.state.lock().unwrap();
        if s.status != "ready" {
            return Err(match s.status {
                "loading" => "모델을 불러오는 중입니다".into(),
                "error" => format!("모델을 쓸 수 없습니다: {}", s.error),
                _ => "음성이 꺼져 있습니다".into(),
            });
        }
        s.queue.clear();
        s.cut += 1;
        s.reply = 0;
        s.queue.push_back(Job { reply: 0, index: 0, text });
        self.player.stop();
        self.changed.notify_all();
        Ok(())
    }

    /// 설정을 바꾼다(`patch`에 있는 값만). 켜려면 모델 폴더에 필요한 파일이 있어야 한다.
    pub fn configure(&self, patch: &Value) -> Result<(), String> {
        let next = merge(self.state.lock().unwrap().settings.clone(), patch)?;
        if next.enabled {
            qwen3::check_dir(Path::new(&next.model))?;
        }
        crate::jsonfile::edit(&settings_path(&self.dir), |s: &mut Settings| -> std::io::Result<()> {
            *s = next.clone();
            Ok(())
        })
        .map_err(|e| format!("설정을 저장할 수 없습니다: {e}"))?;
        let mut s = self.state.lock().unwrap();
        if s.settings.reload_for(&next) {
            s.generation += 1;
            s.queue.clear();
            s.cut += 1;
            self.player.stop();
        }
        s.settings = next;
        self.changed.notify_all();
        Ok(())
    }

    /// 웹 콘솔용 상태
    pub fn snapshot(&self) -> Value {
        let s = self.state.lock().unwrap();
        json!({
            "settings": s.settings,
            "status": s.status,
            "error": s.error,
            "device": s.device,
            "speakers": s.speakers,
            "languages": s.languages,
            "speaking": s.speaking,
            "queued": s.queue.len(),
            "last": s.last,
        })
    }

    fn run(&self) {
        let mut engine: Option<Engine> = None;
        let mut loaded_for = u64::MAX;
        let mut ahead = Instant::now();
        let mut played_cut = u64::MAX;
        loop {
            let (generation, settings) = {
                let s = self.state.lock().unwrap();
                let s = self.changed.wait_while(s, |s| s.generation == loaded_for && (s.queue.is_empty() || engine.is_none())).unwrap();
                (s.generation, s.settings.clone())
            };
            if generation != loaded_for {
                engine = None;
                loaded_for = generation;
                self.load(&settings, &mut engine);
                continue;
            }
            let Some(e) = engine.as_mut() else { continue };
            let (job, cut, voice, volume) = {
                let mut s = self.state.lock().unwrap();
                let Some(job) = s.queue.pop_front() else { continue };
                s.speaking = true;
                let voice = Voice { speaker: s.settings.speaker.clone(), language: s.settings.language.clone() };
                (job, s.cut, voice, s.settings.volume as f32 / 100.0)
            };
            if cut != played_cut {
                ahead = Instant::now();
                played_cut = cut;
            }
            let preroll = e.preroll().map(|s| (s * SAMPLE_RATE as f64) as usize);
            let mut held: Vec<f32> = Vec::new();
            let mut playing = false;
            let queue = |held: &mut Vec<f32>, ahead: &mut Instant| {
                let now = Instant::now();
                *ahead = (*ahead).max(now) + std::time::Duration::from_secs_f64(held.len() as f64 / SAMPLE_RATE as f64);
                self.player.play(held, volume);
                held.clear();
            };
            let result = e.speak(&job.text, &voice, &mut |pcm| {
                if self.state.lock().unwrap().cut != cut {
                    return false;
                }
                held.extend_from_slice(pcm);
                let queued = (ahead.saturating_duration_since(Instant::now()).as_secs_f64() * SAMPLE_RATE as f64) as usize;
                if playing || preroll.is_some_and(|p| held.len() + queued >= p) {
                    if !playing {
                        self.player.mark(playback(&job, "start"));
                    }
                    queue(&mut held, &mut ahead);
                    playing = true;
                }
                true
            });
            if self.state.lock().unwrap().cut == cut {
                if !held.is_empty() {
                    if !playing {
                        self.player.mark(playback(&job, "start"));
                    }
                    queue(&mut held, &mut ahead);
                    playing = true;
                }
                if playing {
                    self.player.mark(playback(&job, "end"));
                }
            }
            self.update(|s| {
                s.speaking = false;
                match result {
                    Ok(stats) => {
                        s.last = json!({
                            "text": job.text.chars().take(80).collect::<String>(),
                            "seconds": stats.frames as f64 / 12.5,
                            "first_audio": stats.first_audio.as_secs_f64(),
                            "rtf": stats.rtf(),
                        })
                    }
                    Err(e) => {
                        eprintln!("음성: 합성하지 못했습니다: {e}");
                        s.error = e;
                    }
                }
            });
        }
    }

    fn load(&self, settings: &Settings, engine: &mut Option<Engine>) {
        if !settings.enabled || settings.model.is_empty() {
            self.update(|s| {
                s.status = "off";
                s.voice_off();
                s.error.clear();
                s.device.clear();
            });
            return;
        }
        self.update(|s| {
            s.status = "loading";
            s.voice_off();
            s.error.clear();
        });
        let started = Instant::now();
        match Engine::load(Path::new(&settings.model), settings.device()) {
            Ok(mut e) => {
                e.warm_up();
                eprintln!("음성: 모델을 불러왔습니다({}, {}, {:.1}초)", settings.model, e.device().name(), started.elapsed().as_secs_f32());
                self.update(|s| {
                    s.status = "ready";
                    if let Some(a) = crate::assistant::get() {
                        a.set_voice(true);
                    }
                    s.device = e.device().name().into();
                    s.speakers = e.speakers();
                    s.languages = e.languages();
                });
                *engine = Some(e);
            }
            Err(why) => {
                eprintln!("음성: 모델을 불러오지 못했습니다: {why}");
                self.update(|s| {
                    s.status = "error";
                    s.voice_off();
                    s.error = why;
                });
            }
        }
    }
}

/// 설정에 `patch`의 값을 덮어쓴다(형식이 틀린 값은 거절).
fn merge(mut next: Settings, patch: &Value) -> Result<Settings, String> {
    if let Some(v) = patch.get("enabled") {
        next.enabled = v.as_bool().ok_or("enabled는 true나 false여야 합니다")?;
    }
    if let Some(v) = patch.get("model") {
        next.model = v.as_str().ok_or("model은 문자열이어야 합니다")?.trim().to_string();
    }
    if let Some(v) = patch.get("speaker") {
        next.speaker = v.as_str().ok_or("speaker는 문자열이어야 합니다")?.trim().to_lowercase();
    }
    if let Some(v) = patch.get("language") {
        next.language = v.as_str().ok_or("language는 문자열이어야 합니다")?.trim().to_lowercase();
    }
    if let Some(v) = patch.get("device") {
        next.device = match v.as_str() {
            Some(d @ ("gpu" | "cpu")) => d.to_string(),
            _ => return Err("device는 gpu나 cpu여야 합니다".into()),
        };
    }
    if let Some(v) = patch.get("volume") {
        next.volume = v.as_u64().filter(|v| *v <= 100).ok_or("volume은 0~100이어야 합니다")? as u8;
    }
    if next.enabled && next.model.is_empty() {
        return Err("모델 폴더를 먼저 정하세요".into());
    }
    Ok(next)
}

/// `toss-connector tts ...` CLI.
pub fn cli(rest: &[String]) {
    let result = match rest.first().map(String::as_str) {
        Some("inspect") => qwen3::inspect(Path::new(rest.get(1).map(String::as_str).unwrap_or("."))),
        Some("say") => say(&rest[1..]),
        _ => Err("사용법:\n  toss-connector tts inspect <모델 폴더>\n  toss-connector tts say <모델 폴더> <문장> [--cpu] [--speaker 이름] [--language 언어] [--out 파일.wav]".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// 한 문장을 두 번 합성해 걸린 시간을 보이고, `--out`이 있으면 두 번째 소리를 WAV로, 없으면 스피커로 재생한다.
fn say(args: &[String]) -> Result<(), String> {
    let (mut dir, mut text, mut out, mut device, mut voice) = (None, None, None, Device::Gpu, Voice::default());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--cpu" => device = Device::Cpu,
            "--speaker" => voice.speaker = it.next().cloned().unwrap_or_default(),
            "--language" => voice.language = it.next().cloned().unwrap_or_default(),
            "--out" => out = it.next().cloned(),
            _ if dir.is_none() => dir = Some(a.clone()),
            _ if text.is_none() => text = Some(a.clone()),
            other => return Err(format!("알 수 없는 인자: {other}")),
        }
    }
    let (dir, text) = (dir.ok_or("모델 폴더가 필요합니다")?, text.ok_or("문장이 필요합니다")?);
    let started = Instant::now();
    let mut engine = Engine::load(Path::new(&dir), device)?;
    eprintln!("불러옴: {:.1}초, 장치 {}, 화자 {}", started.elapsed().as_secs_f32(), engine.device().name(), engine.speakers().join(", "));
    let mut wave: Vec<f32> = Vec::new();
    for round in 0..2 {
        wave.clear();
        let stats = engine.speak(&text, &voice, &mut |pcm| {
            wave.extend_from_slice(pcm);
            true
        })?;
        eprintln!(
            "{}회: 입력 {}, 프레임 {} ({:.2}초 분량), 첫 소리 {:.2}초, 전체 {:.2}초, 실시간 대비 {:.2}배 (talker {:.2}, predictor {:.2}, 보코더 {:.2})",
            round + 1,
            stats.prompt,
            stats.frames,
            stats.frames as f32 / 12.5,
            stats.first_audio.as_secs_f32(),
            stats.total.as_secs_f32(),
            stats.rtf(),
            stats.talker.as_secs_f32(),
            stats.predictor.as_secs_f32(),
            stats.vocoder.as_secs_f32()
        );
    }
    match out {
        Some(out) => {
            write_wav(Path::new(&out), &wave).map_err(|e| e.to_string())?;
            eprintln!("저장: {out}");
        }
        None => {
            let player = out::Player::start();
            player.play(&wave, 1.0);
            thread::sleep(std::time::Duration::from_secs_f32(wave.len() as f32 / SAMPLE_RATE as f32 + 5.0));
        }
    }
    Ok(())
}

/// 모노 16비트 WAV로 저장한다.
fn write_wav(path: &Path, wave: &[f32]) -> std::io::Result<()> {
    let data: Vec<u8> = wave.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut file = Vec::with_capacity(44 + data.len());
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    file.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    std::fs::write(path, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_switch_model_and_device_changes_reload() {
        let base = Settings { enabled: true, model: "/m".into(), ..Settings::default() };
        assert!(!base.reload_for(&Settings { volume: 10, speaker: "sohee".into(), language: "korean".into(), ..base.clone() }));
        assert!(base.reload_for(&Settings { device: "cpu".into(), ..base.clone() }));
        assert!(base.reload_for(&Settings { model: "/n".into(), ..base.clone() }));
        assert!(base.reload_for(&Settings { enabled: false, ..base.clone() }));
    }

    #[test]
    fn settings_fill_in_defaults() {
        let s: Settings = serde_json::from_str(r#"{"enabled": true, "model": "/m"}"#).unwrap();
        assert_eq!((s.device.as_str(), s.volume, s.language.as_str()), ("gpu", 80, "auto"));
    }

    #[test]
    fn patches_are_checked() {
        let base = Settings::default();
        let s = merge(base.clone(), &json!({ "model": " /m ", "speaker": "Sohee", "volume": 55, "device": "cpu" })).unwrap();
        assert_eq!((s.model.as_str(), s.speaker.as_str(), s.volume, s.device.as_str()), ("/m", "sohee", 55, "cpu"));
        assert!(merge(base.clone(), &json!({ "volume": 101 })).is_err());
        assert!(merge(base.clone(), &json!({ "device": "tpu" })).is_err());
        assert!(merge(base.clone(), &json!({ "enabled": true })).is_err(), "모델 폴더 없이 켤 수 없다");
        assert!(merge(base, &json!({ "enabled": "yes" })).is_err());
    }
}
