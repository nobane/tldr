use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const FRAMES: &[&str] = &["\u{280b}", "\u{2819}", "\u{2839}", "\u{2838}", "\u{283c}", "\u{2834}", "\u{2826}", "\u{2827}", "\u{2807}", "\u{280f}"];

pub struct Spinner {
    running: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Spinner {
    pub fn start(message: &str) -> Self {
        let running = Arc::new(AtomicBool::new(true));

        // Only show spinner if stderr is a TTY
        if !io::stderr().is_terminal() {
            return Spinner {
                running,
                handle: None,
            };
        }

        let r = running.clone();
        let msg = message.to_string();
        let handle = thread::spawn(move || {
            let mut i = 0;
            while r.load(Ordering::Relaxed) {
                // Use \r + padding spaces to clear previous content, works on all terminals
                // including Windows 10+ Terminal where ANSI \x1b[2K is supported but
                // padding is safer for older conhost.
                eprint!("\r{} {}   ", FRAMES[i % FRAMES.len()], msg);
                let _ = io::stderr().flush();
                i += 1;
                thread::sleep(Duration::from_millis(80));
            }
            // Clear line: \r + spaces + \r (fallback-safe), then ANSI clear for modern terms
            eprint!("\r                              \r\x1b[2K");
            let _ = io::stderr().flush();
        });

        Spinner {
            running,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
