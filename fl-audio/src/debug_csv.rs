use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread::JoinHandle;

use crate::FrameOutput;

/// Frames that may queue up while the disk is busy (~6 s at 43 fps).
const QUEUE_FRAMES: usize = 256;

/// Logs every pipeline stage of the live audio, one CSV row per frame.
///
/// [`record`](Self::record) runs inside the realtime audio callback, so it only
/// puts the frame into a preallocated queue; a separate thread does the file I/O.
/// If the disk cannot keep up, frames are skipped instead of blocking the audio,
/// which shows up as a gap in the `frame` column.
pub(crate) struct DebugCsv {
    // Some until drop; closing the channel tells the writer thread to finish.
    sender: Option<SyncSender<(u64, FrameOutput)>>,
    writer: Option<JoinHandle<()>>,
    next_frame: u64,
}

impl DebugCsv {
    /// Creates (or overwrites) the file at `path`. `frame_seconds` is the
    /// duration of one analysis frame, used for the `time_s` column.
    pub(crate) fn create(path: &Path, frame_seconds: f64) -> io::Result<Self> {
        let mut out = BufWriter::new(File::create(path)?);
        // the column names debug_plot.py reads
        writeln!(
            out,
            "frame,time_s,raw_flux,threshold,after_threshold,normalized,final,\
             raw_bass,raw_mid,raw_high,bass,mid,high,drop"
        )?;
        out.flush()?;

        let (sender, receiver) = sync_channel(QUEUE_FRAMES);
        let writer = std::thread::Builder::new().name("debug-csv".into()).spawn(move || {
            if let Err(err) = write_rows(&receiver, &mut out, frame_seconds) {
                eprintln!("Audio: debug CSV stopped: {err}");
            }
        })?;
        Ok(Self { sender: Some(sender), writer: Some(writer), next_frame: 0 })
    }

    /// Queues one frame; never blocks and never allocates.
    pub(crate) fn record(&mut self, frame: &FrameOutput) {
        if let Some(sender) = &self.sender {
            // full queue or stopped writer: skip the row, the lights matter more
            let _ = sender.try_send((self.next_frame, *frame));
        }
        self.next_frame += 1;
    }
}

impl Drop for DebugCsv {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_rows(
    receiver: &Receiver<(u64, FrameOutput)>,
    out: &mut impl Write,
    frame_seconds: f64,
) -> io::Result<()> {
    while let Ok((number, frame)) = receiver.recv() {
        writeln!(
            out,
            "{},{:.4},{},{},{},{},{},{},{},{},{},{},{},{}",
            number,
            number as f64 * frame_seconds,
            frame.raw_flux,
            frame.threshold,
            frame.gated_flux,
            frame.normalized_flux,
            frame.sub_bass,
            frame.raw_bass,
            frame.raw_mid,
            frame.raw_high,
            frame.bass,
            frame.mid,
            frame.high,
            u8::from(frame.is_drop),
        )?;
        // The program usually ends with Ctrl+C, so nothing may stay buffered.
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn temp_csv(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("fl-audio-{}-{name}.csv", std::process::id()))
    }

    fn frame(raw_flux: f32) -> FrameOutput {
        FrameOutput {
            sub_bass: 0.5,
            bass: 0.1,
            mid: 0.2,
            high: 0.3,
            raw_flux,
            threshold: 2.0,
            gated_flux: 3.0,
            normalized_flux: 0.75,
            raw_bass: 6.0,
            raw_mid: 7.0,
            raw_high: 8.0,
            is_drop: raw_flux == 5.0,
        }
    }

    #[test]
    fn writes_one_row_per_frame_with_the_columns_debug_plot_reads() {
        let path = temp_csv("rows");
        let mut csv = DebugCsv::create(&path, 0.5).unwrap();
        csv.record(&frame(4.0));
        csv.record(&frame(5.0));
        drop(csv);

        let content = fs::read_to_string(&path).unwrap_or_default();
        let _ = fs::remove_file(&path);
        assert_eq!(
            content,
            "frame,time_s,raw_flux,threshold,after_threshold,normalized,final,\
             raw_bass,raw_mid,raw_high,bass,mid,high,drop\n\
             0,0.0000,4,2,3,0.75,0.5,6,7,8,0.1,0.2,0.3,0\n\
             1,0.5000,5,2,3,0.75,0.5,6,7,8,0.1,0.2,0.3,1\n"
        );
    }

    /// The program is normally ended with Ctrl+C, which runs no destructors.
    #[test]
    fn rows_reach_the_file_while_recording_is_still_running() {
        let path = temp_csv("live");
        let mut csv = DebugCsv::create(&path, 0.5).unwrap();
        csv.record(&frame(4.0));

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut lines = 0;
        while lines < 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            lines = fs::read_to_string(&path).unwrap_or_default().lines().count();
        }
        drop(csv);
        let _ = fs::remove_file(&path);
        assert_eq!(lines, 2);
    }

    #[test]
    fn unwritable_path_is_reported() {
        assert!(DebugCsv::create(Path::new("/does/not/exist/debug.csv"), 0.5).is_err());
    }
}
