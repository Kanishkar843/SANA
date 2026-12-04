use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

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
            .arg(script)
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
