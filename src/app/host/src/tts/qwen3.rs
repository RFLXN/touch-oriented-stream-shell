//! Qwen3-TTS(12Hz) ONNX 추론. 모델 폴더는 NeuralCodecs/OnnxTools의 `export_qwen3.py`가 내보낸 형식이다
//! (공개 모델: Hugging Face `NeuralCodecs/Qwen3-TTS-12Hz-*-ONNX`, 보코더는 `NeuralCodecs/Qwen3-TTS-12Hz-Codec-ONNX`).
//! 공식 미세 조정(`finetuning/sft_12hz.py`)으로 만든 목소리는 CustomVoice 모델과 같은 구조라 같은 도구로 내보내 그대로 쓴다.
//!
//! 모델 폴더의 파일
//!   config.json           모델 설정(특수 토큰 번호, 화자 `talker_config.spk_id`, 언어 `codec_language_id`, 크기)
//!   vocab.json, merges.txt  Qwen2 BPE 토크나이저(같은 폴더의 `tokenizer.json`은 쓰지 않는다. 내보내기 도구가 만들지 않으므로 직접 구성한다)
//!   text_embed.onnx       `text_ids` [1,T] → `text_embeds` [1,T,H] (텍스트 임베딩과 투영)
//!   codec_embed.onnx      `codec_ids` [1,T] → `codec_embeds` [1,T,H] (코덱 토큰 임베딩. 화자도 이 표의 한 줄이다)
//!   talker.onnx           말하는 LM(Qwen3, 28층). 미리 넣기와 한 걸음을 한 그래프로 하며 KV 캐시는 고정 크기 버퍼를 입력과 출력에 함께 묶어 제자리에서 고친다
//!                         (`com.microsoft::GroupQueryAttention`. `seqlens_k`는 이번 호출 뒤의 전체 길이 - 1, `total_sequence_length`는 버퍼 크기)
//!   code_predictor.onnx   한 프레임의 나머지 15개 코드북을 고르고(샘플링 포함) 다음 talker 입력(코드 임베딩의 합 + 텍스트 줄)을 낸다
//!   vocoder.onnx          `audio_codes` [1,F,16] → `waveform` [1,1,F*1920] (24kHz). 같은 폴더나 부모 폴더 둘 안의 `codec/`에 있어도 된다
//!
//! 한 문장의 합성(공식 `generate_custom_voice`의 비스트리밍 입력 배치와 같다)
//!   1. 텍스트 `<|im_start|>assistant\n{문장}<|im_end|>\n<|im_start|>assistant\n`를 토큰으로 바꾼다.
//!   2. talker 입력을 만든다: 역할 머리(텍스트 3개) + 코덱 머리([nothink, think_bos, think_eos] 또는 언어를 고르면
//!      [think, think_bos, 언어, think_eos], 이어 화자, pad)에 tts_pad를(마지막은 tts_bos를) 더한 것 + 문장 토큰마다 (텍스트 + 코덱 pad)
//!      + (tts_eos + 코덱 pad) + (tts_pad + 코덱 bos).
//!   3. 미리 넣기 뒤 프레임마다: talker의 마지막 logits에서 첫 코드를 고르고(반복 벌점 1.05, 2048 이상은 끝 토큰만 허용, 처음 2프레임은
//!      끝내지 않음, 온도 0.9, top-k 50) 끝 토큰이면 멈춘다. code_predictor로 나머지 코드와 다음 입력을 얻어 talker를 한 걸음 돌린다.
//!   4. 모은 코드를 보코더로 바꾼다. 보코더는 인과적이라 앞 25프레임을 문맥으로 붙여 조각마다 풀고 문맥 부분 소리는 버린다(공식 `chunked_decode`와 같은 방식).
//!      첫 조각은 짧게 해 재생을 빨리 시작한다.
//!
//! 장치: `Device::Gpu`면 ONNX Runtime의 WebGPU 실행 공급자(Linux는 Dawn → Vulkan, Windows는 D3D12)를 쓰고, 그래프를 올리지 못하면 CPU로 돌린다.
//! KV 캐시는 장치 메모리에 둔다. 0.6B 모델은 CPU로는 실시간보다 느리다(8코어 데스크톱에서도 실시간의 1.5배쯤 걸린다는 보고가 있다).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(feature = "gpu")]
use ort::ep::{self, ArbitrarilyConfigurableExecutionProvider};
use ort::memory::{AllocationDevice, Allocator, AllocatorType, MemoryInfo, MemoryType};
use ort::session::{IoBinding, Session};
use ort::value::{DynTensor, Tensor};
use serde_json::Value;
use tokenizers::models::bpe::BPE;
use tokenizers::normalizers::unicode::NFC;
use tokenizers::pre_tokenizers::byte_level::ByteLevel;
use tokenizers::pre_tokenizers::sequence::Sequence;
use tokenizers::pre_tokenizers::split::{Split, SplitPattern};
use tokenizers::{SplitDelimiterBehavior, Tokenizer};

