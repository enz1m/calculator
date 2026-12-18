use crate::app::Saved;
use crate::number::MAX_EXPRESSION_BYTES;
use enzui_core::atomic_state::{open_state_file_nofollow, save_atomic_raw};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

pub(crate) const MAX_BYTES: u64 = 1_048_576;

pub(crate) fn load(path: &Path) -> io::Result<Saved> {
    let file = match open_state_file_nofollow(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Saved::default()),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "history exceeds size limit",
        ));
    }
    let saved: Saved = serde_json::from_slice(&bytes)?;
    if saved.history.len() > 100
        || saved.history.iter().any(|entry| {
            entry.expression.len() > MAX_EXPRESSION_BYTES
                || entry.result.len() > MAX_EXPRESSION_BYTES
                || !entry.answer.is_valid()
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid history entry",
        ));
    }
    Ok(saved)
}

pub(crate) fn save(path: &Path, saved: &Saved) -> io::Result<()> {
    let bytes = serde_json::to_vec(saved)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "history exceeds size limit",
        ));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    save_atomic_raw(path, &bytes)
}

struct WriteJob {
    path: PathBuf,
    saved: Saved,
    done: iced::futures::channel::oneshot::Sender<io::Result<()>>,
}

pub(crate) struct BackgroundWriter {
    sender: Option<mpsc::SyncSender<WriteJob>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl BackgroundWriter {
    pub(crate) fn spawn() -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<WriteJob>(2);
        let handle = thread::Builder::new()
            .name(String::from("calculator-history-save"))
            .spawn(move || {
                while let Ok(job) = receiver.recv() {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        save(&job.path, &job.saved)
                    }))
                    .unwrap_or_else(|_| Err(io::Error::other("history save worker panicked")));
                    let _ = job.done.send(result);
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            handle: Some(handle),
        })
    }

    pub(crate) fn write(
        &self,
        path: PathBuf,
        saved: Saved,
    ) -> Result<iced::futures::channel::oneshot::Receiver<io::Result<()>>, ()> {
        let Some(sender) = self.sender.as_ref() else {
            return Err(());
        };
        let (done, receiver) = iced::futures::channel::oneshot::channel();
        sender
            .try_send(WriteJob { path, saved, done })
            .map_err(|_| ())?;
        Ok(receiver)
    }
}

impl Drop for BackgroundWriter {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
