use std::io;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

type Terminate = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub struct Progress {
    cancelled: AtomicBool,
    completed: AtomicUsize,
    terminate: Mutex<Option<Terminate>>,
}

impl Progress {
    #[cfg(feature = "desktop")]
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(terminate) = self.terminate.lock().unwrap().take() {
            terminate();
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    #[cfg(feature = "desktop")]
    pub fn completed(&self) -> usize {
        self.completed.load(Ordering::Relaxed)
    }

    #[cfg(all(test, feature = "desktop"))]
    pub fn has_child(&self) -> bool {
        self.terminate.lock().unwrap().is_some()
    }

    pub fn advance(&self) {
        self.completed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn watch(&self, terminate: impl FnOnce() + Send + 'static) -> ChildGuard<'_> {
        let mut current = self.terminate.lock().unwrap();
        if self.cancelled() {
            terminate();
        } else {
            *current = Some(Box::new(terminate));
        }
        ChildGuard(self)
    }
}

pub struct ChildGuard<'a>(&'a Progress);

impl Drop for ChildGuard<'_> {
    fn drop(&mut self) {
        self.0.terminate.lock().unwrap().take();
    }
}

pub fn checkpoint(progress: Option<&Progress>) -> io::Result<()> {
    if progress.is_some_and(Progress::cancelled) {
        Err(io::Error::other("benchmark cancelled"))
    } else {
        Ok(())
    }
}
