use super::{Speech, PRE_ROLL};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, Sample, SizedSample, Stream, StreamConfig,
};
use rtrb::{Consumer, RingBuffer};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[derive(Default)]
pub struct Buffer {
    recent: VecDeque<i16>,
    active: Option<Vec<i16>>,
}
impl Buffer {
    pub fn samples(&self) -> &[i16] {
        self.active.as_deref().unwrap_or_default()
    }
    pub fn push(&mut self, s: i16) {
        if self.recent.len() == PRE_ROLL {
            self.recent.pop_front();
        }
        self.recent.push_back(s);
        if let Some(a) = self.active.as_mut() {
            a.push(s)
        }
    }
    pub fn start(&mut self) {
        self.active = Some(self.recent.iter().copied().collect())
    }
    pub fn stop(&mut self) -> Option<Speech> {
        self.active.take().map(|a| Speech(a.into_boxed_slice()))
    }
}
pub struct Capture {
    _stream: Stream,
    rx: Consumer<f32>,
    failed: Arc<AtomicBool>,
    rate: u64,
    phase: u64,
    frame: [f32; 480],
    previous: [f32; 480],
    pos: usize,
    filter: Box<nnnoiseless::DenoiseState<'static>>,
    pub buffer: Buffer,
}
impl Capture {
    pub fn open() -> Result<Self, String> {
        let d = cpal::default_host()
            .default_input_device()
            .ok_or("No microphone found")?;
        let c = d.default_input_config().map_err(|e| e.to_string())?;
        Self::device(d, c)
    }
    pub fn loopback() -> Result<Self, String> {
        let d = cpal::default_host()
            .default_output_device()
            .ok_or("No speaker found")?;
        let c = d.default_output_config().map_err(|e| e.to_string())?;
        Self::device(d, c)
    }
    fn device(d: cpal::Device, c: cpal::SupportedStreamConfig) -> Result<Self, String> {
        match c.sample_format() {
            cpal::SampleFormat::F32 => Self::start::<f32>(d, c.into()),
            cpal::SampleFormat::I16 => Self::start::<i16>(d, c.into()),
            cpal::SampleFormat::U16 => Self::start::<u16>(d, c.into()),
            cpal::SampleFormat::I32 => Self::start::<i32>(d, c.into()),
            _ => Err("Unsupported microphone sample format".into()),
        }
    }
    fn start<T: SizedSample>(d: cpal::Device, c: StreamConfig) -> Result<Self, String>
    where
        f32: FromSample<T>,
    {
        let rate = c.sample_rate.0 as u64;
        let channels = c.channels as usize;
        let (mut tx, rx) = RingBuffer::new(rate as usize * 2);
        let failed = Arc::new(AtomicBool::new(false));
        let overflow = failed.clone();
        let err = failed.clone();
        let stream = d
            .build_input_stream(
                &c,
                move |data: &[T], _| {
                    for frame in data.chunks_exact(channels) {
                        let s = frame.iter().map(|x| f32::from_sample(*x)).sum::<f32>()
                            / channels as f32;
                        if tx.push(s).is_err() {
                            overflow.store(true, Ordering::Release);
                            break;
                        }
                    }
                },
                move |_| err.store(true, Ordering::Release),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            rx,
            failed,
            rate,
            phase: 0,
            frame: [0.; 480],
            previous: [0.; 480],
            pos: 0,
            filter: nnnoiseless::DenoiseState::new(),
            buffer: Buffer::default(),
        })
    }
    pub fn queued(&self) -> usize {
        self.rx.slots()
    }
    pub fn finish(mut self, queued: usize) -> Result<Option<Speech>, String> {
        // Bound the drain to audio already queued at release.

        self.drain_samples(queued)?;
        // Recover the denoiser's delayed frame and any unfinished frame.
        for frame in [&self.previous[..], &self.frame[..self.pos]] {
            for chunk in frame.as_chunks::<3>().0 {
                self.buffer.push((chunk.iter().sum::<f32>() / 3.) as i16);
            }
        }
        Ok(self.buffer.stop())
    }
    pub fn drain(&mut self) -> Result<f32, String> {
        self.drain_samples(self.rx.slots())
    }
    fn drain_samples(&mut self, limit: usize) -> Result<f32, String> {
        let mut energy = 0.;
        let mut count = 0;
        for _ in 0..limit {
            let Ok(s) = self.rx.pop() else { break };
            energy += s * s;
            count += 1;
            self.phase += 48000;
            while self.phase >= self.rate {
                self.phase -= self.rate;
                self.frame[self.pos] = s * 32768.;
                self.pos += 1;
                if self.pos == 480 {
                    self.pos = 0;
                    let mut out = [0.; 480];
                    self.filter.process_frame(&mut out, &self.frame);
                    // RNNoise has one frame of latency. Preserve some unfiltered quiet speech.
                    for (sample, dry) in out.iter_mut().zip(&self.previous) {
                        *sample = 0.7 * *sample + 0.3 * dry;
                    }
                    self.previous = self.frame;
                    for part in out.as_chunks::<3>().0.iter() {
                        self.buffer.push((part.iter().sum::<f32>() / 3.) as i16);
                    }
                }
            }
        }
        if self.failed.load(Ordering::Acquire) {
            return Err("Microphone disconnected or capture overrun".into());
        }
        if self
            .buffer
            .active
            .as_ref()
            .is_some_and(|a| a.len() > 16000 * 1800)
        {
            return Err("Recording limit reached".into());
        }
        Ok((energy / count.max(1) as f32).sqrt())
    }
}
#[test]
fn preroll() {
    let mut b = Buffer::default();
    for i in 0..7000 {
        b.push(i)
    }
    b.start();
    b.push(7000);
    let speech = b.stop().unwrap();
    assert_eq!(speech.0.len(), 5601);
    assert_eq!(speech.0[0], 1400);
    assert_eq!(speech.0[5600], 7000);
}
