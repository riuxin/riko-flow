use ort::{session::Session, value::Tensor};
use std::path::Path;

pub struct Vad(Session);
impl Vad {
    pub fn open(root: &Path) -> ort::Result<Self> {
        ort::init_from(root.join("onnxruntime.dll").to_string_lossy()).commit()?;
        Ok(Self(
            Session::builder()?
                .with_intra_threads(1)?
                .commit_from_file(root.join("silero.onnx"))?,
        ))
    }
    pub fn trim(&mut self, pcm: &[i16]) -> ort::Result<Vec<i16>> {
        let peak = pcm
            .iter()
            .map(|v| v.unsigned_abs())
            .max()
            .unwrap_or_default();
        let gain = if peak < 32 {
            1.0
        } else {
            (10000.0 / peak as f32).clamp(1., 12.)
        };
        let mut state = vec![0f32; 256];
        let mut frame = vec![0f32; 576];
        let mut scores = Vec::new();
        for chunk in pcm.chunks(512) {
            frame[64..].fill(0.);
            for (dest, s) in frame[64..].iter_mut().zip(chunk) {
                *dest = *s as f32 * gain / 32768.;
            }
            let out = self.0.run(ort::inputs![
             "input"=>Tensor::from_array(([1,576],frame.clone()))?,
             "state"=>Tensor::from_array(([2,1,128],state))?,
             "sr"=>Tensor::from_array(([] as [usize;0],vec![16000i64]))?
            ])?;
            scores.push(out["output"].try_extract_tensor::<f32>()?.1[0]);
            state = out["stateN"].try_extract_tensor::<f32>()?.1.to_vec();
            frame.copy_within(512.., 0);
        }
        let mut speech = crop(pcm, &scores);
        if gain > 1.0 {
            for sample in &mut speech {
                *sample = (*sample as f32 * gain) as i16;
            }
        }
        Ok(speech)
    }
}
fn crop(pcm: &[i16], scores: &[f32]) -> Vec<i16> {
    let Some(first) = scores.iter().position(|p| *p >= 0.4) else {
        return vec![];
    };
    let last = scores.iter().rposition(|p| *p >= 0.25).unwrap();
    pcm[(first * 512).saturating_sub(super::PRE_ROLL)..pcm.len().min((last + 1) * 512 + 2400)]
        .to_vec()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges() {
        let mut p = [0.; 40];
        p[18] = 0.7;
        p[30] = 0.3;
        assert_eq!(crop(&[1; 20480], &p).len(), (31 - 18) * 512 + 2400 + 5600);
    }
    #[test]
    fn silence() {
        let mut vad = Vad::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")).unwrap();
        assert!(vad.trim(&[0; 16000]).unwrap().is_empty());
    }
}
#[test]
fn speech_fixture() {
    let mut vad =
        Vad::open(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")).unwrap();
    let wav = include_bytes!("../../voice.wav");
    assert_eq!(&wav[38..42], b"data");
    let mut pcm = vec![0; 16000];
    pcm.extend(
        wav[46..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]])),
    );
    pcm.extend([0; 16000]);
    let result = vad.trim(&pcm).unwrap();
    assert!(result.len() > 48000 && result.len() < pcm.len() - 16000);
}

#[test]
fn quiet_voice() {
    let mut vad =
        Vad::open(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")).unwrap();
    let pcm: Vec<_> = include_bytes!("../../voice.wav")[46..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) / 32)
        .collect();
    let speech = vad.trim(&pcm).unwrap();
    assert!(speech.len() > 48000);
    assert!(
        speech.iter().map(|s| s.unsigned_abs()).max() > pcm.iter().map(|s| s.unsigned_abs()).max()
    );
}
