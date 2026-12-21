use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

use arboard::SetExtWindows;
use serde::Deserialize;
use serde_json::{Value, json};
use tao::{
    dpi::{LogicalSize, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Icon, WindowBuilder},
};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
use wry::{WebViewBuilder, WebViewBuilderExtWindows, http};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    settings::Settings,
    updater::{self, UpdateInfo},
    vault::{Draft, Entry, RateLimiter, Store, Unlocked},
};

pub type WindowResult = Result<(), Box<dyn std::error::Error>>;
pub type Data = Result<Value, &'static str>;
pub const IDLE: Duration = Duration::from_secs(300);
const URL: &str = "https://aegis.localhost/";
const IPC_LIMIT: usize = 128 * 1024;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    request_id: u32,
    command: Command,
}

enum UiEvent {
    Request(Message),
    Invalid(u32),
}

fn decode_message(body: &str) -> Option<UiEvent> {
    #[derive(Deserialize)]
    struct RequestId {
        request_id: u32,
    }
    match serde_json::from_str::<Message>(body) {
        Ok(message) => Some(UiEvent::Request(message)),
        Err(_) => serde_json::from_str::<RequestId>(body)
            .ok()
            .map(|message| UiEvent::Invalid(message.request_id)),
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    State,
    Unlock {
        password: String,
    },
    Create {
        password: String,
        confirmation: String,
    },
    List,
    Open {
        id: String,
    },
    OpenSite,
    ImportBrowserCsv,
    NewEntry,
    Save {
        entry: Draft,
    },
    Delete,
    SetFavorite {
        id: String,
        favorite: bool,
    },
    Generate {
        options: crate::generator::Options,
    },
    Copy {
        text: String,
    },
    Lock,
    Touch,
    GetSettings,
    SaveSettings {
        idle_seconds: u64,
        clipboard_seconds: u64,
    },
    CheckUpdate,
    InstallUpdate,
    UpgradeVault {
        password: String,
    },
    ConfirmAdd {
        title: String,
    },
    ConfirmFill {
        id: String,
    },
    Cancel,
}

pub struct Outcome {
    data: Data,
    close: bool,
}

impl Outcome {
    pub fn open(data: Data) -> Self {
        Self { data, close: false }
    }

    pub fn close() -> Self {
        Self {
            data: Ok(Value::Null),
            close: true,
        }
    }
}

pub trait Controller: 'static {
    fn handle(&mut self, command: Command) -> Outcome;
    fn deadline(&self) -> Option<Instant>;
    fn expire(&mut self) -> bool;
}

fn response_asset(url: &http::Uri, method: &http::Method) -> http::Response<Vec<u8>> {
    let asset: Option<(&str, &[u8])> = match url.path() {
        "/" => Some(("text/html", include_bytes!("../frontend/index.html"))),
        "/screen.css" => Some(("text/css", include_bytes!("../frontend/screen.css"))),
        "/app.js" => Some(("text/javascript", include_bytes!("../frontend/app.js"))),
        "/brand.png" => Some(("image/png", include_bytes!("../frontend/brand.png"))),
        _ => None,
    };
    let origin_matches = url.host() == Some("localhost")
        && url.scheme_str() == Some("aegis")
        && url.port().is_none()
        && url.query().is_none();
    let (status, mime, bytes) = match asset {
        Some((mime, bytes)) if origin_matches && method == http::Method::GET => (200, mime, bytes),
        _ => (404, "text/plain", &[][..]),
    };
    http::Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", CSP)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(bytes.to_vec())
        .expect("valid static asset response")
}