/// 출력 표본율
pub const SAMPLE_RATE: u32 = 24_000;
/// 코덱 한 프레임의 표본 수(12.5Hz)
const FRAME_SAMPLES: usize = 1920;
/// KV 캐시 버퍼의 위치 수(문장 하나의 입력과 프레임이 들어가야 한다)
const CAPACITY: usize = 1024;
/// 보코더 조각에 앞에 붙이는 문맥 프레임 수
const LEFT_CONTEXT: usize = 25;
/// 첫 조각의 프레임 수와 조각의 최대 프레임 수. 조각은 지금까지 낸 양만큼(최대까지) 커진다: 앞 조각이 재생되는 동안 다음 조각을 만들 수 있게
const FIRST_CHUNK: usize = 6;
const CHUNK: usize = 24;
/// 직전 문장의 속도(실시간 대비)에 따라 재생을 시작하기 전에 모아 둘 소리 길이: 넉넉히 빠르면 바로, 아슬아슬하면 조금 모았다가,
/// 실시간보다 느리면 문장을 다 만든 뒤 재생한다(조각 사이가 끊기지 않게)
const FAST_RTF: f64 = 0.75;
const SLOW_RTF: f64 = 1.0;
const PREROLL_SECONDS: f64 = 2.0;
/// Qwen2 BPE의 낱말 나누기 정규식
const SPLIT: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";

/// 첫 코드(talker) 샘플링 값. 공식 `generation_config.json`의 기본값
const TEMPERATURE: f32 = 0.9;
const TOP_K: usize = 50;
const REPETITION_PENALTY: f32 = 1.05;
const MIN_FRAMES: usize = 2;

/// 추론에 쓸 장치
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    Gpu,
    Cpu,
}

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Device::Gpu => "gpu",
            Device::Cpu => "cpu",
        }
    }
}

/// config.json에서 쓰는 값
#[derive(Clone, Debug)]
struct Config {
    im_start: i64,
    assistant: i64,
    newline: i64,
    tts_bos: i64,
    tts_eos: i64,
    tts_pad: i64,
    codec_bos: i64,
    codec_eos: i64,
    codec_pad: i64,
    think: i64,
    nothink: i64,
    think_bos: i64,
    think_eos: i64,
    languages: Vec<(String, i64)>,
    speakers: Vec<(String, i64)>,
    hidden: usize,
    layers: usize,
    kv_heads: usize,
    head_dim: usize,
    vocab: usize,
    groups: usize,
}

impl Config {
    fn parse(v: &Value) -> Result<Config, String> {
        let t = &v["talker_config"];
        let id = |v: &Value, k: &str| v[k].as_i64().ok_or_else(|| format!("config.json에 {k}가 없습니다"));
        let n = |k: &str| t[k].as_u64().map(|x| x as usize).ok_or_else(|| format!("config.json에 talker_config.{k}가 없습니다"));
        let table = |k: &str| -> Vec<(String, i64)> {
            let mut list: Vec<(String, i64)> = t[k].as_object().map(|o| o.iter().filter_map(|(name, id)| Some((name.to_lowercase(), id.as_i64()?))).collect()).unwrap_or_default();
            list.sort();
            list
        };
        Ok(Config {
            im_start: id(v, "im_start_token_id")?,
            assistant: id(v, "assistant_token_id")?,
            newline: 198,
            tts_bos: id(v, "tts_bos_token_id")?,
            tts_eos: id(v, "tts_eos_token_id")?,
            tts_pad: id(v, "tts_pad_token_id")?,
            codec_bos: id(t, "codec_bos_id")?,
            codec_eos: id(t, "codec_eos_token_id")?,
            codec_pad: id(t, "codec_pad_id")?,
            think: id(t, "codec_think_id")?,
            nothink: id(t, "codec_nothink_id")?,
            think_bos: id(t, "codec_think_bos_id")?,
            think_eos: id(t, "codec_think_eos_id")?,
            languages: table("codec_language_id"),
            speakers: table("spk_id"),
            hidden: n("hidden_size")?,
            layers: n("num_hidden_layers")?,
            kv_heads: n("num_key_value_heads")?,
            head_dim: n("head_dim")?,
            vocab: n("vocab_size")?,
            groups: n("num_code_groups")?,
        })
    }
}

