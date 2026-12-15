use eframe::egui::{self, Slider};
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};
use std::{
    fs::File,
    io::BufReader,
    path::Path,
    sync::{Arc, mpsc},
    time::Duration,
};

pub(super) struct Decoded {
    pub title: String,
    pub source: Decoder<BufReader<File>>,
    pub duration: Option<Duration>,
}

pub(super) fn load(path: &Path, id: &str) -> Result<Decoded, String> {
    let track = score_explorer::audio::track_details(path, id)?
        .ok_or("No installed audio found for this map. Rescan after adding its beatmap.")?;
    decode(track)
}

fn decode(track: score_explorer::audio::Track) -> Result<Decoded, String> {
    let file =
        File::open(&track.path).map_err(|error| format!("Could not read the song: {error}"))?;
    let source =
        Decoder::try_from(file).map_err(|error| format!("Could not decode the song: {error}"))?;
    let duration = source.total_duration();
    Ok(Decoded {
        title: track.title,
        source,
        duration,
    })
}

pub(super) struct Playback {
    title: String,
    duration: Option<Duration>,
    player: Arc<Player>,
    seek: mpsc::Sender<Duration>,
    errors: mpsc::Receiver<String>,
    dragging: Option<f64>,
}

impl Playback {
    pub fn start(decoded: Decoded, volume: f32, ctx: egui::Context) -> Result<Self, String> {
        // Some platforms require the device to stay on its creating thread.
        // Seek waits on the audio callback and must never stall the egui frame.
        let (send, ready) = mpsc::sync_channel(1);
        let (seek, requests) = mpsc::channel();
        let (errors, failures) = mpsc::channel();
        std::thread::Builder::new()
            .name("song output".into())
            .spawn(move || {
                let mut device = match DeviceSinkBuilder::open_default_sink() {
                    Ok(device) => device,
                    Err(error) => {
                        let _ = send.send(Err(format!("Could not open an audio output: {error}")));
                        return;
                    }
                };
                device.log_on_drop(false);
                let player = Arc::new(Player::connect_new(device.mixer()));
                player.set_volume(volume);
                player.append(decoded.source);
                if send.send(Ok(Arc::clone(&player))).is_err() {
                    return;
                }
                while let Ok(position) = requests.recv() {
                    let position = requests.try_iter().last().unwrap_or(position);
                    if let Err(failure) = player.try_seek(position) {
                        let _ = errors.send(format!("Could not seek in this song: {failure}"));
                    }
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string())?;
        let player = ready.recv().map_err(|_| "Audio output stopped.")??;
        Ok(Self {
            title: decoded.title,
            duration: decoded.duration,
            player,
            seek,
            errors: failures,
            dragging: None,
        })
    }

    pub fn ended(&self) -> bool {
        self.player.empty()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, volume: &mut f32, error: &mut String) -> bool {
        if let Ok(failure) = self.errors.try_recv() {
            *error = failure;
        }
        let mut stop = false;
        ui.horizontal_wrapped(|ui| {
            if self.player.is_paused() {
                if ui.button("Resume song").clicked() {
                    self.player.play();
                }
            } else {
                if ui.button("Pause song").clicked() {
                    self.player.pause();
                }
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
            stop = ui.button("Stop song").clicked();
            ui.add(egui::Label::new(&self.title).truncate())
                .on_hover_text(&self.title);
            let current = self.player.get_pos();
            if let Some(duration) = self.duration.filter(|d| !d.is_zero()) {
                let mut time = self.dragging.unwrap_or(current.as_secs_f64());
                let response = ui.add(
                    Slider::new(&mut time, 0.0..=duration.as_secs_f64())
                        .show_value(false)
                        .text("Seek"),
                );
                if response.dragged() {
                    self.dragging = Some(time);
                }
                if response.drag_stopped() || (response.changed() && !response.dragged()) {
                    self.dragging = None;
                    if self
                        .seek
                        .send(Duration::try_from_secs_f64(time).unwrap_or(current))
                        .is_err()
                    {
                        *error = "Audio output stopped.".into();
                    }
                }
                ui.label(format!(
                    "{} / {}",
                    stamp(Duration::try_from_secs_f64(time).unwrap_or(current)),
                    stamp(duration)
                ));
            } else {
                ui.label(stamp(current));
            }
            if ui
                .add(Slider::new(volume, 0.0..=1.0).text("Volume"))
                .changed()
            {
                self.player.set_volume(*volume);
            }
        });
        stop
    }
}

fn stamp(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn music_decoder_streams_a_wav_without_opening_an_output_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.wav");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&16_036_u32.to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16_u32.to_le_bytes()).unwrap();
        file.write_all(&[1, 0, 1, 0]).unwrap();
        file.write_all(&8_000_u32.to_le_bytes()).unwrap();
        file.write_all(&16_000_u32.to_le_bytes()).unwrap();
        file.write_all(&[2, 0, 16, 0]).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&16_000_u32.to_le_bytes()).unwrap();
        file.write_all(&[0; 16_000]).unwrap();
        drop(file);

        let decoded = decode(score_explorer::audio::Track {
            path,
            title: "Test Song".into(),
        })
        .unwrap();
        assert_eq!(decoded.title, "Test Song");
        assert_eq!(decoded.duration, Some(Duration::from_secs(1)));
        assert_eq!(decoded.source.take(2).collect::<Vec<_>>(), [0.0, 0.0]);
    }
}
