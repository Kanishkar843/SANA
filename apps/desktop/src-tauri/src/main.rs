#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod local;
mod runtime;
mod speech;
mod voice;

use bridge::Task;
use runtime::{Phase, Runtime, Snapshot};
use std::{
    fs::OpenOptions,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, RunEvent, WindowEvent, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

struct TrayControls(MenuItem<Wry>);

fn publish(app: &AppHandle, runtime: &mut Runtime) -> Snapshot {
    runtime.state.revision = runtime.state.revision.wrapping_add(1);
    let handle = app.clone();
    let (microphone, paused, enabled) = (
        runtime.state.microphone,
        runtime.state.paused,
        runtime.state.settings.wake_enabled,
    );
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = handle.tray_by_id("sana") {
            let label = if microphone {
                "SANA · Microphone active"
            } else {
                "SANA · Microphone off"
            };
            let _ = tray.set_tooltip(Some(label));
        }
        if let Some(control) = handle.try_state::<TrayControls>() {
            let label = if paused {
                "Resume listening"
            } else {
                "Pause listening"
            };
            let _ = control.0.set_text(label);
            let _ = control.0.set_enabled(enabled);
        }
    });
    let snapshot = runtime.state.clone();
    let _ = app.emit_to("main", "sana-state", &snapshot);
    snapshot
}

fn edit(app: &AppHandle, change: impl FnOnce(&mut Runtime) -> Result<(), String>) -> Snapshot {
    let state = app.state::<Mutex<Runtime>>();
    let mut current = state.lock().expect("SANA runtime mutex");
    if let Err(error) = change(&mut current) {
        current.state.notice = error;
    }
    publish(app, &mut current)
}

#[tauri::command]
fn desktop_ready(app: AppHandle) -> Snapshot {
    edit(&app, |current| {
        current.mounted();
        Ok(())
    })
}

#[tauri::command]
fn finish_onboarding(app: AppHandle) -> Snapshot {
    edit(&app, |current| {
        current.state.settings.setup_complete = true;
        current.save()
    })
}

#[tauri::command]
fn toggle_pause(app: AppHandle) -> Snapshot {
    edit(&app, |current| {
        if current.state.settings.wake_enabled {
            current.toggle_pause();
        }
        Ok(())
    })
}

#[tauri::command]
fn set_speech_language(app: AppHandle, language: String) -> Snapshot {
    edit(&app, |current| {
        if !matches!(language.as_str(), "auto" | "en" | "ta" | "omni") {
            return Err("That recognition language is unavailable.".into());
        }
        if language == "omni" && !voice::omnilingual_ready(&current.assets) {
            return Err("Install the optional Tamil accuracy model first.".into());
        }
        let previous = std::mem::replace(&mut current.state.settings.speech_language, language);
        if let Err(error) = current.save() {
            current.state.settings.speech_language = previous;
            return Err(error);
        }
        current.stop_capture();
        current.sync_capture();
        Ok(())
    })
}