/// 한 문장을 합성한 결과
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub frames: usize,
    pub prompt: usize,
    /// 첫 소리 조각이 나오기까지 걸린 시간
    pub first_audio: Duration,
    pub total: Duration,
    /// 단계별로 쓴 시간(talker, code_predictor, 보코더)
    pub talker: Duration,
    pub predictor: Duration,
    pub vocoder: Duration,
}

impl Stats {
    /// 소리 길이 대비 걸린 시간(1보다 작으면 실시간보다 빠르다)
    pub fn rtf(&self) -> f64 {
        let audio = self.frames as f64 / 12.5;
        if audio > 0.0 { self.total.as_secs_f64() / audio } else { 0.0 }
    }
}

/// 합성할 때 고르는 값
#[derive(Clone, Debug, Default)]
pub struct Voice {
    /// 화자 이름(config.json의 `spk_id`). 없거나 모르는 이름이면 첫 화자
    pub speaker: String,
    /// 언어(config.json의 `codec_language_id`). 비우거나 "auto"면 모델이 정한다(미세 조정한 목소리는 auto를 권한다)
    pub language: String,
}

/// 불러온 모델
pub struct Engine {
    cfg: Config,
    tokenizer: Tokenizer,
    text_embed: Session,
    codec_embed: Session,
    talker: Session,
    predictor: Session,
    vocoder: Option<Vocoder>,
    cache: Vec<DynTensor>,
    device: Device,
    rng: u64,
    /// 지금 합성 중인 문장의 단계별 시간
    spent: Stats,
    /// 직전 문장의 실시간 대비 속도(처음에는 GPU면 0, CPU면 느리다고 본다)
    last_rtf: f64,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// 보코더 파일: 모델 폴더, 또는 모델 폴더와 그 부모 둘의 `codec/`
fn vocoder_path(dir: &Path) -> Option<PathBuf> {
    std::iter::once(dir.join("vocoder.onnx")).chain(dir.ancestors().take(3).map(|d| d.join("codec").join("vocoder.onnx"))).find(|p| p.exists())
}

/// 모델 폴더에 필요한 파일이 있는지 확인한다.
pub fn check_dir(dir: &Path) -> Result<(), String> {
    for f in ["config.json", "vocab.json", "merges.txt", "text_embed.onnx", "codec_embed.onnx", "talker.onnx", "code_predictor.onnx"] {
        if !dir.join(f).exists() {
            return Err(format!("모델 폴더에 {f}가 없습니다: {}", dir.display()));
        }
    }
    vocoder_path(dir).map(|_| ()).ok_or_else(|| format!("보코더(vocoder.onnx)를 찾을 수 없습니다: {}", dir.display()))
}

fn tokenizer(dir: &Path) -> Result<Tokenizer, String> {
    let bpe = BPE::from_file(&dir.join("vocab.json").to_string_lossy(), &dir.join("merges.txt").to_string_lossy()).build().map_err(err)?;
    let mut tok = Tokenizer::new(bpe);
    tok.with_normalizer(Some(NFC));
    let split = Split::new(SplitPattern::Regex(SPLIT.into()), SplitDelimiterBehavior::Isolated, false).map_err(err)?;
    tok.with_pre_tokenizer(Some(Sequence::new(vec![split.into(), ByteLevel::new(false, true, false).into()])));
    Ok(tok)
}

/// ONNX Runtime 환경. 프로세스에 하나만 만들 수 있으므로 처음 만든 것을 계속 쓴다(모델을 다시 불러올 때도).
pub(super) fn environment() -> Result<ort::environment::Environment, String> {
    static ENV: std::sync::Mutex<Option<ort::environment::Environment>> = std::sync::Mutex::new(None);
    let mut env = ENV.lock().unwrap();
    if let Some(e) = env.as_ref() {
        return Ok(e.clone());
    }
    let e = ort::init().with_name("toss-connector").build().map_err(err)?;
    *env = Some(e.clone());
    Ok(e)
}

fn open(env: &ort::environment::Environment, path: &Path, device: Device) -> Result<Session, String> {
    let mut builder = Session::builder(env).map_err(err)?;
    if std::env::var_os("TOSS_TTS_VERBOSE").is_some() {
        builder = builder.with_log_level(ort::logging::LogLevel::Verbose).map_err(err)?;
    }
    let builder = match device {
        #[cfg(feature = "gpu")]
        Device::Gpu => {
            #[cfg(windows)]
            let backend = ep::webgpu::DawnBackendType::D3D12;
            #[cfg(not(windows))]
            let backend = ep::webgpu::DawnBackendType::Vulkan;
            builder.with_execution_providers([ep::WebGPU::default().with_dawn_backend_type(backend).with_arbitrary_config("enableInt64", "1").build().error_on_failure()]).map_err(err)?
        }
        #[cfg(not(feature = "gpu"))]
        Device::Gpu => return Err("이 빌드에는 GPU 지원이 없습니다(cargo 기능 gpu)".into()),
        Device::Cpu => builder,
    };
    let mut builder = builder;
    if device == Device::Gpu {
        let patched = std::fs::read(path).ok().and_then(|bytes| super::onnx_patch::replace_or(&bytes));
        if let Some(model) = patched {
            match builder.commit_from_memory(&model) {
                Ok(session) => return Ok(session),
                Err(e) => eprintln!("음성: {}의 고친 모델을 불러오지 못해 원래 모델을 씁니다: {e}", path.display()),
            }
        }
    }
    builder.commit_from_file(path).map_err(|e| format!("{}: {e}", path.display()))
}

impl Engine {
    /// 모델을 불러온다. GPU를 고르면 WebGPU로 올려 보고, 실패하면 CPU로 다시 불러온다(`device()`가 실제 장치).
    pub fn load(dir: &Path, device: Device) -> Result<Engine, String> {
        check_dir(dir)?;
        let cfg: Value = serde_json::from_slice(&std::fs::read(dir.join("config.json")).map_err(err)?).map_err(err)?;
        let cfg = Config::parse(&cfg)?;
        let tokenizer = tokenizer(dir)?;
        let env = environment()?;
        let try_load = |device: Device| -> Result<Engine, String> {
            let on = |stage: &str| if std::env::var("TOSS_TTS_CPU").is_ok_and(|v| v.split(',').any(|s| s == stage)) { Device::Cpu } else { device };
            let talker = open(&env, &dir.join("talker.onnx"), on("talker"))?;
            let cache = Engine::allocate(&talker, &cfg, on("talker"))?;
            Ok(Engine {
                text_embed: open(&env, &dir.join("text_embed.onnx"), Device::Cpu)?,
                codec_embed: open(&env, &dir.join("codec_embed.onnx"), Device::Cpu)?,
                predictor: open(&env, &dir.join("code_predictor.onnx"), on("predictor"))?,
                vocoder: Some(Vocoder { session: open(&env, &vocoder_path(dir).expect("확인함"), Device::Cpu)?, groups: cfg.groups }),
                talker,
                cache,
                cfg: cfg.clone(),
                tokenizer: tokenizer.clone(),
                device,
                rng: seed(),
                spent: Stats::default(),
                last_rtf: if device == Device::Gpu { 0.0 } else { 2.0 },
            })
        };
        match device {
            Device::Cpu => try_load(Device::Cpu),
            Device::Gpu => try_load(Device::Gpu).or_else(|why| {
                eprintln!("음성: GPU(WebGPU)에 모델을 올리지 못해 CPU로 돌립니다: {why}");
                try_load(Device::Cpu)
            }),
        }
    }

