use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::{
    settings::Settings,
    ui::{self, Command, Controller, Data, Outcome},
    vault::{self, Draft, RateLimiter, Store, Unlocked},
};

pub const EXTENSION_ORIGIN: &str = "chrome-extension://kchkjbbgodbnlmgfjjcbbjeofnihgkhj/";
const REQUEST_LIMIT: usize = 32 * 1024;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Fill {
        origin: String,
        #[serde(default)]
        username_only: bool,
    },
    Add {
        entry: Draft,
    },
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Reply<'a> {
    Fill {
        username: &'a str,
        password: &'a str,
    },
    Username {
        username: &'a str,
    },
    Saved,
    NoMatch,
    Cancelled,
    Error {
        message: &'static str,
    },
}

impl Request {
    fn origin(&self) -> &str {
        match self {
            Self::Fill { origin, .. } => origin,
            Self::Add { entry } => &entry.origin,
        }
    }
}

pub fn run() -> ui::WindowResult {
    let setup = (|| {
        let request = read_frame(io::stdin().lock())?;
        let store = Store::windows()?;
        if !store.exists()? {
            return Err("Спочатку відкрий Aegis на ПК і створи сховище.");
        }
        let settings = Settings::load(store.folder());
        Ok(Dialog {
            store,
            request,
            session: None,
            deadline: Instant::now() + Duration::from_secs(settings.idle_seconds),
            limiter: RateLimiter::default(),
        })
    })();
    let dialog = match setup {
        Ok(dialog) => dialog,
        Err(message) => {
            send_reply(&Reply::Error { message });
            return Ok(());
        }
    };
    let result = ui::run(
        "Aegis · запит із браузера",
        [535.0, 545.0],
        [420.0, 450.0],
        dialog,
    );
    if result.is_err() {
        send_reply(&Reply::Error {
            message: "Не вдалося відкрити вікно Aegis. Перевір WebView2 Runtime.",
        });
    }
    result
}

fn read_frame(mut stream: impl Read) -> Result<Request, &'static str> {
    let invalid = "Непідтримуваний запит від браузера.";
    let mut size = [0u8; 4];
    stream.read_exact(&mut size).map_err(|_| invalid)?;
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > REQUEST_LIMIT {
        return Err(invalid);
    }
    let mut bytes = Zeroizing::new(vec![0; size]);
    stream.read_exact(&mut bytes).map_err(|_| invalid)?;
    let request: Request = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    if vault::site_origin(request.origin())?.as_str() != request.origin() {
        return Err(invalid);
    }
    Ok(request)
}

fn send_reply(reply: &Reply<'_>) {
    if let Ok(bytes) = serde_json::to_vec(reply) {
        let bytes = Zeroizing::new(bytes);
        let mut stream = io::stdout().lock();
        let _ = stream
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .and_then(|()| stream.write_all(&bytes))
            .and_then(|()| stream.flush());
    }
}

struct Dialog {
    store: Store,
    request: Request,
    session: Option<Unlocked>,
    deadline: Instant,
    limiter: RateLimiter,
}

impl Dialog {
    fn state(&self) -> Value {
        match &self.request {
            Request::Add { entry } => json!({
                "mode": "add", "origin": entry.origin, "title": entry.title, "username": entry.username,
            }),
            Request::Fill {
                origin,
                username_only,
            } => json!({ "mode": "fill", "origin": origin, "username_only": username_only }),
        }
    }

    fn unlock(&mut self, password: String) -> Data {
        self.limiter.check()?;
        let password = Zeroizing::new(password);
        let session = match self.store.unlock(&password) {
            Ok(session) => {
                self.limiter.reset();
                session
            }
            Err(error) => {
                self.limiter.record_failure();
                return Err(error);
            }
        };
        let entries = match &self.request {
            Request::Fill {
                origin,
                username_only,
            } => {
                let mut records = ui::metadata(&session.entries, Some(origin));
                if *username_only {
                    if let Value::Array(records) = &mut records {
                        records.retain(|record| {
                            record["username"]
                                .as_str()
                                .is_some_and(|username| !username.is_empty())
                        });
                    }
                }
                records
            }
            Request::Add { .. } => Value::Null,
        };
        self.session = Some(session);
        Ok(entries)
    }