pub fn run(
    title: &str,
    size: [f64; 2],
    minimum: [f64; 2],
    mut controller: impl Controller,
) -> WindowResult {
    let event_loop = EventLoopBuilder::<UiEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(title)
        .with_window_icon(Icon::from_resource(101, Some(PhysicalSize::new(32, 32))).ok())
        .with_taskbar_icon(Icon::from_resource(101, Some(PhysicalSize::new(48, 48))).ok())
        .with_inner_size(LogicalSize::new(size[0], size[1]))
        .with_min_inner_size(LogicalSize::new(minimum[0], minimum[1]))
        .build(&event_loop)?;
    let webview = WebViewBuilder::new()
        .with_https_scheme(true)
        .with_incognito(true)
        .with_devtools(false)
        .with_custom_protocol("aegis".into(), |_, request| {
            response_asset(request.uri(), request.method()).map(Into::into)
        })
        .with_navigation_handler(|url| url == URL)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |request| {
            let uri = request.uri().to_string();
            let body = Zeroizing::new(request.into_body());
            if uri == URL && body.len() <= IPC_LIMIT {
                if let Some(message) = decode_message(&body) {
                    let _ = proxy.send_event(message);
                }
            }
        })
        .with_url("aegis://localhost/")
        .build(&window)?;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Some(deadline) = controller.deadline() {
            if Instant::now() >= deadline {
                if controller.expire() {
                    *flow = ControlFlow::Exit;
                    return;
                }
                let _ = webview.evaluate_script("window.aegisLocked()");
            }
        }
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                controller.expire();
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(message) => {
                let (request_id, result) = match message {
                    UiEvent::Request(Message {
                        request_id,
                        command,
                    }) => (request_id, controller.handle(command)),
                    UiEvent::Invalid(request_id) => (
                        request_id,
                        Outcome::open(Err("Aegis отримав некоректну команду.")),
                    ),
                };
                if result.close {
                    *flow = ControlFlow::Exit;
                    return;
                }
                if request_id != 0 {
                    let response = match result.data {
                        Ok(value) => json!({ "request_id": request_id, "value": value }),
                        Err(error) => json!({ "request_id": request_id, "error": error }),
                    };
                    let response = Zeroizing::new(response.to_string());
                    let mut script =
                        Zeroizing::new(format!("window.aegisReply({})", response.as_str()));
                    let _ = webview.evaluate_script(&script);
                    script.zeroize();
                }
            }
            _ => {}
        }
        if let Some(deadline) = controller.deadline() {
            *flow = ControlFlow::WaitUntil(deadline);
        }
    })
}

pub fn desktop(store: Result<Store, &'static str>) -> WindowResult {
    let settings = store
        .as_ref()
        .map(|s| Settings::load(s.folder()))
        .unwrap_or_default();
    run(
        "Aegis",
        [1100.0, 670.0],
        [740.0, 525.0],
        Desktop {
            store,
            session: None,
            original: None,
            deadline: None,
            limiter: RateLimiter::default(),
            copy_seq: Arc::new(AtomicU64::new(0)),
            last_copied: None,
            settings,
            pending_update: None,
        },
    )
}

struct Desktop {
    store: Result<Store, &'static str>,
    session: Option<Unlocked>,
    original: Option<Entry>,
    deadline: Option<Instant>,
    limiter: RateLimiter,
    copy_seq: Arc<AtomicU64>,
    last_copied: Option<Zeroizing<String>>,
    settings: Settings,
    pending_update: Option<UpdateInfo>,
}

impl Desktop {
    fn idle_duration(&self) -> Duration {
        Duration::from_secs(self.settings.idle_seconds)
    }

    fn call(&mut self, command: Command) -> Outcome {
        match self.call_data(command) {
            Ok(Some(value)) => Outcome::open(Ok(value)),
            Ok(None) => Outcome::close(),
            Err(error) => Outcome::open(Err(error)),
        }
    }