    fn allocate(talker: &Session, cfg: &Config, device: Device) -> Result<Vec<DynTensor>, String> {
        let allocator = match device {
            Device::Gpu => Allocator::new(talker, MemoryInfo::new(AllocationDevice::WEBGPU_BUFFER, 0, AllocatorType::Device, MemoryType::Default).map_err(err)?).map_err(err)?,
            Device::Cpu => Allocator::default(),
        };
        (0..cfg.layers * 2)
            .map(|_| Tensor::<f32>::new(&allocator, [1usize, cfg.kv_heads, CAPACITY, cfg.head_dim]).map(|t| t.upcast()).map_err(err))
            .collect()
    }

    /// 실제로 쓰는 장치
    pub fn device(&self) -> Device {
        self.device
    }

    /// 재생을 시작하기 전에 모아 둘 소리 길이(초). None이면 문장을 다 만든 뒤 재생한다(직전 문장의 속도 기준)
    pub fn preroll(&self) -> Option<f64> {
        if self.last_rtf < FAST_RTF {
            Some(0.0)
        } else if self.last_rtf < SLOW_RTF {
            Some(PREROLL_SECONDS)
        } else {
            None
        }
    }

    /// 짧은 문장을 한 번 합성해 버린다. GPU는 처음 돌릴 때 셰이더를 만드느라 느리므로 첫 답이 늦지 않게 미리 한다.
    pub fn warm_up(&mut self) {
        let voice = Voice::default();
        if let Err(e) = self.speak("안녕하세요.", &voice, &mut |_| true) {
            eprintln!("음성: 예열하지 못했습니다: {e}");
        }
    }

