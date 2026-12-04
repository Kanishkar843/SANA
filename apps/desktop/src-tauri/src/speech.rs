use std::{
    io::{self, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Sender},
    thread,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn powershell(script: &str) -> io::Result<Command> {
    let system_root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Windows system folder is unavailable"))?;
    let path = PathBuf::from(system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = Command::new(path);
    command.creation_flags(CREATE_NO_WINDOW).args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);
    Ok(command)
}

pub struct Speech {
    child: Child,
    queue: Option<Sender<String>>,
}

impl Speech {
    pub fn start() -> io::Result<Self> {
        let mut child = powershell(include_str!("speech.ps1"))?
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().expect("piped Windows speech input");
        let (queue, lines) = mpsc::channel::<String>();
        thread::spawn(move || {
            for line in lines {
                if writeln!(input, "{line}").is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            queue: Some(queue),
        })
    }

    pub fn say(&self, line: &str) {
        if let Some(queue) = &self.queue {
            let line = line.replace(char::is_control, " ");
            let line: String = line.chars().take(1400).collect();
            if !line.trim().is_empty() {
                let _ = queue.send(line);
            }
        }
    }

    pub fn finish(&mut self) {
        self.queue.take();
    }

    pub fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.queue.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Sentence and length boundaries keep a streamed reply playable while it arrives.
pub fn chunks(pending: &mut String, delta: &str) -> Vec<String> {
    pending.push_str(delta);
    let mut output = Vec::new();
    loop {
        let end = pending
            .char_indices()
            .find_map(|(index, ch)| {
                (ch == '\n'
                    || matches!(ch, '.' | '!' | '?' | '।')
                        && pending[index + ch.len_utf8()..].starts_with(char::is_whitespace))
                .then_some(index + ch.len_utf8())
            })
            .or_else(|| pending.char_indices().nth(180).map(|(index, _)| index));
        let Some(end) = end else { break };
        output.push(pending.drain(..end).collect());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::chunks;

    #[test]
    fn streams_full_sentences_and_preserves_unicode_remainder() {
        let mut pending = String::from("வணக்கம்");
        assert_eq!(chunks(&mut pending, "! What time"), ["வணக்கம்!"]);
        assert_eq!(pending, " What time");
        assert_eq!(
            chunks(&mut pending, " is it? Yes. "),
            [" What time is it?", " Yes."]
        );
    }
}
