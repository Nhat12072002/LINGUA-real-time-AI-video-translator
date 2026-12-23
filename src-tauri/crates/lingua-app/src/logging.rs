//! The log file. It never contains keys or anything that was said.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tracing_subscriber::EnvFilter;

/// The current log and the ones of earlier starts.
const FILES: usize = 5;

/// Starts to write into a new file in this folder. `LINGUA_LOG` can ask for more detail, for example `lingua=debug`.
pub fn start(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    make_room(folder);
    let file = File::create(name(folder, 0))?;
    let filter = EnvFilter::try_from_env("LINGUA_LOG").unwrap_or_else(|_| EnvFilter::new("warn,lingua=info"));
    // It fails only when a log exists already, for example in tests.
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(Mutex::new(file)).try_init();
    log_panics();
    Ok(())
}

fn name(folder: &Path, age: usize) -> PathBuf {
    folder.join(if age == 0 { "lingua.log".to_owned() } else { format!("lingua.{age}.log") })
}

fn make_room(folder: &Path) {
    for age in (1..FILES).rev() {
        // A missing file is normal, and a locked one only means that an old log is lost.
        let _ = fs::rename(name(folder, age - 1), name(folder, age));
    }
}

/// A defect must leave a trace, also in a program without a console.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = payload.downcast_ref::<&str>().copied().or(payload.downcast_ref::<String>().map(String::as_str));
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_owned();
        tracing::error!(place, thread, "defect: {}", harmless(message.unwrap_or("unknown")));
        default(info);
    }));
}

/// Leaves out the values that a message quotes, because one of them could be a transcript.
fn harmless(message: &str) -> &str {
    let without_value = message.split(": ").next().unwrap_or_default();
    without_value.split(" of `").next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_logs_move_on_and_the_oldest_disappears() {
        let folder = std::env::temp_dir().join(format!("lingua-logs-{}", uuid::Uuid::now_v7()));
        fs::create_dir_all(&folder).unwrap();
        for start in 0..7 {
            make_room(&folder);
            fs::write(name(&folder, 0), start.to_string()).unwrap();
        }
        let content = |age| fs::read_to_string(name(&folder, age)).ok();
        assert_eq!(
            (content(0).as_deref(), content(1).as_deref(), content(4).as_deref()),
            (Some("6"), Some("5"), Some("2"))
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), FILES);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_panic_message_does_not_quote_a_transcript() {
        for (message, harmless_part) in [
            ("called `Result::unwrap()` on an `Err` value: \"secret\"", "called `Result::unwrap()` on an `Err` value"),
            (
                "byte index 1 is not a char boundary; it is inside 'x' (bytes 0..3) of `secret`",
                "byte index 1 is not a char boundary; it is inside 'x' (bytes 0..3)",
            ),
            ("index out of bounds", "index out of bounds"),
        ] {
            assert_eq!(harmless(message), harmless_part);
        }
    }
}
