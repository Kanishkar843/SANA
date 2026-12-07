use serde_json::Value;
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

pub fn child_script_path(path: &Path) -> PathBuf {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = r"\\?\".encode_utf16().collect();
    if let Some(tail) = wide.strip_prefix(prefix.as_slice()) {
        if tail.len() >= 3
            && tail[0] <= 127
            && (tail[0] as u8).is_ascii_alphabetic()
            && tail[1..3] == [b':' as u16, b'\\' as u16]
        {
            return PathBuf::from(OsString::from_wide(tail));
        }
        let unc: Vec<u16> = r"UNC\".encode_utf16().collect();
        if let Some(tail) = tail.strip_prefix(unc.as_slice()) {
            let mut ordinary = vec![b'\\' as u16, b'\\' as u16];
            ordinary.extend_from_slice(tail);
            return PathBuf::from(OsString::from_wide(&ordinary));
        }
    }
    path.to_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Status,
    Connect,
    Respond,
    News,
}

impl Task {
    fn command(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Connect => "connect",
            Self::Respond => "respond",
            Self::News => "news",
        }
    }
}

pub struct Bridge {
    pub task: Task,
    child: Child,
    events: Receiver<Value>,
    deadline: Instant,
}

impl Bridge {
    pub fn start(resource_dir: &Path, task: Task, input: Option<Value>) -> Result<Self, String> {
        let directory = resource_dir.join("runtime");
        let node = directory.join("node.exe");
        let script = directory.join("sana-online.mjs");
        if !node.is_file() || !script.is_file() {
            return Err("The bundled online runtime is unavailable.".into());
        }
        let mut child = Command::new(node)
            .creation_flags(0x0800_0000)
            .arg(child_script_path(&script))
            .arg(task.command())
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "The online bridge could not start.")?;
        let mut stdin = child.stdin.take().expect("bridge input pipe");
        let stdout = child.stdout.take().expect("bridge output pipe");
        thread::spawn(move || {
            if let Some(input) = input {
                let _ = writeln!(stdin, "{input}");
            }
        });
        let (tx, events) = mpsc::sync_channel(64);
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.len() > 256_000 {
                    break;
                }
                if let Ok(event) = serde_json::from_str(&line) {
                    if tx.send(event).is_err() {
                        break;
                    }
                }
            }
        });
        let duration = match task {
            Task::Connect => 315,
            Task::Status => 20,
            Task::Respond => 150,
            Task::News => 35,
        };
        Ok(Self {
            task,
            child,
            events,
            deadline: Instant::now() + Duration::from_secs(duration),
        })
    }

    pub fn next(&self) -> Result<Option<Value>, String> {
        if Instant::now() >= self.deadline {
            return Err("The online request timed out.".into());
        }
        match self.events.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err("The online connection ended early.".into()),
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::child_script_path;
    use std::path::Path;

    #[test]
    fn passes_ordinary_windows_script_paths_to_node() {
        for (input, expected) in [
            (
                r"\\?\C:\SANA folder\runtime\bridge.mjs",
                r"C:\SANA folder\runtime\bridge.mjs",
            ),
            (r"\\?\UNC\host\share\bridge.mjs", r"\\host\share\bridge.mjs"),
            (r"C:\SANA\bridge.mjs", r"C:\SANA\bridge.mjs"),
        ] {
            assert_eq!(child_script_path(Path::new(input)), Path::new(expected));
        }
    }
}
