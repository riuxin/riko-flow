use rusqlite::{params, Connection};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
pub type Res<T> = Result<T, String>;
pub fn open(app: &AppHandle) -> Res<Connection> {
    let dir = app.path().app_local_data_dir().map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let c = Connection::open(dir.join("riko.db")).map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(err)?;
    // Overwrite deleted rows instead of leaving their text in free pages.
    c.pragma_update(None, "secure_delete", true).map_err(err)?;
    init(&c)?;
    Ok(c)
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn init(c: &Connection) -> Res<()> {
    if c.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
        .map_err(err)?
        > 0
    {
        return Ok(());
    }
    c.execute_batch("BEGIN IMMEDIATE;
 CREATE VIRTUAL TABLE IF NOT EXISTS history USING fts5(body, app UNINDEXED, stamp UNINDEXED,ms UNINDEXED,engine UNINDEXED);
 CREATE VIRTUAL TABLE IF NOT EXISTS meetings USING fts5(body,stamp UNINDEXED);
 CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS aliases(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS snippets(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS dictionary(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS app_profiles(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS privacy_rules(k TEXT PRIMARY KEY COLLATE NOCASE,v TEXT NOT NULL);
 INSERT OR IGNORE INTO app_profiles VALUES('discord','casual'),('code.exe','code'),('cursor.exe','code'),('outlook','professional'),('gmail','professional'),('terminal','raw');
 INSERT OR IGNORE INTO privacy_rules VALUES('bitwarden','deny'),('1password','deny'),('.env','local'),('incognito','private'),('inprivate','private'),('private browsing','private'),('bank','private');
 INSERT OR IGNORE INTO settings VALUES('retention','off'),('stt','local'),('cleanup','rules');
 PRAGMA user_version=1;COMMIT;").map_err(err)
}
fn table(t: &str) -> Res<&str> {
    match t {
        "settings" | "aliases" | "snippets" | "dictionary" | "app_profiles" | "privacy_rules" => {
            Ok(t)
        }
        _ => Err("Unknown collection".into()),
    }
}
const PROVIDERS: [&str; 4] = ["groq", "openai", "deepgram", "custom"];
/// Rejects anything the UI could not have produced before it reaches storage.
fn validate(group: &str, key: &str, value: Option<&str>) -> Res<()> {
    if key.is_empty() {
        return Err("Enter a name".into());
    }
    if key.len() > 256 || key.chars().any(char::is_control) {
        return Err("Name is too long or contains control characters".into());
    }
    if value.is_some_and(|v| v.len() > 16384 || v.contains('\0')) {
        return Err("Value is too long".into());
    }
    if group == "credentials" {
        return if PROVIDERS.contains(&key) && value.is_none_or(|v| v.len() <= 1024) {
            Ok(())
        } else {
            Err("Invalid API key or service".into())
        };
    }
    table(group)?;
    // Removing a row is always safe, except that settings must stay known names.
    let v = value.unwrap_or_default();
    let allowed = match (group, key) {
        ("settings", "retention" | "translate") => matches!(v, "on" | "off"),
        ("settings", "stt") => v == "local" || PROVIDERS.contains(&v),
        ("settings", "cleanup") => {
            matches!(v, "rules" | "groq" | "openai" | "ollama" | "custom")
        }
        ("settings", "language") => {
            (2..=8).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
        }
        ("settings", "stt_model" | "cleanup_model") => {
            v.len() <= 128
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c))
        }
        ("settings", "endpoint") => return value.map_or(Ok(()), |v| endpoint(v).map(|_| ())),
        ("settings", _) => return Err("Invalid preference".into()),
        ("privacy_rules", _) => {
            value.is_none() || matches!(v, "private" | "deny" | "local" | "no log")
        }
        ("app_profiles", _) => {
            value.is_none() || matches!(v, "casual" | "professional" | "code" | "raw")
        }
        _ => true,
    };
    if allowed || (group == "settings" && value.is_none()) {
        Ok(())
    } else {
        Err("Invalid value".into())
    }
}
fn endpoint(value: &str) -> Res<reqwest::Url> {
    let u = reqwest::Url::parse(value).map_err(err)?;
    if u.scheme() != "https"
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Enter an HTTPS base URL without credentials".into());
    }
    Ok(u)
}
/// True when a saved key would now be sent to a different server.
fn moves_key(old: &str, new: &str) -> bool {
    !old.is_empty()
        && endpoint(old).map(|u| u.origin()).ok() != endpoint(new).map(|u| u.origin()).ok()
}
pub fn rows(c: &Connection, t: &str) -> Res<Vec<(String, String)>> {
    let mut stmt = c
        .prepare(&format!(
            "SELECT k,v FROM {} ORDER BY length(k) DESC,k",
            table(t)?
        ))
        .map_err(err)?;
    let items = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?;
    items.collect::<Result<_, _>>().map_err(err)
}
#[tauri::command]
pub fn save(app: AppHandle, group: String, key: String, value: Option<String>) -> Res<()> {
    let key = key.trim();
    validate(&group, key, value.as_deref())?;
    if group == "credentials" {
        let e = keyring::Entry::new("Riko Flow", key).map_err(err)?;
        return match value {
            Some(v) => e.set_password(&v),
            None => e.delete_credential(),
        }
        .map_err(err);
    }
    let c = open(&app)?;
    let t = table(&group)?;
    if t == "settings"
        && key == "endpoint"
        && moves_key(&get(&c, "endpoint"), value.as_deref().unwrap_or_default())
    {
        match keyring::Entry::new("Riko Flow", "custom")
            .map_err(err)?
            .delete_credential()
        {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(err(e)),
        }
    }
    if let Some(v) = value {
        c.execute(
            &format!("INSERT OR REPLACE INTO {t} VALUES(?1,?2)"),
            params![key, v],
        )
    } else {
        c.execute(&format!("DELETE FROM {t} WHERE k=?1"), [key])
    }
    .map_err(err)?;
    Ok(())
}
fn erase(c: &Connection, group: &str) -> Res<()> {
    let t = match group {
        "history" | "meetings" => group,
        _ => return Err("Unknown collection".into()),
    };
    // Rebuilding drops the old search terms and VACUUM rewrites the file without them.
    c.execute_batch(&format!(
        "DELETE FROM {t}; INSERT INTO {t}({t}) VALUES('rebuild'); VACUUM;"
    ))
    .map_err(err)
}
#[tauri::command]
pub fn clear(app: AppHandle, group: String) -> Res<()> {
    erase(&open(&app)?, &group)
}
#[tauri::command]
pub fn list(app: AppHandle, group: String, query: String) -> Res<Value> {
    if query.len() > 256 {
        return Err("Search text is too long".into());
    }
    let c = open(&app)?;
    if !matches!(group.as_str(), "history" | "meetings") {
        return Ok(json!(rows(&c, &group)?));
    }
    let extra = if group == "history" {
        ",app,ms,engine"
    } else {
        ",'Meeting',0,'Local'"
    };
    let sql=format!("SELECT rowid,body,stamp{extra} FROM {group} WHERE rowid IN (SELECT rowid FROM {group} WHERE {group} MATCH ?1) ORDER BY rowid DESC LIMIT 200");
    let q = format!("\"{}\"*", query.replace('"', "\"\""));
    let mut s=c.prepare(if query.trim().is_empty(){if group=="history"{"SELECT rowid,body,stamp,app,ms,engine FROM history ORDER BY rowid DESC LIMIT 200"}else{"SELECT rowid,body,stamp,'Meeting',0,'Local' FROM meetings ORDER BY rowid DESC LIMIT 200"}}else{&sql}).map_err(err)?;
    let mut values = vec![];
    let mut cursor = s
        .query(rusqlite::params_from_iter(
            (!query.trim().is_empty()).then_some(q),
        ))
        .map_err(err)?;
    while let Some(r) = cursor.next().map_err(err)? {
        values.push(json!({"id":r.get::<_,i64>(0).map_err(err)?,"text":r.get::<_,String>(1).map_err(err)?,"stamp":r.get::<_,String>(2).map_err(err)?,"app":r.get::<_,String>(3).map_err(err)?,"ms":r.get::<_,i64>(4).map_err(err)?,"engine":r.get::<_,String>(5).map_err(err)?}))
    }
    Ok(json!(values))
}
#[derive(Default)]
pub struct Policy {
    pub local: bool,
    pub deny: bool,
    pub retain: bool,
    pub style: String,
}
pub fn policy(c: &Connection, window: &str) -> Res<Policy> {
    let name = window.to_lowercase();
    let mut p = Policy {
        retain: get(c, "retention") == "on",
        ..Default::default()
    };
    for (k, v) in rows(c, "privacy_rules")? {
        if name.contains(&k.to_lowercase()) {
            match v.as_str() {
                "local" => p.local = true,
                "private" => {
                    p.local = true;
                    p.retain = false
                }
                "no log" => p.retain = false,
                _ => p.deny = true,
            }
        }
    }
    for (k, v) in rows(c, "app_profiles")? {
        if name.contains(&k.to_lowercase()) {
            p.style = v;
            break;
        }
    }
    Ok(p)
}
pub fn get(c: &Connection, key: &str) -> String {
    c.query_row("SELECT v FROM settings WHERE k=?1", [key], |r| r.get(0))
        .unwrap_or_default()
}
pub fn route(c: &Connection, p: &Policy, stage: &str) -> Res<Option<crate::providers::Api>> {
    if p.deny {
        return Err("Dictation disabled by privacy rule".into());
    }
    if p.local {
        return Ok(None);
    }
    let name = get(c, stage);
    let base = match name.as_str() {
        "local" | "rules" | "" => return Ok(None),
        "openai" => "https://api.openai.com/v1".into(),
        "groq" => "https://api.groq.com/openai/v1".into(),
        "deepgram" => "https://api.deepgram.com/v1".into(),
        "ollama" => "http://127.0.0.1:11434/v1".into(),
        "custom" => get(c, "endpoint"),
        _ => return Err("Unknown service".into()),
    };
    let model = match (stage, name.as_str()) {
        ("stt", "groq") => "whisper-large-v3-turbo".into(),
        ("stt", "openai") => "gpt-4o-mini-transcribe".into(),
        (_, "deepgram") => "nova-3".into(),
        (_, "groq") => "llama-3.1-8b-instant".into(),
        (_, "openai") => "gpt-4.1-mini".into(),
        _ => get(c, &format!("{stage}_model")),
    };
    let token = if name == "ollama" {
        String::new()
    } else {
        keyring::Entry::new("Riko Flow", &name)
            .map_err(err)?
            .get_password()
            .map_err(|_| format!("Set your {name} API key"))?
    };
    Ok(Some(crate::providers::Api {
        base,
        engine: crate::models::Engine {
            location: if name == "ollama" {
                crate::models::Location::OnDevice
            } else {
                crate::models::Location::Remote
            },
            model,
            name,
        },
        token,
    }))
}
pub fn expand(c: &Connection, s: &str) -> Res<String> {
    for (k, v) in rows(c, "snippets")? {
        if k.to_lowercase() == s.trim_end_matches(['.', '!', '?']).trim().to_lowercase() {
            let mut v = v.replace(
                "{{date}}",
                &chrono::Local::now().format("%Y-%m-%d").to_string(),
            );
            if v.contains("{{clipboard}}") {
                v = v.replace(
                    "{{clipboard}}",
                    &arboard::Clipboard::new()
                        .map_err(err)?
                        .get_text()
                        .map_err(err)?,
                )
            }
            return Ok(v);
        }
    }
    Ok(s.into())
}
#[test]
fn rejects_unexpected_writes() {
    assert!(validate("credentials", "groq", Some("key")).is_ok());
    assert!(validate("credentials", "windows-login", Some("key")).is_err());
    assert!(validate("settings", "retention", Some("on")).is_ok());
    assert!(validate("settings", "retention", Some("maybe")).is_err());
    assert!(validate("settings", "anything", None).is_err());
    assert!(validate("settings", "endpoint", Some("http://example.com/v1")).is_err());
    assert!(validate("settings", "endpoint", Some("https://me:pw@example.com/v1")).is_err());
    assert!(validate("privacy_rules", "bank", Some("allow")).is_err());
    assert!(validate("privacy_rules", "bank", None).is_ok());
    assert!(validate("history", "x", Some("y")).is_err());
    assert!(validate("snippets", "x", Some(&"a".repeat(20000))).is_err());
}
#[test]
fn saved_key_does_not_follow_a_new_host() {
    assert!(!moves_key("", "https://a.example/v1"));
    assert!(!moves_key("https://a.example/v1", "https://a.example/v2"));
    assert!(moves_key("https://a.example/v1", "https://b.example/v1"));
    assert!(moves_key("https://a.example/v1", ""));
}
#[test]
fn erased_history_leaves_no_text_on_disk() {
    let file = std::env::temp_dir().join(format!("riko-erase-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let c = Connection::open(&file).unwrap();
    c.pragma_update(None, "secure_delete", true).unwrap();
    init(&c).unwrap();
    c.execute_batch("INSERT INTO history VALUES('zanzibarsecret','app','today',1,'local')")
        .unwrap();
    let found = || {
        std::fs::read(&file)
            .unwrap()
            .windows(14)
            .any(|w| w == b"zanzibarsecret")
    };
    assert!(found());
    erase(&c, "history").unwrap();
    assert!(!found());
    assert!(erase(&c, "settings").is_err());
    drop(c);
    let _ = std::fs::remove_file(&file);
}
#[test]
fn integration() {
    let c = Connection::open_in_memory().unwrap();
    init(&c).unwrap();
    c.execute_batch("UPDATE settings SET v='groq' WHERE k IN ('stt','cleanup');INSERT INTO snippets VALUES('my email','me@example.com');INSERT INTO aliases VALUES('my e mail','my email');INSERT INTO history VALUES('hello world','app','today',1,'local');").unwrap();
    for w in ["foo.env", "Bank window", "Incognito"] {
        let p = policy(&c, w).unwrap();
        assert!(route(&c, &p, "stt").unwrap().is_none());
        assert!(route(&c, &p, "cleanup").unwrap().is_none());
    }
    assert!(route(&c, &policy(&c, "Bitwarden").unwrap(), "stt").is_err());
    assert_eq!(
        expand(
            &c,
            &crate::llm::edit::clean("My E mail.", &rows(&c, "aliases").unwrap())
        )
        .unwrap(),
        "me@example.com"
    );
    assert_eq!(
        c.query_row(
            "SELECT count(*) FROM history WHERE history MATCH 'hello'",
            [],
            |r| r.get::<_, i32>(0)
        )
        .unwrap(),
        1
    );
}
