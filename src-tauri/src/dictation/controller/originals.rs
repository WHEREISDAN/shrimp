//! Original WAV copies live outside History and never participate in recovery.

use std::io::{self, BufWriter};
use std::path::Path;
use std::sync::Arc;

use chrono::Local;
use tempfile::NamedTempFile;

use crate::audio::{Segment, wav_encode};
use crate::dictation::state::DictationUi;
use crate::notify::Notice;
use crate::settings::SettingsStore;
use crate::t;

pub(super) fn save(
    segments: Vec<Segment>,
    revision: u64,
    settings: Arc<SettingsStore>,
    ui: Arc<dyn DictationUi>,
) {
    if settings.with_original_folder(revision, |_| ()).is_none() {
        return;
    }
    let stem = Local::now()
        .format("Shrimp %Y-%m-%d %H.%M.%S%.3f")
        .to_string();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = write_parts(&segments, &stem, &settings, revision) {
            log::warn!("could not save original recording: {error}");
            ui.notice(Notice::error(t!("notice.history.originalSaveFailed")));
        }
    });
}

fn write_parts(
    segments: &[Segment],
    stem: &str,
    settings: &SettingsStore,
    revision: u64,
) -> io::Result<()> {
    for (index, segment) in segments.iter().enumerate() {
        let Some(folder) = settings.with_original_folder(revision, Path::to_owned) else {
            break;
        };
        let part = if segments.len() == 1 {
            stem.to_owned()
        } else {
            format!("{stem} part {:03}", index + 1)
        };
        let mut file = NamedTempFile::new_in(folder)?;
        let mut writer = hound::WavWriter::new(
            BufWriter::new(file.as_file_mut()),
            wav_encode::native_spec(segment.format),
        )
        .map_err(io::Error::other)?;
        for &sample in &segment.samples {
            writer.write_sample(sample).map_err(io::Error::other)?;
        }
        writer.finalize().map_err(io::Error::other)?;

        // Recheck after encoding. A change of consent drops the temporary WAV.
        settings
            .with_original_folder(revision, |path| publish(file, path, &part))
            .transpose()?;
    }
    Ok(())
}

fn publish(mut file: NamedTempFile, folder: &Path, stem: &str) -> io::Result<()> {
    let mut path = folder.join(format!("{stem}.wav"));
    let mut copy = 2;
    loop {
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                file = error.file;
                path = folder.join(format!("{stem} ({copy}).wav"));
                copy += 1;
            }
            Err(error) => return Err(error.error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioError, AudioFormat, AudioSink, AudioSource, Recorder, read_wav};
    use crate::settings::Settings;

    const STEREO: AudioFormat = AudioFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    const MONO: AudioFormat = AudioFormat {
        sample_rate: 44_100,
        channels: 1,
    };

    struct SwitchingSource(Option<AudioSink>);

    impl AudioSource for SwitchingSource {
        fn describe(&self) -> String {
            "switching input".into()
        }

        fn start(&mut self, sink: AudioSink) -> Result<Option<AudioFormat>, AudioError> {
            sink.push(vec![0.125, -0.25, 0.0, 0.0]);
            self.0 = Some(sink);
            Ok(Some(STEREO))
        }

        fn stop(&mut self) {
            if let Some(sink) = self.0.take() {
                // None of these samples has reached poll_with_format.
                sink.push(vec![0.375, -0.5]);
                sink.format(MONO);
                sink.push(vec![0.0, 0.1234567, -0.75]);
            }
        }
    }

    #[test]
    fn drained_originals_keep_tail_and_format_changes_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let settings = SettingsStore::in_memory(Settings::default());
        let revision = settings
            .choose_original_folder(0, dir.path())
            .unwrap()
            .revision;
        let mut recorder = Recorder::start(Box::new(SwitchingSource(None))).unwrap();
        assert_eq!(recorder.poll().unwrap().len(), 4);
        let (_, segments) = recorder.finish_with_segments().unwrap();
        let existing = dir.path().join("test part 001.wav");
        std::fs::write(&existing, b"existing").unwrap();
        write_parts(&segments, "test", &settings, revision).unwrap();

        assert_eq!(std::fs::read(existing).unwrap(), b"existing");
        let first = dir.path().join("test part 001 (2).wav");
        let second = dir.path().join("test part 002.wav");
        assert_eq!(
            read_wav(&first).unwrap(),
            (STEREO, vec![0.125, -0.25, 0.0, 0.0, 0.375, -0.5])
        );
        assert_eq!(
            read_wav(&second).unwrap(),
            (MONO, vec![0.0, 0.1234567, -0.75])
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }
}
