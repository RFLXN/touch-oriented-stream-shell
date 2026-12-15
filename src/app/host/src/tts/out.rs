//! 음성 출력: 합성한 소리(24kHz 모노 f32)를 이 PC의 기본 출력 장치로 재생한다.
//!   Linux    PulseAudio(PipeWire의 pipewire-pulse 포함) 재생 스트림(`libpulse-simple`)
//!   Windows  WASAPI 공유 모드(장치 형식으로의 변환은 Windows가 한다: AUTOCONVERTPCM)
//!
//! 재생은 이 모듈의 스레드 하나가 맡는다. 소리 조각을 받는 대로 이어 재생하고, `stop`을 받으면 남은 조각을 버리고 장치 버퍼도 비운다.
//! 소리가 없으면 잠시 뒤 출력 스트림을 닫아, 말하지 않는 동안 다른 앱의 음량 믹서에 스트림이 남지 않게 한다.
//! 표지(`mark`): 대기열의 그 자리까지 넣은 소리가 실제로 다 들린 순간(장치에 넣은 뒤 장치 버퍼에 남은 만큼 기다린 뒤) 알림을 부른다.
//! 문장 소리 앞에 두면 그 문장이 들리기 시작한 순간, 뒤에 두면 다 들린 순간이 된다(덱 자막을 재생에 맞추는 데 쓴다). `stop`으로 버린 표지는 부르지 않는다.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::SAMPLE_RATE;

/// 장치에 한 번에 넣는 양(멈춤 요청을 이 간격으로 확인한다)
const PIECE: usize = SAMPLE_RATE as usize / 20;
/// 소리가 없을 때 출력 스트림을 닫기까지의 시간
const IDLE: Duration = Duration::from_secs(4);

/// 표지에 붙이는 알림
pub type Notice = Box<dyn FnOnce() + Send>;

enum Cmd {
    Play(u64, Vec<f32>),
    Mark(u64, Notice),
}

/// 재생기. 복제해 여러 곳에서 쓸 수 있다.
#[derive(Clone)]
pub struct Player {
    tx: Sender<Cmd>,
    /// 늘어날 때마다 그 이전에 넣은 소리를 버린다
    epoch: Arc<AtomicU64>,
}

impl Player {
    pub fn start() -> Player {
        let (tx, rx) = mpsc::channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let seen = epoch.clone();
        thread::Builder::new().name("tts-out".into()).spawn(move || run(rx, seen)).expect("재생 스레드");
        Player { tx, epoch }
    }

    /// 소리 조각을 재생 대기열에 넣는다. `volume`은 0~1
    pub fn play(&self, pcm: &[f32], volume: f32) {
        let pcm = pcm.iter().map(|s| (s * volume).clamp(-1.0, 1.0)).collect();
        let _ = self.tx.send(Cmd::Play(self.epoch.load(Ordering::SeqCst), pcm));
    }

    /// 대기열의 지금 자리에 표지를 둔다. 그 앞의 소리가 다 들린 순간에 `notice`를 부른다.
    pub fn mark(&self, notice: Notice) {
        let _ = self.tx.send(Cmd::Mark(self.epoch.load(Ordering::SeqCst), notice));
    }

