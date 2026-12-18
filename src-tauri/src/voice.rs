use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, Sample, SizedSample,
};
use std::{
    io::Cursor,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter};

const ERROR: &str = "Confira a entrada de áudio e a permissão do microfone.";
pub fn record(output: tokio::sync::mpsc::Sender<Vec<u8>>, app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    microphone_access()?;
    let device = cpal::default_host().default_input_device().ok_or(ERROR)?;
    let config = device.default_input_config().map_err(|_| ERROR)?;
    match config.sample_format() {
        cpal::SampleFormat::F32 => listen::<f32>(&device, &config.into(), output, app),
        cpal::SampleFormat::I16 => listen::<i16>(&device, &config.into(), output, app),
        cpal::SampleFormat::U16 => listen::<u16>(&device, &config.into(), output, app),
        _ => Err("Formato de áudio incompatível.".into()),
    }
}
#[cfg(target_os = "macos")]
pub fn microphone_access() -> Result<(), String> {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    // AVFoundation requires an audio or video media type and retains the completion block.
    let audio = unsafe { AVMediaTypeAudio }.ok_or(ERROR)?;
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
    if status == AVAuthorizationStatus::Authorized {
        return Ok(());
    }
    if status == AVAuthorizationStatus::NotDetermined {
        let (tx, rx) = mpsc::channel();
        let callback = block2::RcBlock::new(move |allowed: objc2::runtime::Bool| {
            let _ = tx.send(allowed.as_bool());
        });
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &callback) };
        if rx.recv_timeout(Duration::from_secs(60)) == Ok(true) {
            return Ok(());
        }
    }
    Err("Ative Skyfall em Ajustes do Sistema → Privacidade e Segurança → Microfone.".into())
}
fn listen<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    output: tokio::sync::mpsc::Sender<Vec<u8>>,
    app: AppHandle,
) -> Result<(), String>
where
    i16: FromSample<T>,
{
    let buffer = Arc::new(Mutex::new(Vec::<i16>::new()));
    let samples = buffer.clone();
    let (failure, errors) = mpsc::channel();
    let channels = config.channels as usize;
    let stream = device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let mut audio = samples.lock().unwrap();
                audio.extend(
                    data.chunks_exact(channels)
                        .map(|frame| i16::from_sample(frame[0])),
                );
            },
            move |_| {
                let _ = failure.send(());
            },
            None,
        )
        .map_err(|_| ERROR)?;
    stream.play().map_err(|_| ERROR)?;
    let mut segment = Segment::default();
    let mut silent_blocks = 0;
    while !output.is_closed() {
        if errors.recv_timeout(Duration::from_millis(60)) != Err(mpsc::RecvTimeoutError::Timeout) {
            return Err(ERROR.into());
        }
        let block = std::mem::take(&mut *buffer.lock().unwrap());
        let peak = block
            .iter()
            .map(|v| v.unsigned_abs())
            .max()
            .unwrap_or_default();
        silent_blocks = if peak == 0 { silent_blocks + 1 } else { 0 };
        if silent_blocks >= 84 {
            return Err("Sem sinal de áudio. Confira a entrada em Ajustes → Som.".into());
        }
        let _ = app.emit_to("main", "level", f32::from(peak) / 32768.);
        if let Some(clip) = segment.push(block, peak, config.sample_rate.0 as usize) {
            let data = wav(&clip, config.sample_rate.0).map_err(|_| ERROR)?;
            output
                .try_send(data)
                .map_err(|_| "A transcrição ficou para trás. Retome a escuta pelo microfone.")?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Segment {
    samples: Vec<i16>,
    detector: Speech,
}
impl Segment {
    fn push(&mut self, block: Vec<i16>, peak: u16, rate: usize) -> Option<Vec<i16>> {
        self.samples.extend(block);
        let finished = self.detector.finished(peak);
        if self.detector.spoken == 0 {
            let discard = self.samples.len().saturating_sub(rate / 3);
            self.samples.drain(..discard);
        }
        if finished || self.samples.len() >= 45 * rate {
            let floor = self.detector.floor;
            self.detector = Speech {
                floor,
                ..Speech::default()
            };
            return Some(std::mem::take(&mut self.samples));
        }
        None
    }
}
const QUIET: usize = 14;
/// Blocks of real speech (~240 ms) before a phrase counts; shorter bursts are noise.
const SPOKEN: usize = 4;
#[derive(Default)]
struct Speech {
    spoken: usize,
    quiet: usize,
    /// Running estimate of the room's background level.
    floor: f32,
}
impl Speech {
    // 60 ms per block. End a phrase after ~840 ms of quiet so natural pauses
    // inside a sentence do not split one command in two.
    fn finished(&mut self, peak: u16) -> bool {
        let level = f32::from(peak);
        // Speech must stand out from steady noise such as fans or music.
        let loud = level >= (self.floor * 2.5).max(240.);
        self.floor = self.floor * 0.98 + level * 0.02;
        if loud {
            self.spoken += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
            if self.quiet >= 4 && self.spoken < SPOKEN {
                self.spoken = 0;
            }
        }
        self.spoken >= SPOKEN && self.quiet >= QUIET
    }
}
fn wav(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, hound::Error> {
    let mut out = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut out,
        hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for sample in samples {
        writer.write_sample(*sample)?
    }
    writer.finalize()?;
    Ok(out.into_inner())
}
#[cfg(test)]
mod tests {
    #[test]
    fn speech_boundary() {
        let mut speech = super::Speech::default();
        for _ in 0..100 {
            assert!(!speech.finished(50))
        }
        for _ in 0..super::SPOKEN {
            assert!(!speech.finished(310))
        }
        for _ in 0..super::QUIET - 1 {
            assert!(!speech.finished(40))
        }
        assert!(speech.finished(40));
    }
    #[test]
    fn successive_phrases_do_not_share_audio() {
        let mut segment = super::Segment::default();
        let mut clips = vec![];
        for level in [420, 660] {
            let quiet = std::iter::repeat_n(0, super::QUIET);
            let loud = std::iter::repeat_n(level, super::SPOKEN);
            for peak in loud.chain(quiet) {
                if let Some(clip) = segment.push(vec![peak as i16; 60], peak, 1000) {
                    clips.push(clip);
                }
            }
        }
        assert_eq!(clips.len(), 2);
        assert!(clips[0].contains(&420));
        assert!(clips[1].contains(&660));
        assert!(!clips[1].contains(&420));
    }
    #[test]
    fn steady_noise_and_short_bursts_are_not_speech() {
        // A fan that starts suddenly may cut one clip while the floor adapts,
        // and none after that.
        let mut segment = super::Segment::default();
        let mut late = 0;
        for _ in 0..400 {
            let adapted = segment.detector.floor > 500.;
            if segment.push(vec![600; 60], 600, 1000).is_some() && adapted {
                late += 1;
            }
        }
        assert_eq!(late, 0);
        // A click of two blocks never becomes a phrase.
        let mut speech = super::Speech::default();
        for peak in [5000, 5000].into_iter().chain([0; 30]) {
            assert!(!speech.finished(peak));
        }
    }
    #[test]
    fn round_trip() {
        let data = super::wav(&[1, -2, 3], 48000).unwrap();
        let reader = hound::WavReader::new(&data[..]).unwrap();
        assert_eq!(reader.spec().sample_rate, 48000);
        assert_eq!(reader.duration(), 3);
    }
}
