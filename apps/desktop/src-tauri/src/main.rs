#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State, WindowEvent,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Booting,
    Speaking,
    Ready,
    SpeechError,
    ShuttingDown,
}

#[derive(Default)]
struct Session {
    phase: Phase,
    speech: Option<Child>,
}

#[derive(Default)]
struct DesktopState(Arc<Mutex<Session>>);

fn emit_phase(app: &AppHandle, phase: Phase) {
    let label = match phase {
        Phase::Speaking => "speaking",
        Phase::Ready => "ready",
        Phase::SpeechError => "speech-error",
        Phase::Booting | Phase::ShuttingDown => return,
    };
    let _ = app.emit_to("main", "sana-phase", label);
}

fn start_greeting() -> std::io::Result<Child> {
    let script = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$speech = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $female = $speech.GetInstalledVoices() | Where-Object {
        $_.Enabled -and $_.VoiceInfo.Gender -eq 'Female'
    } | Select-Object -First 1
    if ($female) { $speech.SelectVoice($female.VoiceInfo.Name) }
    $speech.SetOutputToDefaultAudioDevice()
    $speech.Speak('Hello. SANA is ready.')
    $speech.Speak('Innaiku enna solve panna porom??')
} finally {
    $speech.Dispose()
}
"#;
    let system_root = std::env::var_os("SystemRoot")
        .ok_or_else(|| std::io::Error::other("Windows system folder is unavailable"))?;
    let powershell =
        PathBuf::from(system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    Command::new(powershell)
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

#[tauri::command]
fn desktop_ready(app: AppHandle, state: State<DesktopState>) {
    let session = Arc::clone(&state.0);
    {
        let mut current = session.lock().expect("SANA session is poisoned");
        if current.phase != Phase::Booting {
            emit_phase(&app, current.phase);
            return;
        }
        match start_greeting() {
            Ok(child) => {
                current.speech = Some(child);
                current.phase = Phase::Speaking;
            }
            Err(_) => {
                current.phase = Phase::SpeechError;
                emit_phase(&app, current.phase);
                return;
            }
        }
        emit_phase(&app, current.phase);
    }

    thread::spawn(move || loop {
        let mut current = session.lock().expect("SANA session is poisoned");
        let Some(speech) = current.speech.as_mut() else {
            return;
        };
        current.phase = match speech.try_wait() {
            Ok(None) => {
                drop(current);
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            Ok(Some(status)) if status.success() => Phase::Ready,
            Ok(Some(_)) | Err(_) => Phase::SpeechError,
        };
        current.speech = None;
        emit_phase(&app, current.phase);
        return;
    });
}

fn quit(app: &AppHandle) {
    let state = app.state::<DesktopState>();
    let speech = {
        let mut current = state.0.lock().expect("SANA session is poisoned");
        current.phase = Phase::ShuttingDown;
        current.speech.take()
    };
    if let Some(mut child) = speech {
        let _ = child.kill();
        let _ = child.wait();
    }
    app.exit(0);
}

fn main() {
    tauri::Builder::default()
        .manage(DesktopState::default())
        .invoke_handler(tauri::generate_handler![desktop_ready])
        .setup(|app| {
            let open = MenuItem::with_id(app, "open", "Open SANA", true, None::<&str>)?;
            let paused = MenuItem::with_id(app, "paused", "Microphone off", false, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit SANA", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &paused, &quit_item])?;
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("SANA tray icon is missing")?;
            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .tooltip("SANA · Microphone off")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => quit(app),
                    "open" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("Could not start SANA");
}