    fn save(&mut self, title: String) -> Result<(), &'static str> {
        let session = self.session.as_mut().ok_or("Спочатку розблокуй сховище.")?;
        let Request::Add { entry } = &self.request else {
            return Err("Ця дія недоступна.");
        };
        let mut draft = entry.clone();
        draft.title = title;
        self.store.save(session, None, draft)?;
        Ok(())
    }

    fn select(&mut self, id: &str) -> Result<Reply<'_>, &'static str> {
        let session = self.session.as_mut().ok_or("Спочатку розблокуй сховище.")?;
        let Request::Fill {
            origin,
            username_only,
        } = &self.request
        else {
            return Err("Ця дія недоступна.");
        };
        let original = session
            .entries
            .iter()
            .find(|entry| entry.id == id && entry.draft.origin == *origin)
            .ok_or("Для цієї адреси запис недоступний.")?
            .clone();
        self.store.refresh(session)?;
        let selected = session
            .entries
            .iter()
            .find(|entry| {
                entry.id == original.id
                    && entry.draft.origin == original.draft.origin
                    && entry.draft.username == original.draft.username
                    && entry.draft.password == original.draft.password
            })
            .ok_or("Запис змінився. Відкрий Aegis у браузері ще раз.")?;
        if *username_only {
            if selected.draft.username.is_empty() {
                return Err("У цьому записі немає логіна.");
            }
            return Ok(Reply::Username {
                username: &selected.draft.username,
            });
        }
        Ok(Reply::Fill {
            username: &selected.draft.username,
            password: &selected.draft.password,
        })
    }
}

impl Controller for Dialog {
    fn handle(&mut self, command: Command) -> Outcome {
        let data = match command {
            Command::State => Ok(self.state()),
            Command::Unlock { password } => match self.unlock(password) {
                Ok(Value::Array(records)) if records.is_empty() => {
                    send_reply(&Reply::NoMatch);
                    return Outcome::close();
                }
                result => result,
            },
            Command::ConfirmAdd { title } => match self.save(title) {
                Ok(()) => {
                    send_reply(&Reply::Saved);
                    return Outcome::close();
                }
                Err(error) => Err(error),
            },
            Command::ConfirmFill { id } => match self.select(&id) {
                Ok(reply) => {
                    send_reply(&reply);
                    return Outcome::close();
                }
                Err(error) => Err(error),
            },
            Command::Cancel => {
                send_reply(&Reply::Cancelled);
                return Outcome::close();
            }
            _ => Err("Ця дія недоступна."),
        };
        Outcome::open(data)
    }

    fn deadline(&self) -> Option<Instant> {
        Some(self.deadline)
    }

    fn expire(&mut self) -> bool {
        send_reply(&Reply::Cancelled);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_protocol_checks_length_and_exact_origin() {
        fn framed(json: &[u8]) -> Vec<u8> {
            [&(json.len() as u32).to_le_bytes()[..], json].concat()
        }
        let good = framed(br#"{"action":"fill","origin":"https://example.test"}"#);
        assert!(matches!(read_frame(&good[..]), Ok(Request::Fill { .. })));
        let bad = framed(br#"{"action":"fill","origin":"https://example.test/somewhere"}"#);
        assert!(read_frame(&bad[..]).is_err());
        assert!(read_frame(&((REQUEST_LIMIT + 1) as u32).to_le_bytes()[..]).is_err());
    }

    #[test]
    fn browser_saves_edited_title_and_fills_only_matching_origin() {
        let folder = tempfile::tempdir().unwrap();
        let store = || Store::in_folder(folder.path().to_path_buf());
        let password = "fictional master password";
        store().create(password).unwrap();
        let mut add = Dialog {
            store: store(),
            request: Request::Add {
                entry: Draft {
                    title: "old title".into(),
                    origin: "https://example.test".into(),
                    username: "fictional user".into(),
                    password: "fictional entry password".into(),
                    notes: String::new(),
                    favorite: false,
                },
            },
            session: None,
            deadline: Instant::now() + ui::IDLE,
            limiter: RateLimiter::default(),
        };
        add.unlock(password.into()).unwrap();
        assert!(add.save(" ".into()).is_err());
        add.save("My edited title".into()).unwrap();
        let mut fill = Dialog {
            store: store(),
            request: Request::Fill {
                origin: "https://example.test".into(),
                username_only: false,
            },
            session: None,
            deadline: Instant::now() + ui::IDLE,
            limiter: RateLimiter::default(),
        };
        let entries = fill.unlock(password.into()).unwrap();
        assert_eq!(entries[0]["title"], "My edited title");
        let id = entries[0]["id"].as_str().unwrap();
        assert!(matches!(
            fill.select(id),
            Ok(Reply::Fill {
                username: "fictional user",
                password: "fictional entry password",
            })
        ));
        fill.request = Request::Fill {
            origin: "https://example.test".into(),
            username_only: true,
        };
        let username = fill.select(id).unwrap();
        assert_eq!(
            serde_json::to_value(username).unwrap(),
            json!({
                "status": "username", "username": "fictional user",
            })
        );
        fill.request = Request::Fill {
            origin: "https://other.test".into(),
            username_only: true,
        };
        assert!(fill.select(id).is_err());
    }
}