#[tauri::command]
fn set_boolean(app: AppHandle, key: String, value: bool) -> Snapshot {
    edit(&app, |current| {
        let previous = current.state.settings.clone();
        let settings = &mut current.state.settings;
        match key.as_str() {
            "wake_enabled" => {
                settings.wake_enabled = value;
                if !value {
                    settings.background = false;
                }
            }
            "background" if settings.wake_enabled => settings.background = value,
            "captions" => settings.captions = value,
            "online" => {
                settings.online = value;
                if !value {
                    settings.news_at_launch = false;
                }
            }
            "news_at_launch" if settings.online => settings.news_at_launch = value,
            "autostart" => {
                let action = if value {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
                action.map_err(|_| "Could not change startup with Windows.")?;
                settings.autostart = value;
            }
            _ => return Err("That setting is unavailable.".into()),
        }
        if let Err(error) = current.save() {
            current.state.settings = previous;
            return Err(error);
        }
        if key == "captions" {
            current.update_caption_preference();
        }
        if key == "online" && !value {
            current.cancel_turn();
        }
        if key == "wake_enabled" {
            current.state.paused = false;
            if !value {
                current.cancel_turn();
            }
        }
        current.state.notice.clear();
        current.sync_capture();
        Ok(())
    })
}

#[tauri::command]
fn set_number(app: AppHandle, key: String, value: f32) -> Snapshot {
    edit(&app, |current| {
        let previous = current.state.settings.clone();
        match key.as_str() {
            "sensitivity" if (0.15..=0.65).contains(&value) => {
                current.state.settings.sensitivity = value
            }
            "retention_days" if [7.0, 30.0, 90.0].contains(&value) => {
                current.local.set_retention_days(value as u32)?;
                current.state.settings.retention_days = value as u32;
            }
            _ => return Err("That setting value is unavailable.".into()),
        }
        if let Err(error) = current.save() {
            current.state.settings = previous;
            return Err(error);
        }
        if key == "sensitivity" {
            current.stop_capture();
            current.sync_capture();
        }
        Ok(())
    })
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Snapshot {
    let choice = app
        .dialog()
        .file()
        .set_title("Choose a read-only SANA folder")
        .blocking_pick_folder();
    edit(&app, |current| {
        if let Some(choice) = choice {
            let path = choice.into_path().map_err(|_| "Choose a local folder.")?;
            current.local.approve_root(&path)?;
            current.state.roots = current.local.roots()?;
            current.state.notice = "Folder approved for read-only search.".into();
        }
        Ok(())
    })
}

#[tauri::command]
fn remove_folder(app: AppHandle, index: usize) -> Snapshot {
    edit(&app, |current| {
        let root = current
            .state
            .roots
            .get(index)
            .ok_or("That folder is unavailable.")?
            .clone();
        current.local.remove_root(&root)?;
        current.state.roots = current.local.roots()?;
        current.state.notice = "Folder access removed.".into();
        Ok(())
    })
}

#[tauri::command]
async fn export_data(app: AppHandle) -> Snapshot {
    let choice = app
        .dialog()
        .file()
        .set_title("Export SANA local data")
        .set_file_name("sana-data.json")
        .blocking_save_file();
    edit(&app, |current| {
        if let Some(choice) = choice {
            let path = choice
                .into_path()
                .map_err(|_| "Choose a local export path.")?;
            let data = current.local.export_json()?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|_| "Choose a new filename. Existing files are preserved.")?;
            file.write_all(data.as_bytes())
                .map_err(|_| "The export could not be saved.")?;
            current.state.notice = "SANA data exported.".into();
        }
        Ok(())
    })
}

#[tauri::command]
async fn clear_data(app: AppHandle, category: String) -> Snapshot {
    let category = match category.as_str() {
        "history" => "conversation",
        "notes" => "notes",
        "reminders" => "reminders",
        "audit" => "audit",
        _ => return edit(&app, |_| Err("Unknown data category.".into())),
    };
    let confirmed = app
        .dialog()
        .message(format!(
            "Permanently clear SANA’s local {category} records?"
        ))
        .title("Clear local data")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show();
    edit(&app, |current| {
        if confirmed {
            current.local.clear_category(category)?;
            current.state.notice = "Selected local records cleared.".into();
        }
        Ok(())
    })
}

#[tauri::command]
fn show_diagnostics(app: AppHandle) -> Snapshot {
    edit(&app, |current| {
        current.state.notice = current.diagnostics();
        Ok(())
    })
}

#[tauri::command]
async fn install_models(app: AppHandle, omnilingual: bool) -> Snapshot {
    let description = if omnilingual {
        "Install the optional Tamil accuracy model (365,439,124 bytes)? The model is Apache-2.0, runs on this device, and is experimental. Install the regular speech assets for wake detection as well."
    } else {
        concat!(
        "Install 134,044,444 bytes of local speech assets from the official sherpa-onnx releases?\n\n",
        "GigaSpeech wake detector (17,626,723 bytes, Apache-2.0 archive metadata), ",
        "Whisper multilingual Tiny int8 (116,204,861 bytes, MIT), ",
        "and Silero VAD int8 (212,860 bytes, MIT). Download checksums are verified."
    )
    };
    let accepted = app
        .dialog()
        .message(description)
        .title("Install local speech assets")
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show();
    edit(&app, |current| {
        if !accepted {
            return Ok(());
        }
        if current.install.is_some() {
            return Err("The speech download is already running.".into());
        }
        let script = current.resource.join("runtime/install-speech-models.ps1");
        if !script.is_file() {
            return Err("The packaged speech installer is unavailable.".into());
        }
        let root = std::env::var_os("SystemRoot").ok_or("Windows system folder is unavailable.")?;
        let exe = PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut command = Command::new(exe);
        command
            .creation_flags(0x0800_0000)
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(bridge::child_script_path(&script))
            .arg("-ModelDirectory")
            .arg(&current.assets)
            .arg("-AcceptDownload");
        if omnilingual {
            command.arg("-Omnilingual");
        }
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "The speech installer could not start.")?;
        current.install = Some(child);
        current.state.notice = "Downloading and verifying speech assets…".into();
        Ok(())
    })
}

#[tauri::command]
async fn remove_models(app: AppHandle) -> Snapshot {
    let accepted = app
        .dialog()
        .message(
            "Remove SANA’s downloaded speech assets? They can be installed again from Settings.",
        )
        .title("Remove local speech assets")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show();
    edit(&app, |current| {
        if !accepted {
            return Ok(());
        }
        if current.install.is_some() {
            return Err("Wait for the speech download to finish first.".into());
        }
        current.stop_capture();
        let opted_in = current.state.settings.wake_enabled;
        current.state.settings.wake_enabled = false;
        current.state.settings.background = false;
        if opted_in {
            current.save()?;
        }
        if current.assets.exists() {
            std::fs::remove_dir_all(&current.assets)
                .map_err(|_| "Speech assets are still in use or could not be removed.")?;
        }
        current.update_assets_label();
        current.state.phase = Phase::Idle;
        current.state.notice = "Local speech assets removed.".into();
        Ok(())
    })
}

