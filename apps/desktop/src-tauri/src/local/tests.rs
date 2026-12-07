#[cfg(windows)]
use super::filesystem::system_program;
use super::*;
use std::path::PathBuf;

fn memory() -> Local {
    Local::from_connection(Connection::open_in_memory().unwrap()).unwrap()
}

#[test]
fn routes_exact_tamil_and_code_switched_phrases_without_widening_app_access() {
    use super::grammar::{parse, App, Intent};

    assert!(matches!(parse("இப்போது நேரம் என்ன?"), Some(Intent::Time)));
    assert!(matches!(parse("date என்ன"), Some(Intent::Date)));
    assert!(matches!(
        parse("calculator திறந்து விடு"),
        Some(Intent::Launch(App::Calculator))
    ));
    assert!(matches!(
        parse("கண்டுபிடி README"),
        Some(Intent::Search("README"))
    ));
    assert!(parse("powershell திறந்து விடு").is_none());
    assert!(parse("calculator open pannu and delete file").is_none());

    let mut local = memory();
    assert!(local.route("குறிப்பு தமிழ் பயிற்சி").unwrap().is_some());
    assert!(local
        .route("என் குறிப்பை படி")
        .unwrap()
        .unwrap()
        .contains("தமிழ் பயிற்சி"));
}

#[test]
fn routes_only_recognized_commands_and_checks_arithmetic() {
    let mut local = memory();
    assert_eq!(
        local
            .route("Sana, calculate 18 times 24?")
            .unwrap()
            .unwrap(),
        "432."
    );
    assert_eq!(
        local
            .route("calculate eighteen times twenty four")
            .unwrap()
            .unwrap(),
        "432."
    );
    assert_eq!(calculate("15--3"), "18.");
    assert_eq!(calculate("3×4"), "12.");
    assert!(calculate("9223372036854775807 plus 1").contains("outside"));
    assert!(calculate("7 / 0").contains("undefined"));
    assert!(local.route("open cmd.exe /c calc").unwrap().is_none());
    assert!(local.route("delete my recent note").unwrap().is_none());
    assert!(local
        .route("what time is it")
        .unwrap()
        .unwrap()
        .contains("It's "));
}

#[test]
fn sqlite_keeps_categories_local_and_audit_excludes_private_text() {
    let mut local = memory();
    local
        .route("Sana, take a note Call Meera tomorrow.")
        .unwrap();
    assert_eq!(
        local.route("read note").unwrap().unwrap(),
        "Call Meera tomorrow"
    );
    assert!(local.history_for_online().unwrap().is_empty());
    local
        .save_exchange("Approved question", "A response")
        .unwrap();
    assert_eq!(
        local.history_for_online().unwrap(),
        [("Approved question".into(), "A response".into())]
    );
    let records: serde_json::Value = serde_json::from_str(&local.export_json().unwrap()).unwrap();
    assert!(records["notes"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Meera"));
    assert!(!records["audit"].to_string().contains("Meera"));
    local.clear_category("conversation").unwrap();
    assert!(local.history_for_online().unwrap().is_empty());
    assert!(!local.route("read note").unwrap().unwrap().is_empty());
    local.clear_category("notes").unwrap();
    assert_eq!(
        local.route("read note").unwrap().unwrap(),
        "You have no saved notes."
    );
}

#[test]
fn schedules_and_acknowledges_due_reminders_and_prunes_old_records() {
    let mut local = memory();
    let part = reminder_parts("twenty five minutes to Stretch").unwrap();
    assert_eq!(part, (25, 60, "Stretch"));
    assert!(reminder_parts("999999999999999 days to stretch").is_none());
    local.route("remind me in five minutes to stretch").unwrap();
    assert!(local.due_reminders().unwrap().is_empty());
    local
        .db
        .execute(
            "UPDATE reminders SET due_at = ?1",
            [Utc::now().timestamp() - 2],
        )
        .unwrap();
    let reminders = local.due_reminders().unwrap();
    assert_eq!(reminders[0].text, "stretch");
    local.acknowledge_reminder(reminders[0].id).unwrap();
    assert!(local.due_reminders().unwrap().is_empty());
    local.route("note old data").unwrap();
    local
        .db
        .execute("UPDATE notes SET created_at = 1", [])
        .unwrap();
    local.set_retention_days(1).unwrap();
    assert_eq!(
        local.route("read note").unwrap().unwrap(),
        "You have no saved notes."
    );
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let parent = std::env::current_dir().unwrap();
        for suffix in 0..100 {
            let candidate = parent.join(format!(
                "sana-local-fixture-{}-{suffix}",
                std::process::id()
            ));
            if fs::create_dir(&candidate).is_ok() {
                return Self(candidate);
            }
        }
        panic!("could not create an isolated fixture");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("sana-local-fixture-"))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn file_search_is_read_only_and_scoped() {
    let fixture = Fixture::new();
    let scope = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir_all(scope.join("docs")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(scope.join("docs/README.txt"), "hello").unwrap();
    fs::write(scope.join("README.pem"), "sensitive fixture").unwrap();
    fs::write(outside.join("README-outside.txt"), "out of scope").unwrap();
    let mut local = Local::open(&fixture.0.join("application_data")).unwrap();
    assert!(local.approve_root(&scope.join("..")).is_err());
    assert!(local.approve_root(Path::new("relative")).is_err());
    let name = local.approve_root(&scope).unwrap();
    let found = local
        .route("Sana, find README in my approved project folder")
        .unwrap()
        .unwrap();
    assert!(found.contains("README.txt"), "{found}");
    assert!(!found.contains(".pem"));
    assert!(!found.contains("outside"));
    assert!(local
        .route("find ../README")
        .unwrap()
        .unwrap()
        .contains("file name only"));
    local.remove_root(&name).unwrap();
    assert!(local.roots().unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn file_search_skips_a_windows_junction() {
    let fixture = Fixture::new();
    let scope = fixture.0.join("project");
    let outside = fixture.0.join("outside");
    fs::create_dir(&scope).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("README-escaped.txt"), "out of scope").unwrap();
    let junction = scope.join("junction");
    let status = std::process::Command::new(system_program("System32/WindowsPowerShell/v1.0/powershell.exe").unwrap())
        .args(["-NoProfile", "-NonInteractive", "-Command",
               "New-Item -ErrorAction Stop -ItemType Junction -Path $env:SANA_TEST_JUNCTION -Target $env:SANA_TEST_OUTSIDE | Out-Null"])
        .env("SANA_TEST_JUNCTION", &junction)
        .env("SANA_TEST_OUTSIDE", &outside)
        .status().unwrap();
    assert!(status.success());
    let mut local = memory();
    local.approve_root(&scope).unwrap();
    let search = local.route("find README").unwrap().unwrap();
    assert!(!search.contains("README-escaped"), "{search}");
    fs::remove_dir(junction).unwrap();
}