    /// 고를 수 있는 화자 이름
    pub fn speakers(&self) -> Vec<String> {
        self.cfg.speakers.iter().map(|(n, _)| n.clone()).collect()
    }

    /// 고를 수 있는 언어 이름("auto" 제외)
    pub fn languages(&self) -> Vec<String> {
        self.cfg.languages.iter().map(|(n, _)| n.clone()).collect()
    }

    fn tokens(&self, text: &str) -> Result<Vec<i64>, String> {
        let enc = self.tokenizer.encode(text, false).map_err(err)?;
        Ok(enc.get_ids().iter().map(|&i| i as i64).collect())
    }

    fn embed(session: &mut Session, input: &str, ids: &[i64]) -> Result<Vec<f32>, String> {
        let t = Tensor::from_array(([1usize, ids.len()], ids.to_vec())).map_err(err)?;
        let out = session.run(ort::inputs![input => t]).map_err(err)?;
        let (_, data) = out[0].try_extract_tensor::<f32>().map_err(err)?;
        Ok(data.to_vec())
    }

    /// talker 입력(미리 넣을 임베딩 [S*H])과 tts_pad 임베딩([H])
    fn prompt(&mut self, text: &[i64], voice: &Voice) -> Result<(Vec<f32>, Vec<f32>), String> {
        let c = self.cfg.clone();
        let h = c.hidden;
        let special = Engine::embed(&mut self.text_embed, "text_ids", &[c.tts_bos, c.tts_eos, c.tts_pad])?;
        let (tts_bos, tts_eos, tts_pad) = (&special[0..h], &special[h..2 * h], &special[2 * h..3 * h]);
        let language = c.languages.iter().find(|(n, _)| *n == voice.language.to_lowercase()).map(|(_, id)| *id);
        let mut codec = match language {
            Some(lang) => vec![c.think, c.think_bos, lang, c.think_eos],
            None => vec![c.nothink, c.think_bos, c.think_eos],
        };
        let speaker = c.speakers.iter().find(|(n, _)| *n == voice.speaker.to_lowercase()).or(c.speakers.first());
        if let Some((_, id)) = speaker {
            codec.push(*id);
        }
        codec.extend([c.codec_pad, c.codec_bos]);
        let codec_rows = Engine::embed(&mut self.codec_embed, "codec_ids", &codec)?;
        let codec_row = |i: usize| &codec_rows[i * h..(i + 1) * h];
        let (pad_row, bos_row) = (codec_row(codec.len() - 2), codec_row(codec.len() - 1));

        let mut ids = vec![c.im_start, c.assistant, c.newline];
        ids.extend(text);
        let role_and_text = Engine::embed(&mut self.text_embed, "text_ids", &ids)?;
        let sum = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<f32>>();

        let mut out = Vec::with_capacity((3 + codec.len() + text.len() + 2) * h);
        out.extend_from_slice(&role_and_text[..3 * h]);
        for i in 0..codec.len() - 1 {
            let tts = if i + 2 < codec.len() { tts_pad } else { tts_bos };
            out.extend(sum(tts, codec_row(i)));
        }
        for i in 0..text.len() {
            out.extend(sum(&role_and_text[(3 + i) * h..(4 + i) * h], pad_row));
        }
        out.extend(sum(tts_eos, pad_row));
        out.extend(sum(tts_pad, bos_row));
        Ok((out, tts_pad.to_vec()))
    }