#[tauri::command]
fn connect_chatgpt(app: AppHandle) -> Snapshot {
    edit(&app, |current| current.start_bridge(Task::Connect, None))
}

#[tauri::command]
fn answer_consent(app: AppHandle, id: u64, allowed: bool) -> Snapshot {
    edit(&app, |current| current.answer(id, allowed))
}

#[tauri::command]
fn refresh_news(app: AppHandle) -> Snapshot {
    edit(&app, Runtime::start_news)
}

fn news_url(citation: &str) -> Option<tauri::Url> {
    let url = tauri::Url::parse(citation).ok()?;
    let allowed = matches!(
        url.host_str(),
        Some("openai.com" | "deepmind.google" | "developer.nvidia.com")
    );
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && allowed)
        .then_some(url)
}

#[tauri::command]
fn open_news(app: AppHandle, index: usize) -> Snapshot {
    edit(&app, |current| {
        let source = &current
            .state
            .news
            .get(index)
            .ok_or("That citation is unavailable.")?
            .citation;
        let url = news_url(source).ok_or("This source URL is outside the approved news sites.")?;
        let root = std::env::var_os("SystemRoot").ok_or("Windows system folder is unavailable.")?;
        Command::new(PathBuf::from(root).join("explorer.exe"))
            .arg(url.as_str())
            .spawn()
            .map_err(|_| "The citation could not open.")?;
        Ok(())
    })
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn quit(app: &AppHandle) {
    if let Some(state) = app.try_state::<Mutex<Runtime>>() {
        state.lock().expect("SANA runtime mutex").shutdown();
    }
    app.exit(0);
}

fn run_loop(app: AppHandle) {
    thread::spawn(move || loop {
        let (wake, microphone) = {
            let state = app.state::<Mutex<Runtime>>();
            let mut runtime = state.lock().expect("SANA runtime mutex");
            if runtime.state.phase == Phase::ShuttingDown {
                return;
            }
            let mut changed = runtime.tick();
            if let Some(result) = runtime.install.as_mut().and_then(install_result) {
                runtime.install.take();
                runtime.update_assets_label();
                runtime.state.notice = if result {
                    "Speech assets installed.".into()
                } else {
                    "Speech assets could not be installed. Check the connection and retry.".into()
                };
                runtime.sync_capture();
                changed = true;
            }
            if changed {
                publish(&app, &mut runtime);
            }
            (
                std::mem::take(&mut runtime.wake_focus),
                runtime.state.microphone,
            )
        };
        if wake {
            show_main(&app);
        }
        thread::sleep(Duration::from_millis(if microphone { 45 } else { 100 }));
    });
}

fn install_result(child: &mut std::process::Child) -> Option<bool> {
    match child.try_wait() {
        Ok(Some(status)) => Some(status.success()),
        Ok(None) => None,
        Err(_) => Some(false),
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            desktop_ready,
            finish_onboarding,
            toggle_pause,
            set_speech_language,
            set_boolean,
            set_number,
            choose_folder,
            remove_folder,
            export_data,
            clear_data,
            show_diagnostics,
            install_models,
            connect_chatgpt,
            answer_consent,
            refresh_news,
            open_news,
            remove_models
        ])
        .setup(|app| {
            let app_data = app.path().app_local_data_dir()?;
            let assets = app_data.join("models");
            let resource = app.path().resource_dir()?;
            let mut runtime = Runtime::new(app_data, assets, resource)?;
            runtime.state.settings.autostart = app.autolaunch().is_enabled().unwrap_or(false);
            app.manage(Mutex::new(runtime));
            let open = MenuItem::with_id(app, "open", "Open SANA", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause", "Pause listening", false, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit SANA", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &pause, &quit_item])?;
            app.manage(TrayControls(pause));
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("SANA tray icon is missing")?;
            TrayIconBuilder::with_id("sana")
                .icon(icon)
                .menu(&menu)
                .tooltip("SANA · Microphone off")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => quit(app),
                    "open" => show_main(app),
                    "pause" => {
                        toggle_pause(app.clone());
                    }
                    _ => {}
                })
                .build(app)?;
            run_loop(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let _ = window.hide();
                edit(window.app_handle(), |current| {
                    current.set_foreground(false);
                    Ok(())
                });
                api.prevent_close();
            }
            WindowEvent::Focused(_) | WindowEvent::Resized(_) => {
                let visible =
                    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
                edit(window.app_handle(), |current| {
                    current.set_foreground(visible);
                    Ok(())
                });
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Could not start SANA")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                if let Some(state) = app.try_state::<Mutex<Runtime>>() {
                    state.lock().expect("SANA runtime mutex").shutdown();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::news_url;

    #[test]
    fn citation_is_restricted_to_explicit_https_hosts() {
        assert!(news_url("https://openai.com/news/entry/").is_some());
        assert!(news_url("https://openai.com.attacker.example/test").is_none());
        assert!(news_url("https://openai.com@attacker.example/test").is_none());
        assert!(news_url("file:///C:/Users/test").is_none());
    }
}