    /// 재생 중인 소리와 대기열을 버린다.
    pub fn stop(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
}

fn run(rx: Receiver<Cmd>, epoch: Arc<AtomicU64>) {
    let mut out: Option<Box<dyn Output>> = None;
    loop {
        let cmd = match rx.recv_timeout(IDLE) {
            Ok(cmd) => cmd,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(mut o) = out.take() {
                    o.drain();
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (at, pcm) = match cmd {
            Cmd::Play(at, pcm) => (at, pcm),
            Cmd::Mark(at, notice) => {
                if at == epoch.load(Ordering::SeqCst) {
                    let wait = out.as_ref().map(|o| o.latency()).unwrap_or_default();
                    if wait < Duration::from_millis(5) {
                        notice();
                    } else {
                        thread::spawn(move || {
                            thread::sleep(wait);
                            notice();
                        });
                    }
                }
                continue;
            }
        };
        if at != epoch.load(Ordering::SeqCst) {
            continue;
        }
        if out.is_none() {
            match open() {
                Ok(o) => out = Some(o),
                Err(e) => {
                    eprintln!("음성: 출력 장치를 열 수 없습니다: {e}");
                    continue;
                }
            }
        }
        let o = out.as_mut().expect("열었음");
        for piece in pcm.chunks(PIECE) {
            if at != epoch.load(Ordering::SeqCst) {
                o.flush();
                break;
            }
            if let Err(e) = o.write(piece) {
                eprintln!("음성: 재생하지 못했습니다: {e}");
                out = None;
                break;
            }
        }
    }
}

/// 출력 장치 하나
trait Output {
    /// 소리를 넣는다(장치 버퍼에 자리가 날 때까지 기다린다).
    fn write(&mut self, pcm: &[f32]) -> Result<(), String>;
    /// 아직 재생하지 않은 소리를 버린다.
    fn flush(&mut self);
    /// 넣은 소리를 끝까지 재생한다.
    fn drain(&mut self);
    /// 장치에 넣었지만 아직 들리지 않은 소리의 길이
    fn latency(&self) -> Duration;
}

#[cfg(target_os = "linux")]
fn open() -> Result<Box<dyn Output>, String> {
    use libpulse_binding::def::BufferAttr;
    use libpulse_binding::sample::{Format, Spec};
    use libpulse_binding::stream::Direction;
    use libpulse_simple_binding::Simple;

    struct Pulse(Simple);
    impl Output for Pulse {
        fn write(&mut self, pcm: &[f32]) -> Result<(), String> {
            let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
            self.0.write(&bytes).map_err(|e| e.to_string().unwrap_or_default())
        }
        fn flush(&mut self) {
            let _ = self.0.flush();
        }
        fn drain(&mut self) {
            let _ = self.0.drain();
        }
        fn latency(&self) -> Duration {
            self.0.get_latency().map(|l| Duration::from_micros(l.0)).unwrap_or_default()
        }
    }

    let spec = Spec { format: Format::F32le, channels: 1, rate: SAMPLE_RATE };
    let target = (SAMPLE_RATE as u32 / 5) * 4;
    let attr = BufferAttr { maxlength: u32::MAX, tlength: target, prebuf: u32::MAX, minreq: u32::MAX, fragsize: u32::MAX };
    Simple::new(None, "toss-connector", Direction::Playback, None, "어시스턴트 음성", &spec, None, Some(&attr))
        .map(|s| Box::new(Pulse(s)) as Box<dyn Output>)
        .map_err(|e| e.to_string().unwrap_or_else(|| "PulseAudio 서버에 연결할 수 없습니다".into()))
}

#[cfg(windows)]
fn open() -> Result<Box<dyn Output>, String> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    /// `WAVE_FORMAT_IEEE_FLOAT`
    const FLOAT_FORMAT: u16 = 3;
    /// 장치 버퍼 길이(100ns 단위, 200ms)
    const BUFFER: i64 = 2_000_000;

    struct Wasapi {
        client: IAudioClient,
        render: IAudioRenderClient,
        frames: u32,
    }
    impl Output for Wasapi {
        fn write(&mut self, mut pcm: &[f32]) -> Result<(), String> {
            while !pcm.is_empty() {
                let padding = unsafe { self.client.GetCurrentPadding() }.map_err(|e| e.message())?;
                let room = (self.frames - padding) as usize;
                if room == 0 {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                let n = room.min(pcm.len());
                unsafe {
                    let buf = self.render.GetBuffer(n as u32).map_err(|e| e.message())?;
                    std::ptr::copy_nonoverlapping(pcm.as_ptr(), buf as *mut f32, n);
                    self.render.ReleaseBuffer(n as u32, 0).map_err(|e| e.message())?;
                }
                pcm = &pcm[n..];
            }
            Ok(())
        }
        fn flush(&mut self) {
            unsafe {
                let _ = self.client.Stop();
                let _ = self.client.Reset();
                let _ = self.client.Start();
            }
        }
        fn drain(&mut self) {
            while unsafe { self.client.GetCurrentPadding() }.is_ok_and(|p| p > 0) {
                thread::sleep(Duration::from_millis(10));
            }
            let _ = unsafe { self.client.Stop() };
        }
        fn latency(&self) -> Duration {
            let frames = unsafe { self.client.GetCurrentPadding() }.unwrap_or(0);
            Duration::from_secs_f64(frames as f64 / SAMPLE_RATE as f64)
        }
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.message())?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|e| e.message())?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(|e| e.message())?;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT_FORMAT,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, BUFFER, 0, &format, None)
            .map_err(|e| e.message())?;
        let frames = client.GetBufferSize().map_err(|e| e.message())?;
        let render: IAudioRenderClient = client.GetService().map_err(|e| e.message())?;
        client.Start().map_err(|e| e.message())?;
        Ok(Box::new(Wasapi { client, render, frames }))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn open() -> Result<Box<dyn Output>, String> {
    Err("이 OS에서는 음성 재생을 지원하지 않습니다".into())
}