    /// talker를 돌린다. `embeds`는 [T*H], `position`은 이번 호출 뒤의 전체 길이 - 1. 마지막 위치의 logits와 hidden을 돌려준다.
    fn talk(&mut self, embeds: Vec<f32>, position: usize) -> Result<(Vec<f32>, Vec<f32>), String> {
        let h = self.cfg.hidden;
        let t = embeds.len() / h;
        let mut binding: IoBinding = self.talker.create_binding().map_err(err)?;
        binding.bind_input("inputs_embeds", &Tensor::from_array(([1usize, t, h], embeds)).map_err(err)?).map_err(err)?;
        binding.bind_input("seqlens_k", &Tensor::from_array(([1usize], vec![position as i32])).map_err(err)?).map_err(err)?;
        binding.bind_input("total_sequence_length", &Tensor::from_array((Vec::<usize>::new(), vec![CAPACITY as i32])).map_err(err)?).map_err(err)?;
        for (i, kv) in self.cache.iter_mut().enumerate() {
            let (layer, part) = (i / 2, if i % 2 == 0 { "key" } else { "value" });
            binding.bind_input(format!("past_key_values.{layer}.{part}"), kv).map_err(err)?;
            binding.bind_output(format!("present.{layer}.{part}"), &mut *kv).map_err(err)?;
        }
        let cpu = MemoryInfo::new(AllocationDevice::CPU, 0, AllocatorType::Device, MemoryType::Default).map_err(err)?;
        binding.bind_output_to_device("logits", &cpu).map_err(err)?;
        binding.bind_output_to_device("hidden_states", &cpu).map_err(err)?;
        let started = Instant::now();
        let out = self.talker.run_binding(&binding).map_err(err)?;
        let (_, logits) = out["logits"].try_extract_tensor::<f32>().map_err(err)?;
        let (_, hidden) = out["hidden_states"].try_extract_tensor::<f32>().map_err(err)?;
        let v = self.cfg.vocab;
        let result = (logits[(t - 1) * v..t * v].to_vec(), hidden[(t - 1) * h..t * h].to_vec());
        drop(out);
        self.spent.talker += started.elapsed();
        Ok(result)
    }

    /// 나머지 코드북을 고르고 다음 talker 입력을 얻는다.
    fn predict(&mut self, hidden: &[f32], first: i64, text: &[f32]) -> Result<(Vec<i64>, Vec<f32>), String> {
        let h = self.cfg.hidden;
        let uniforms: Vec<f32> = (0..self.cfg.groups - 1).map(|_| self.uniform()).collect();
        let started = Instant::now();
        let out = self
            .predictor
            .run(ort::inputs![
                "talker_hidden" => Tensor::from_array(([1usize, h], hidden.to_vec())).map_err(err)?,
                "first_code" => Tensor::from_array(([1usize, 1], vec![first])).map_err(err)?,
                "text_embed" => Tensor::from_array(([1usize, h], text.to_vec())).map_err(err)?,
                "do_sample" => Tensor::from_array(([1usize], vec![true])).map_err(err)?,
                "temperature" => Tensor::from_array(([1usize], vec![TEMPERATURE])).map_err(err)?,
                "top_k" => Tensor::from_array(([1usize], vec![TOP_K as i64])).map_err(err)?,
                "top_p" => Tensor::from_array(([1usize], vec![1.0f32])).map_err(err)?,
                "uniforms" => Tensor::from_array(([1usize, self.cfg.groups - 1], uniforms)).map_err(err)?,
            ])
            .map_err(err)?;
        let (_, codes) = out["codes"].try_extract_tensor::<i64>().map_err(err)?;
        let (_, next) = out["next_embeds"].try_extract_tensor::<f32>().map_err(err)?;
        let result = (codes.to_vec(), next.to_vec());
        drop(out);
        self.spent.predictor += started.elapsed();
        Ok(result)
    }