    fn call_data(&mut self, command: Command) -> Result<Option<Value>, &'static str> {
        let store = self.store.as_ref().map_err(|&error| error)?;
        match command {
            Command::State => return Ok(Some(json!({"mode": "desktop", "exists": store.exists()?}))),
            Command::Lock => {
                self.expire();
                return Ok(Some(Value::Null));
            }
            Command::Unlock { password } => {
                self.limiter.check()?;
                let password = Zeroizing::new(password);
                match store.unlock(&password) {
                    Ok(session) => {
                        self.limiter.reset();
                        self.session = Some(session);
                    }
                    Err(error) => {
                        self.limiter.record_failure();
                        return Err(error);
                    }
                }
            }
            Command::Create {
                password,
                confirmation,
            } => {
                let password = Zeroizing::new(password);
                let confirmation = Zeroizing::new(confirmation);
                if *password != *confirmation {
                    return Err("Введені майстер-паролі різняться.");
                }
                self.session = Some(store.create(&password)?);
            }
            command => {
                let idle = self.idle_duration();
                let session = self.session.as_mut().ok_or("Спочатку розблокуй сховище.")?;
                if !matches!(command, Command::List) {
                    self.deadline = Some(Instant::now() + idle);
                }
                let result: Data = match command {
                    Command::Touch => Ok(Value::Null),
                    Command::GetSettings => Ok(json!({
                        "idle_seconds": self.settings.idle_seconds,
                        "clipboard_seconds": self.settings.clipboard_seconds,
                        "version": env!("CARGO_PKG_VERSION"),
                        "portable": Store::is_portable(),
                        "vault_version": session.version,
                        "vault_path": store.folder().join("vault.aegis").to_string_lossy(),
                    })),
                    Command::SaveSettings {
                        idle_seconds,
                        clipboard_seconds,
                    } => {
                        let mut next = Settings {
                            idle_seconds,
                            clipboard_seconds,
                        };
                        next.save(store.folder())?;
                        self.settings = next;
                        self.deadline = Some(Instant::now() + self.idle_duration());
                        Ok(json!({
                            "idle_seconds": self.settings.idle_seconds,
                            "clipboard_seconds": self.settings.clipboard_seconds,
                        }))
                    }
                    Command::CheckUpdate => {
                        let info = updater::check_update(Store::is_portable())?;
                        let value = serde_json::to_value(&info)
                            .map_err(|_| "Не вдалося обробити дані оновлення.")?;
                        self.pending_update = Some(info);
                        Ok(value)
                    }
                    Command::InstallUpdate => {
                        let info = self
                            .pending_update
                            .as_ref()
                            .ok_or("Спочатку перевір наявність оновлень.")?;
                        updater::install_update(Store::is_portable(), info)?;
                        self.expire();
                        return Ok(None);
                    }
                    Command::UpgradeVault { password } => {
                        let password = Zeroizing::new(password);
                        store.upgrade_v2(session, &password)?;
                        Ok(json!({ "vault_version": session.version }))
                    }
                    Command::List => {
                        store.refresh(session)?;
                        Ok(metadata(&session.entries, None))
                    }
                    Command::Open { id } => {
                        store.refresh(session)?;
                        self.original = Some(
                            session
                                .entries
                                .iter()
                                .find(|entry| entry.id == id)
                                .ok_or("Запис більше не доступний.")?
                                .clone(),
                        );
                        entry_value(self.original.as_ref().expect("just selected"))
                    }
                    Command::OpenSite => {
                        let entry = self
                            .original
                            .as_ref()
                            .ok_or("Спочатку обери збережений запис.")?;
                        if entry.draft.origin.is_empty() {
                            return Err("Для цього запису не вказано адресу сайту.");
                        }
                        let origin = crate::vault::site_origin(&entry.draft.origin)?;
                        let url = origin.encode_utf16().chain([0]).collect::<Vec<_>>();
                        let verb = "open".encode_utf16().chain([0]).collect::<Vec<_>>();
                        let result = unsafe {
                            ShellExecuteW(
                                std::ptr::null_mut(),
                                verb.as_ptr(),
                                url.as_ptr(),
                                std::ptr::null(),
                                std::ptr::null(),
                                SW_SHOWNORMAL,
                            )
                        };
                        if result as isize <= 32 {
                            return Err("Windows не вдалося відкрити сайт у браузері.");
                        }
                        Ok(Value::Null)
                    }
                    Command::NewEntry => {
                        self.original = None;
                        Ok(Value::Null)
                    }
                    Command::ImportBrowserCsv => {
                        let Some(path) = crate::import::choose_csv()? else {
                            return Ok(Some(Value::Null));
                        };
                        if self
                            .deadline
                            .is_some_and(|deadline| Instant::now() >= deadline)
                        {
                            return Err("Сховище заблоковано. Розблокуй його та повтори імпорт.");
                        }
                        let (drafts, malformed) = crate::import::read_csv(&path)?;
                        let (added, duplicates, invalid) = store.import_batch(session, drafts)?;
                        self.deadline = Some(Instant::now() + idle);
                        Ok(
                            json!({ "added": added, "duplicates": duplicates, "skipped": invalid + malformed,
                            "entries": metadata(&session.entries, None) }),
                        )
                    }
                    Command::Save { entry } => {
                        let id = store.save(session, self.original.as_ref(), entry)?;
                        self.original =
                            session.entries.iter().find(|entry| entry.id == id).cloned();
                        Ok(json!(id))
                    }
                    Command::Delete => {
                        let entry = self.original.as_ref().ok_or("Обери запис для видалення.")?;
                        store.delete(session, entry)?;
                        self.original = None;
                        Ok(Value::Null)
                    }
                    Command::SetFavorite { id, favorite } => {
                        store.set_favorite(session, &id, favorite)?;
                        if let Some(original) =
                            self.original.as_mut().filter(|entry| entry.id == id)
                        {
                            original.draft.favorite = favorite;
                        }
                        Ok(metadata(&session.entries, None))
                    }
                    Command::Generate { options } => {
                        let (password, example) = options.generate()?;
                        let password = Zeroizing::new(password);
                        Ok(json!({ "password": &*password, "example": example }))
                    }
                    Command::Copy { text } => {
                        let text = Zeroizing::new(text);
                        let mut clipboard =
                            arboard::Clipboard::new().map_err(|_| "Буфер обміну недоступний.")?;
                        clipboard
                            .set()
                            .exclude_from_history()
                            .text(text.as_str())
                            .map_err(|_| "Не вдалося скопіювати значення.")?;
                        self.last_copied = Some(text.clone());
                        let seq = self.copy_seq.fetch_add(1, Ordering::Relaxed) + 1;
                        let counter = Arc::clone(&self.copy_seq);
                        let clear_delay = Duration::from_secs(self.settings.clipboard_seconds);
                        std::thread::spawn(move || {
                            std::thread::sleep(clear_delay);
                            if counter.load(Ordering::Relaxed) != seq {
                                return;
                            }
                            clear_clipboard_if_matches(text.as_str());
                        });
                        Ok(Value::Null)
                    }
                    _ => Err("Ця дія недоступна."),
                };
                return result.map(Some);
            }
        }
        self.original = None;
        self.deadline = Some(Instant::now() + self.idle_duration());
        Ok(Some(metadata(
            &self.session.as_ref().expect("just unlocked").entries,
            None,
        )))
    }
}

