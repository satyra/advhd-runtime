use crate::PcmClip;

#[derive(Debug, PartialEq, Eq)]
pub enum VoiceError {
    EmptyClip,
    UnsupportedLoopTags,
    UnsupportedRepeat(i16),
    PartialFrame,
}

/// Resident full-clip playback at the clip's sample rate and unity gain.
/// No fades, resampling, loop tags, device output or WS2 completion events.
/// Clone retains cursor/replay/EOF state and copies the resident PCM clip. This
/// is an in-memory checkpoint, with memory cost proportional to the clip size.
#[derive(Clone)]
pub struct PcmVoice {
    clip: PcmClip,
    cursor: usize,
    remaining_replays: i16,
    finished: bool,
}
impl PcmVoice {
    pub fn new(clip: PcmClip, repeat: i16) -> Result<Self, VoiceError> {
        if clip.comments().iter().any(|(key, _)| {
            key.eq_ignore_ascii_case("LOOPSTART") || key.eq_ignore_ascii_case("LOOPLENGTH")
        }) {
            return Err(VoiceError::UnsupportedLoopTags);
        }
        if clip.frames() == 0 {
            return Err(VoiceError::EmptyClip);
        }
        if repeat < -1 {
            return Err(VoiceError::UnsupportedRepeat(repeat));
        }
        Ok(Self {
            clip,
            cursor: 0,
            remaining_replays: repeat,
            finished: false,
        })
    }
    pub fn clip(&self) -> &PcmClip {
        &self.clip
    }
    pub fn position_frames(&self) -> usize {
        self.cursor / self.clip.channels() as usize
    }
    pub fn remaining_replays(&self) -> i16 {
        self.remaining_replays
    }
    pub fn finished(&self) -> bool {
        self.finished
    }
    /// Returns the number of interleaved samples written. Tail is untouched.
    /// EOF is observed on the next read attempt, matching the native read-zero
    /// branch; -1 loops indefinitely and positive counts are additional plays.
    pub fn read_into(&mut self, output: &mut [i16]) -> Result<usize, VoiceError> {
        if !output.len().is_multiple_of(self.clip.channels() as usize) {
            return Err(VoiceError::PartialFrame);
        }
        let mut written = 0;
        while written < output.len() && !self.finished {
            if self.cursor == self.clip.samples().len() {
                if self.remaining_replays == 0 {
                    self.finished = true;
                    break;
                }
                if self.remaining_replays > 0 {
                    self.remaining_replays -= 1;
                }
                self.cursor = 0;
            }
            let n = (output.len() - written).min(self.clip.samples().len() - self.cursor);
            output[written..written + n]
                .copy_from_slice(&self.clip.samples()[self.cursor..self.cursor + n]);
            written += n;
            self.cursor += n;
        }
        Ok(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clip() -> PcmClip {
        PcmClip {
            sample_rate: 44100,
            channels: 2,
            samples: vec![11, 12, 21, 22],
            comments: vec![],
        }
    }
    #[test]
    fn checkpoint_keeps_pcm_cursor_repeat_and_eof_independent() {
        let mut voice = PcmVoice::new(clip(), 1).unwrap();
        voice.read_into(&mut [0; 2]).unwrap();
        let mut saved = voice.clone();
        let mut expected = [0; 8];
        assert_eq!(voice.read_into(&mut expected).unwrap(), 6);
        assert!(voice.finished());
        assert_eq!(saved.position_frames(), 1);
        assert_eq!(saved.remaining_replays(), 1);
        assert!(!saved.finished());
        let mut restored = [0; 8];
        assert_eq!(saved.read_into(&mut restored).unwrap(), 6);
        assert_eq!(expected, restored);
        assert!(saved.finished());
    }
    #[test]
    fn eof_repeat_branch_matches_native_observations() {
        for line in
            include_str!("../../../tests/compatibility/ws2-audio-repeat-evidence.txt").lines()
        {
            let v: Vec<i32> = line
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            if v[0] < -1 {
                assert!(matches!(
                    PcmVoice::new(clip(), v[0] as i16),
                    Err(VoiceError::UnsupportedRepeat(_))
                ));
                continue;
            }
            let mut voice = PcmVoice::new(clip(), v[0] as i16).unwrap();
            assert_eq!(voice.read_into(&mut [0; 4]).unwrap(), 4);
            assert!(!voice.finished());
            let mut out = [0; 2];
            let written = voice.read_into(&mut out).unwrap();
            assert_eq!(voice.remaining_replays() as i32, v[1]);
            assert_eq!(voice.finished() as i32, v[2]);
            assert_eq!(written, if v[3] == 0 { 0 } else { 2 });
            if written > 0 {
                assert_eq!(out, [11, 12]);
            }
        }
    }
    #[test]
    fn chunks_cross_loop_boundary_without_lost_frames_or_false_restart() {
        let mut voice = PcmVoice::new(clip(), 1).unwrap();
        let mut out = [0; 10];
        assert_eq!(voice.read_into(&mut out).unwrap(), 8);
        assert_eq!(out, [11, 12, 21, 22, 11, 12, 21, 22, 0, 0]);
        assert!(voice.finished());
        assert_eq!(voice.read_into(&mut out).unwrap(), 0);
        assert_eq!(voice.read_into(&mut [0; 1]), Err(VoiceError::PartialFrame));
    }
}