    fn uniform(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// 첫 코드를 고른다.
    fn sample_first(&mut self, logits: &[f32], history: &[i64]) -> i64 {
        let eos = self.cfg.codec_eos as usize;
        let mut scored: Vec<(f32, usize)> = Vec::with_capacity(logits.len());
        let seen: HashSet<i64> = history.iter().copied().collect();
        for (i, &l) in logits.iter().enumerate() {
            let allowed = i < self.cfg.vocab - 1024 || (i == eos && history.len() >= MIN_FRAMES);
            if !allowed || !l.is_finite() {
                continue;
            }
            let l = if seen.contains(&(i as i64)) { if l > 0.0 { l / REPETITION_PENALTY } else { l * REPETITION_PENALTY } } else { l };
            scored.push((l / TEMPERATURE, i));
        }
        sample_top_k(&mut scored, TOP_K, self.uniform())
    }

    /// 한 문장을 합성한다. 소리 조각이 나올 때마다 `on_audio`를 부르며, 그것이 false를 돌려주면 멈춘다.
    /// 코드 생성(talker, code_predictor)과 보코더는 따로 돌린다: 보코더 스레드가 앞 조각을 소리로 바꾸는 동안 다음 프레임을 만든다.
    pub fn speak(&mut self, text: &str, voice: &Voice, on_audio: &mut (dyn FnMut(&[f32]) -> bool + Send)) -> Result<Stats, String> {
        let started = Instant::now();
        let text = text.trim();
        let tokens = self.tokens(text)?;
        if tokens.is_empty() {
            return Ok(Stats::default());
        }
        let mut vocoder = self.vocoder.take().ok_or("보코더가 없습니다")?;
        self.spent = Stats::default();
        let stop = AtomicBool::new(false);
        let first_audio: Mutex<Option<Duration>> = Mutex::new(None);
        let (tx, rx) = mpsc::channel::<Chunk>();
        let (made, decoded) = thread::scope(|scope| {
            let worker = scope.spawn(|| -> Result<Duration, String> {
                let mut spent = Duration::ZERO;
                for chunk in rx {
                    if stop.load(Ordering::SeqCst) {
                        continue;
                    }
                    let t = Instant::now();
                    let wave = vocoder.decode(&chunk)?;
                    spent += t.elapsed();
                    first_audio.lock().unwrap().get_or_insert_with(|| started.elapsed());
                    if !on_audio(&wave) {
                        stop.store(true, Ordering::SeqCst);
                    }
                }
                Ok(spent)
            });
            let made = self.generate(text, &tokens, voice, &stop, tx);
            let decoded = worker.join().unwrap_or_else(|_| Err("보코더 스레드가 멈췄습니다".into()));
            (made, decoded)
        });
        self.vocoder = Some(vocoder);
        let (prompt, frames) = made?;
        let mut stats = Stats { prompt, frames, vocoder: decoded?, ..Stats::default() };
        stats.first_audio = first_audio.into_inner().unwrap().unwrap_or_default();
        stats.total = started.elapsed();
        (stats.talker, stats.predictor) = (self.spent.talker, self.spent.predictor);
        if frames >= 2 * FIRST_CHUNK {
            self.last_rtf = stats.rtf();
        }
        Ok(stats)
    }

    /// 코드 프레임을 만들어 조각마다 `tx`로 보낸다. `stop`이 서면 멈춘다. (입력 길이, 만든 프레임 수)를 돌려준다.
    fn generate(&mut self, text: &str, tokens: &[i64], voice: &Voice, stop: &AtomicBool, tx: mpsc::Sender<Chunk>) -> Result<(usize, usize), String> {
        let (prompt, tts_pad) = self.prompt(tokens, voice)?;
        let prompt_len = prompt.len() / self.cfg.hidden;
        let max_frames = frame_limit(text).min(CAPACITY.saturating_sub(prompt_len + 1));
        let (mut logits, mut hidden) = self.talk(prompt, prompt_len - 1)?;
        let g = self.cfg.groups;
        let mut codes: Vec<i64> = Vec::new();
        let mut firsts: Vec<i64> = Vec::new();
        let mut sent = 0usize;
        let mut position = prompt_len - 1;
        let send = |codes: &[i64], from: usize, to: usize| {
            let start = from.saturating_sub(LEFT_CONTEXT);
            let _ = tx.send(Chunk { codes: codes[start * g..to * g].to_vec(), frames: to - start, skip: from - start });
        };
        while firsts.len() < max_frames && !stop.load(Ordering::SeqCst) {
            let first = self.sample_first(&logits, &firsts);
            if first == self.cfg.codec_eos {
                break;
            }
            let (frame, next) = self.predict(&hidden, first, &tts_pad)?;
            codes.extend_from_slice(&frame[..g]);
            firsts.push(first);
            let frames = firsts.len();
            if frames - sent >= sent.clamp(FIRST_CHUNK, CHUNK) {
                send(&codes, sent, frames);
                sent = frames;
            }
            position += 1;
            if frames < max_frames {
                (logits, hidden) = self.talk(next, position)?;
            }
        }
        if firsts.len() > sent && !stop.load(Ordering::SeqCst) {
            send(&codes, sent, firsts.len());
        }
        Ok((prompt_len, firsts.len()))
    }
}

/// 보코더에 넘길 조각: 앞 문맥을 포함한 코드 [frames*16]와, 소리에서 버릴 앞 문맥 프레임 수
struct Chunk {
    codes: Vec<i64>,
    frames: usize,
    skip: usize,
}

/// 보코더(코드 → 24kHz 소리). WebGPU에서는 거의 무음이 나와(ORT 1.31, Radeon RX 9070에서 확인) CPU에서만 돌린다.
struct Vocoder {
    session: Session,
    groups: usize,
}

impl Vocoder {
    fn decode(&mut self, chunk: &Chunk) -> Result<Vec<f32>, String> {
        let codes = Tensor::from_array(([1usize, chunk.frames, self.groups], chunk.codes.clone())).map_err(err)?;
        let out = self.session.run(ort::inputs!["audio_codes" => codes]).map_err(err)?;
        let (_, wave) = out[0].try_extract_tensor::<f32>().map_err(err)?;
        let skip = (chunk.skip * FRAME_SAMPLES).min(wave.len());
        Ok(wave[skip..].to_vec())
    }
}

/// 문장 길이로 정한 프레임 상한(말이 끝나지 않고 이어질 때를 막는다). 한 글자에 0.4초, 최소 4초
fn frame_limit(text: &str) -> usize {
    let chars = text.chars().filter(|c| !c.is_whitespace()).count();
    ((chars as f32 * 0.4 + 2.0).max(4.0) * 12.5) as usize
}

/// 점수가 높은 `k`개 중에서 softmax 확률로 고른다. `u`는 [0,1) 균등 난수
fn sample_top_k(scored: &mut [(f32, usize)], k: usize, u: f32) -> i64 {
    if scored.is_empty() {
        return 0;
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let top = &scored[..k.min(scored.len())];
    let max = top[0].0;
    let weights: Vec<f32> = top.iter().map(|(s, _)| (s - max).exp()).collect();
    let total: f32 = weights.iter().sum();
    let mut target = u * total;
    for (w, (_, i)) in weights.iter().zip(top) {
        if target < *w {
            return *i as i64;
        }
        target -= w;
    }
    top[top.len() - 1].1 as i64
}

fn seed() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    (t ^ 0x9E37_79B9_7F4A_7C15) | 1
}

/// 모델 폴더의 각 그래프 입출력을 출력한다(개발용).
pub fn inspect(dir: &Path) -> Result<(), String> {
    let env = environment()?;
    let mut files: Vec<PathBuf> = ["text_embed.onnx", "codec_embed.onnx", "talker.onnx", "code_predictor.onnx"].iter().map(|f| dir.join(f)).collect();
    files.extend(vocoder_path(dir));
    for path in files {
        let session = open(&env, &path, Device::Cpu)?;
        println!("{}", path.display());
        for i in session.inputs() {
            println!("  in  {} {:?}", i.name(), i.dtype());
        }
        for o in session.outputs() {
            println!("  out {} {:?}", o.name(), o.dtype());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_k_sampling_follows_the_weights() {
        let mut scored = vec![(0.0, 7), (10.0, 3), (-50.0, 9)];
        assert_eq!(sample_top_k(&mut scored.clone(), 1, 0.99), 3);
        assert_eq!(sample_top_k(&mut scored, 3, 0.0), 3);
        let mut even = vec![(1.0, 1), (1.0, 2)];
        assert_eq!(sample_top_k(&mut even.clone(), 2, 0.25), 1);
        assert_eq!(sample_top_k(&mut even, 2, 0.75), 2);
    }

    #[test]
    fn long_sentences_get_more_frames() {
        assert_eq!(frame_limit("응"), 50);
        assert!(frame_limit("오늘은 날씨가 맑고 따뜻해서 산책하기 좋겠어요.") > frame_limit("좋아요."));
    }

    /// 모델 폴더(`TOSS_TTS_MODEL`)가 있으면 직접 구성한 토크나이저가 그 폴더의 tokenizer.json과 같은 결과를 내는지 본다.
    #[test]
    fn the_built_tokenizer_matches_the_reference() {
        let Some(dir) = std::env::var_os("TOSS_TTS_MODEL").map(PathBuf::from) else { return };
        if !dir.join("tokenizer.json").exists() {
            return;
        }
        let ours = tokenizer(&dir).unwrap();
        let reference = Tokenizer::from_file(dir.join("tokenizer.json")).unwrap();
        for text in ["안녕하세요! 오늘 날씨는 맑음, 기온 23.5도예요.", "こんにちは、元気ですか？", "Hello, it's 3:45 PM — let's go.", "숫자 12345와 영어 ABC가 섞인 문장"] {
            assert_eq!(ours.encode(text, false).unwrap().get_ids(), reference.encode(text, false).unwrap().get_ids(), "{text}");
        }
    }
}