impl Controller for Desktop {
    fn handle(&mut self, command: Command) -> Outcome {
        self.call(command)
    }

    fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    fn expire(&mut self) -> bool {
        self.deadline = None;
        self.session = None;
        self.original = None;
        if let Some(secret) = self.last_copied.take() {
            clear_clipboard_if_matches(secret.as_str());
        }
        false
    }
}

fn clear_clipboard_if_matches(secret: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(current) = cb.get_text().map(Zeroizing::new) {
            if current.as_str() == secret {
                let _ = cb.clear();
            }
        }
    }
}

pub fn metadata(entries: &[Entry], origin: Option<&str>) -> Value {
    Value::Array(entries.iter()
        .filter(|entry| origin.is_none_or(|origin| entry.draft.origin == origin))
        .map(|entry| json!({
            "id": entry.id, "title": entry.draft.title,
            "username": entry.draft.username, "origin": entry.draft.origin, "favorite": entry.draft.favorite,
        }))
        .collect())
}

fn entry_value(entry: &Entry) -> Data {
    serde_json::to_value(entry).map_err(|_| "Не вдалося відкрити запис.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_accepts_its_assets_and_commands() {
        for path in ["/", "/screen.css", "/app.js", "/brand.png"] {
            let uri = format!("aegis://localhost{path}").parse().unwrap();
            assert_eq!(response_asset(&uri, &http::Method::GET).status(), 200);
            assert_eq!(response_asset(&uri, &http::Method::POST).status(), 404);
        }
        let external = "https://example.test/app.js".parse().unwrap();
        assert_eq!(response_asset(&external, &http::Method::GET).status(), 404);
        let add = decode_message(
            r#"{"request_id":1,"command":{"action":"confirm_add","title":"Custom"}}"#,
        );
        assert!(
            matches!(add, Some(UiEvent::Request(Message { request_id: 1, command: Command::ConfirmAdd { title } })) if title == "Custom")
        );
        for (action, request_id) in [("open", 7), ("confirm_fill", 8)] {
            let wire = json!({"request_id": request_id, "command": {"action": action, "id": "existing-record"}});
            let Some(UiEvent::Request(message)) = decode_message(&wire.to_string()) else {
                panic!("record command rejected");
            };
            assert_eq!(message.request_id, request_id);
            assert!(
                matches!(message.command, Command::Open { id } | Command::ConfirmFill { id } if id == "existing-record")
            );
        }
        assert!(matches!(
            decode_message(r#"{"request_id":9,"command":{"action":"open"}}"#),
            Some(UiEvent::Invalid(9))
        ));
    }
}
