use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use fs2::FileExt;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use url::{Host, Url};
use zeroize::{ZeroizeOnDrop, Zeroizing};

type Result<T> = std::result::Result<T, &'static str>;
const MAGIC_PREFIX: &[u8; 7] = b"AEGIS\0\0";
const CURRENT_VERSION: u8 = 2;
const HEADER: usize = MAGIC_PREFIX.len() + 1 + 16 + 24;
const LIMIT: usize = 8 * 1024 * 1024;
const IO_ERROR: &str = "Не вдалося прочитати або записати сховище.";
const INVALID_FILE: &str = "Файл сховища пошкоджений або має невідомий формат.";
const CANNOT_UNLOCK: &str = "Неправильний майстер-пароль або пошкоджений файл сховища.";

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, ZeroizeOnDrop)]
pub struct Draft {
    pub title: String,
    pub username: String,
    pub password: String,
    pub origin: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub favorite: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub draft: Draft,
}

impl Entry {
    fn new(draft: Draft) -> Result<Self> {
        let id = random_bytes::<16>()?
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(Self { id, draft })
    }
}

pub struct Store {
    folder: PathBuf,
}

pub struct Unlocked {
    pub version: u8,
    salt: [u8; 16],
    nonce: [u8; 24],
    tag: [u8; 16],
    file_len: u64,
    key: Zeroizing<[u8; 32]>,
    pub entries: Vec<Entry>,
}

#[derive(Default)]
pub struct RateLimiter {
    failures: u32,
    blocked_until: Option<std::time::Instant>,
}

impl RateLimiter {
    pub fn check(&self) -> Result<()> {
        if let Some(until) = self.blocked_until {
            if std::time::Instant::now() < until {
                return Err("Забагато невдалих спроб. Зачекай кілька секунд і спробуй ще раз.");
            }
        }
        Ok(())
    }

    pub fn record_failure(&mut self) {
        self.failures = self.failures.saturating_add(1);
        let delay_secs = match self.failures {
            0 | 1 => 0,
            2 => 1,
            3 => 2,
            4 => 5,
            _ => 15,
        };
        self.blocked_until = if delay_secs > 0 {
            Some(std::time::Instant::now() + std::time::Duration::from_secs(delay_secs))
        } else {
            None
        };
    }

    pub fn reset(&mut self) {
        self.failures = 0;
        self.blocked_until = None;
    }
}

pub fn site_origin(input: &str) -> Result<String> {
    let url = Url::parse(input.trim()).map_err(|_| "Введи повну адресу сайту.")?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("В адресі сайту мають бути лише дані самого сайту.");
    }
    let loopback = match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    };
    if url.scheme() == "https" || (url.scheme() == "http" && loopback) {
        Ok(url.origin().ascii_serialization())
    } else {
        Err("Потрібна адреса HTTPS. HTTP доступний для локальних сайтів.")
    }
}

impl Draft {
    fn validate(&mut self) -> Result<()> {
        self.title = self.title.trim().to_owned();
        if self.title.is_empty() || self.password.is_empty() {
            return Err("Вкажи назву й пароль.");
        }
        if self.title.chars().count() > 512
            || self.username.chars().count() > 2048
            || self.password.chars().count() > 4096
            || self.origin.chars().count() > 2048
            || self.notes.chars().count() > 8192
        {
            return Err("Один із полів перевищує допустимий розмір.");
        }
        if self.origin.trim().is_empty() {
            self.origin.clear();
        } else {
            self.origin = site_origin(&self.origin)?;
        }
        Ok(())
    }
}

impl Store {
    #[cfg(test)]
    pub fn in_folder(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    pub fn is_portable() -> bool {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join(".portable").is_file()))
            .unwrap_or(false)
    }

    pub fn windows() -> Result<Self> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join(".portable").is_file() {
                    return Ok(Self {
                        folder: dir.join("data"),
                    });
                }
            }
        }
        let path = std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .ok_or("Windows не надав шлях до даних користувача.")?;
        Ok(Self {
            folder: PathBuf::from(path).join("Aegis"),
        })
    }

    pub fn exists(&self) -> Result<bool> {
        self.folder
            .join("vault.aegis")
            .try_exists()
            .map_err(|_| IO_ERROR)
    }

    fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.folder).map_err(|_| IO_ERROR)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.folder.join("vault.lock"))
            .map_err(|_| IO_ERROR)?;
        file.lock_exclusive().map_err(|_| IO_ERROR)?;
        Ok(file)
    }

    fn read(&self) -> Result<Vec<u8>> {
        let file = File::open(self.folder.join("vault.aegis")).map_err(|_| IO_ERROR)?;
        let mut bytes = Vec::new();
        file.take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| IO_ERROR)?;
        parse_header(&bytes)?;
        Ok(bytes)
    }

    fn read_stamp(&self) -> Result<(u8, [u8; 16], [u8; 24], [u8; 16], u64)> {
        let mut file = File::open(self.folder.join("vault.aegis")).map_err(|_| IO_ERROR)?;
        let len = file.metadata().map_err(|_| IO_ERROR)?.len();
        if len < (HEADER + 16) as u64 || len > LIMIT as u64 {
            return Err(INVALID_FILE);
        }
        let mut header = [0u8; HEADER];
        file.read_exact(&mut header).map_err(|_| INVALID_FILE)?;
        if !header.starts_with(MAGIC_PREFIX) {
            return Err(INVALID_FILE);
        }
        let version = header[MAGIC_PREFIX.len()];
        if version == 0 {
            return Err(INVALID_FILE);
        }
        if version > CURRENT_VERSION {
            return Err("Це сховище створене новішою версією Aegis.");
        }
        let salt_start = MAGIC_PREFIX.len() + 1;
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&header[salt_start..salt_start + 16]);
        let mut nonce = [0u8; 24];
        nonce.copy_from_slice(&header[HEADER - 24..HEADER]);
        file.seek(SeekFrom::End(-16)).map_err(|_| IO_ERROR)?;
        let mut tag = [0u8; 16];
        file.read_exact(&mut tag).map_err(|_| IO_ERROR)?;
        Ok((version, salt, nonce, tag, len))
    }

    pub fn create(&self, password: &str) -> Result<Unlocked> {
        validate_master_password(password)?;
        if self.exists()? {
            return Err("Сховище вже існує. Скористайся розблокуванням.");
        }
        let salt = random_bytes()?;
        let mut session = Unlocked {
            version: CURRENT_VERSION,
            salt,
            nonce: [0; 24],
            tag: [0; 16],
            file_len: 0,
            key: derive_key(password, &salt, CURRENT_VERSION)?,
            entries: Vec::new(),
        };
        let _guard = self.lock()?;
        if self.exists()? {
            return Err("Сховище вже існує. Скористайся розблокуванням.");
        }
        (session.nonce, session.tag, session.file_len) =
            self.write(&session, &session.entries, false)?;
        Ok(session)
    }

    pub fn unlock(&self, password: &str) -> Result<Unlocked> {
        if password.len() > 1024 {
            return Err(CANNOT_UNLOCK);
        }
        let bytes = self.read()?;
        let (version, salt, nonce) = parse_header(&bytes)?;
        let mut tag = [0u8; 16];
        tag.copy_from_slice(&bytes[bytes.len() - 16..]);
        let key = derive_key(password, &salt, version)?;
        let mut session = Unlocked {
            version,
            salt,
            nonce,
            tag,
            file_len: bytes.len() as u64,
            key,
            entries: Vec::new(),
        };
        session.entries = session.decrypt(&bytes)?;
        Ok(session)
    }

    pub fn refresh(&self, session: &mut Unlocked) -> Result<()> {
        let (version, salt, nonce, tag, file_len) = self.read_stamp()?;
        if version == session.version
            && salt == session.salt
            && nonce == session.nonce
            && tag == session.tag
            && file_len == session.file_len
        {
            return Ok(());
        }
        let bytes = self.read()?;
        let (_, _, full_nonce) = parse_header(&bytes)?;
        let mut full_tag = [0u8; 16];
        full_tag.copy_from_slice(&bytes[bytes.len() - 16..]);
        session.entries = session.decrypt(&bytes)?;
        session.nonce = full_nonce;
        session.tag = full_tag;
        session.file_len = bytes.len() as u64;
        Ok(())
    }

    pub fn save(
        &self,
        session: &mut Unlocked,
        original: Option<&Entry>,
        mut draft: Draft,
    ) -> Result<String> {
        draft.validate()?;
        let _guard = self.lock()?;
        let mut entries = session.decrypt(&self.read()?)?;
        let id = match original {
            Some(original) => {
                let item = unchanged(&mut entries, original)?;
                item.draft = draft;
                item.id.clone()
            }
            None => {
                let entry = Entry::new(draft)?;
                let id = entry.id.clone();
                entries.push(entry);
                id
            }
        };
        (session.nonce, session.tag, session.file_len) =
            self.write(session, &entries, false)?;
        session.entries = entries;
        Ok(id)
    }

    pub fn import_batch(
        &self,
        session: &mut Unlocked,
        mut drafts: Vec<Draft>,
    ) -> Result<(usize, usize, usize)> {
        let mut invalid = 0;
        drafts.retain_mut(|draft| {
            let valid = draft.validate().is_ok();
            if !valid {
                invalid += 1;
            }
            valid
        });
        let _guard = self.lock()?;
        let mut entries = session.decrypt(&self.read()?)?;
        fn key(draft: &Draft) -> (&str, &str, &str) {
            (&draft.origin, &draft.username, &draft.password)
        }
        let mut seen: HashSet<_> = entries.iter().map(|entry| key(&entry.draft)).collect();
        let keep = drafts
            .iter()
            .map(|draft| seen.insert(key(draft)))
            .collect::<Vec<_>>();
        drop(seen);
        let added = keep.iter().filter(|&&keep| keep).count();
        let duplicates = keep.len() - added;
        if added != 0 {
            for (draft, keep) in drafts.into_iter().zip(keep) {
                if keep {
                    entries.push(Entry::new(draft)?);
                }
            }
            (session.nonce, session.tag, session.file_len) =
                self.write(session, &entries, false)?;
        }
        session.entries = entries;
        Ok((added, duplicates, invalid))
    }

    pub fn set_favorite(&self, session: &mut Unlocked, id: &str, favorite: bool) -> Result<()> {
        let _guard = self.lock()?;
        let mut entries = session.decrypt(&self.read()?)?;
        let record = entries
            .iter_mut()
            .find(|record| record.id == id)
            .ok_or("Запис більше не доступний.")?;
        if record.draft.favorite != favorite {
            record.draft.favorite = favorite;
            (session.nonce, session.tag, session.file_len) =
                self.write(session, &entries, false)?;
        }
        session.entries = entries;
        Ok(())
    }

    pub fn delete(&self, session: &mut Unlocked, original: &Entry) -> Result<()> {
        let _guard = self.lock()?;
        let mut entries = session.decrypt(&self.read()?)?;
        unchanged(&mut entries, original)?;
        entries.retain(|entry| entry.id != original.id);
        (session.nonce, session.tag, session.file_len) =
            self.write(session, &entries, false)?;
        session.entries = entries;
        Ok(())
    }

    pub fn upgrade_v2(&self, session: &mut Unlocked, password: &str) -> Result<()> {
        if session.version >= CURRENT_VERSION {
            return Err("Сховище вже використовує найновішу версію шифрування.");
        }
        self.rekey(session, password, password, true)
    }

    pub fn change_master_password(
        &self,
        session: &mut Unlocked,
        current_password: &str,
        new_password: &str,
    ) -> Result<()> {
        validate_master_password(new_password)?;
        self.rekey(session, current_password, new_password, false)
    }

    fn rekey(
        &self,
        session: &mut Unlocked,
        current_password: &str,
        new_password: &str,
        require_older_version: bool,
    ) -> Result<()> {
        if current_password.len() > 1024 || current_password.is_empty() {
            return Err(CANNOT_UNLOCK);
        }
        let _guard = self.lock()?;
        let bytes = self.read()?;
        let (version, old_salt, old_nonce) = parse_header(&bytes)?;
        if require_older_version && version >= CURRENT_VERSION {
            return Err("Сховище вже використовує найновішу версію шифрування.");
        }
        let verify_session = Unlocked {
            version,
            salt: old_salt,
            nonce: old_nonce,
            tag: [0; 16],
            file_len: 0,
            key: derive_key(current_password, &old_salt, version)?,
            entries: Vec::new(),
        };
        let entries = verify_session.decrypt(&bytes)?;
        let new_salt = random_bytes()?;
        let mut upgraded = Unlocked {
            version: CURRENT_VERSION,
            salt: new_salt,
            nonce: [0; 24],
            tag: [0; 16],
            file_len: 0,
            key: derive_key(new_password, &new_salt, CURRENT_VERSION)?,
            entries,
        };
        (upgraded.nonce, upgraded.tag, upgraded.file_len) =
            self.write(&upgraded, &upgraded.entries, true)?;
        *session = upgraded;
        Ok(())
    }

    fn write(
        &self,
        session: &Unlocked,
        entries: &[Entry],
        refresh_backup: bool,
    ) -> Result<([u8; 24], [u8; 16], u64)> {
        let nonce = random_bytes::<24>()?;
        let mut header = MAGIC_PREFIX.to_vec();
        header.push(session.version);
        header.extend_from_slice(&session.salt);
        header.extend_from_slice(&nonce);
        let data = Zeroizing::new(serde_json::to_vec(entries).map_err(|_| IO_ERROR)?);
        if header.len() + data.len() + 16 > LIMIT {
            return Err("Сховище досягло обмеження розміру.");
        }
        let ciphertext = session
            .cipher()
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &data,
                    aad: &header,
                },
            )
            .map_err(|_| IO_ERROR)?;
        let mut tag = [0u8; 16];
        tag.copy_from_slice(&ciphertext[ciphertext.len() - 16..]);
        let file_len = (header.len() + ciphertext.len()) as u64;
        let mut file = tempfile::NamedTempFile::new_in(&self.folder).map_err(|_| IO_ERROR)?;
        file.write_all(&header).map_err(|_| IO_ERROR)?;
        file.write_all(&ciphertext).map_err(|_| IO_ERROR)?;
        file.as_file().sync_all().map_err(|_| IO_ERROR)?;
        let vault_path = self.folder.join("vault.aegis");
        let backup_path = self.folder.join("vault.aegis.bak");
        if !refresh_backup && vault_path.try_exists().unwrap_or(false) {
            let _ = fs::copy(&vault_path, &backup_path);
        }
        file.persist(&vault_path).map_err(|_| IO_ERROR)?;
        if refresh_backup {
            let _ = fs::copy(&vault_path, &backup_path);
        }
        Ok((nonce, tag, file_len))
    }
}

impl Unlocked {
    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&*self.key).into())
    }

    fn decrypt(&self, bytes: &[u8]) -> Result<Vec<Entry>> {
        let (version, salt, nonce) = parse_header(bytes)?;
        if version != self.version || salt != self.salt {
            return Err("Сховище змінилось. Розблокуй його ще раз.");
        }
        let data = Zeroizing::new(
            self.cipher()
                .decrypt(
                    XNonce::from_slice(&nonce),
                    Payload {
                        msg: &bytes[HEADER..],
                        aad: &bytes[..HEADER],
                    },
                )
                .map_err(|_| CANNOT_UNLOCK)?,
        );
        serde_json::from_slice(&data).map_err(|_| INVALID_FILE)
    }
}

fn validate_master_password(password: &str) -> Result<()> {
    if password.chars().count() < 12 || password.len() > 1024 || password.trim().is_empty() {
        return Err("Майстер-пароль має містити щонайменше 12 символів і до 1024 байтів.");
    }
    Ok(())
}

fn parse_header(bytes: &[u8]) -> Result<(u8, [u8; 16], [u8; 24])> {
    if !bytes.starts_with(MAGIC_PREFIX) || bytes.len() < HEADER + 16 || bytes.len() > LIMIT {
        return Err(INVALID_FILE);
    }
    let version = bytes[MAGIC_PREFIX.len()];
    if version == 0 {
        return Err(INVALID_FILE);
    }
    if version > CURRENT_VERSION {
        return Err("Це сховище створене новішою версією Aegis.");
    }
    let salt_start = MAGIC_PREFIX.len() + 1;
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&bytes[salt_start..salt_start + 16]);
    let mut nonce = [0u8; 24];
    nonce.copy_from_slice(&bytes[HEADER - 24..HEADER]);
    Ok((version, salt, nonce))
}

fn unchanged<'a>(entries: &'a mut [Entry], original: &Entry) -> Result<&'a mut Entry> {
    entries
        .iter_mut()
        .find(|entry| *entry == original)
        .ok_or("Запис змінився. Онови список і відкрий його ще раз.")
}

fn derive_key(password: &str, salt: &[u8; 16], version: u8) -> Result<Zeroizing<[u8; 32]>> {
    let params = match version {
        1 => Params::new(65_536, 3, 1, Some(32)),
        2 => Params::new(131_072, 3, 2, Some(32)),
        _ => return Err(INVALID_FILE),
    }
    .map_err(|_| IO_ERROR)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0; 32]);
    argon
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|_| IO_ERROR)?;
    Ok(key)
}

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| "Windows не надав випадкові дані.")?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticated_vault_preserves_external_additions_and_rejects_stale_edits() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            folder: folder.path().to_owned(),
        };
        let password = "fictional master password";
        let mut desktop = store.create(password).unwrap();
        let mut browser = store.unlock(password).unwrap();
        let draft = Draft {
            title: "Example".into(),
            username: "test".into(),
            password: "fictional passphrase".into(),
            origin: "https://example.test/login".into(),
            notes: String::new(),
            favorite: false,
        };
        store.save(&mut browser, None, draft.clone()).unwrap();
        let other_id = store.save(&mut desktop, None, draft.clone()).unwrap();
        assert_eq!(desktop.entries.len(), 2);
        assert_eq!(desktop.entries[0].draft.origin, "https://example.test");
        let original = browser.entries[0].clone();
        store.delete(&mut desktop, &original).unwrap();
        store.set_favorite(&mut browser, &other_id, true).unwrap();
        assert_eq!(browser.entries.len(), 1);
        assert!(browser.entries[0].draft.favorite);
        assert_eq!(browser.entries[0].draft.title, draft.title);
        store.refresh(&mut desktop).unwrap();
        assert!(desktop.entries[0].draft.favorite);
        assert!(store.save(&mut browser, Some(&original), draft).is_err());
        assert!(store.unlock("incorrect password").is_err());

        let path = folder.path().join("vault.aegis");
        let mut encrypted = fs::read(&path).unwrap();
        assert!(!encrypted.windows(8).any(|bytes| bytes == b"Example\x22"));
        *encrypted.last_mut().unwrap() ^= 1;
        fs::write(&path, encrypted).unwrap();
        assert!(store.refresh(&mut desktop).is_err());
        assert!(folder.path().join("vault.aegis.bak").exists());
    }

    #[test]
    fn rate_limiter_blocks_after_repeated_failures_and_resets() {
        let mut limiter = RateLimiter::default();
        assert!(limiter.check().is_ok());
        limiter.record_failure();
        assert!(limiter.check().is_ok());
        limiter.record_failure();
        assert!(limiter.check().is_err());
        limiter.reset();
        assert!(limiter.check().is_ok());
    }

    #[test]
    fn entry_without_origin_is_allowed_for_local_apps() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            folder: folder.path().to_owned(),
        };
        let mut session = store.create("fictional master password").unwrap();
        let draft = Draft {
            title: "Steam".into(),
            username: "player".into(),
            password: "fictional app password".into(),
            origin: "   ".into(),
            notes: String::new(),
            favorite: false,
        };
        store.save(&mut session, None, draft).unwrap();
        assert_eq!(session.entries.len(), 1);
        assert_eq!(session.entries[0].draft.origin, "");
    }

    #[test]
    fn vault_upgrade_from_v1_to_v2_rekeys_and_preserves_entries() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            folder: folder.path().to_owned(),
        };
        let password = "fictional master password";
        let salt = random_bytes().unwrap();
        let mut session = Unlocked {
            version: 1,
            salt,
            nonce: [0; 24],
            tag: [0; 16],
            file_len: 0,
            key: derive_key(password, &salt, 1).unwrap(),
            entries: Vec::new(),
        };
        (session.nonce, session.tag, session.file_len) =
            store.write(&session, &session.entries, false).unwrap();
        store
            .save(
                &mut session,
                None,
                Draft {
                    title: "Legacy".into(),
                    username: "user".into(),
                    password: "secret-password".into(),
                    origin: "https://example.test".into(),
                    notes: String::new(),
                    favorite: true,
                },
            )
            .unwrap();
        assert_eq!(session.version, 1);
        assert!(store.upgrade_v2(&mut session, "wrong password").is_err());
        assert_eq!(session.version, 1);
        store.upgrade_v2(&mut session, password).unwrap();
        assert_eq!(session.version, 2);
        let reopened = store.unlock(password).unwrap();
        assert_eq!(reopened.version, 2);
        assert_eq!(reopened.entries.len(), 1);
        assert_eq!(reopened.entries[0].draft.title, "Legacy");
    }

    #[test]
    fn master_password_change_rekeys_and_updates_backup() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            folder: folder.path().to_owned(),
        };
        let old_pw = "initial master password";
        let new_pw = "rotated master password";
        let mut session = store.create(old_pw).unwrap();
        store
            .save(
                &mut session,
                None,
                Draft {
                    title: "Account".into(),
                    username: "user".into(),
                    password: "secret".into(),
                    origin: "https://example.test".into(),
                    notes: String::new(),
                    favorite: false,
                },
            )
            .unwrap();
        assert!(store.change_master_password(&mut session, "wrong", new_pw).is_err());
        assert!(store.change_master_password(&mut session, old_pw, "short").is_err());
        store.change_master_password(&mut session, old_pw, new_pw).unwrap();
        assert!(store.unlock(old_pw).is_err());
        let unlocked = store.unlock(new_pw).unwrap();
        assert_eq!(unlocked.entries.len(), 1);
        let bak = fs::read(folder.path().join("vault.aegis.bak")).unwrap();
        let (_, bak_salt, _) = parse_header(&bak).unwrap();
        let bak_session = Unlocked {
            version: unlocked.version,
            salt: bak_salt,
            nonce: [0; 24],
            tag: [0; 16],
            file_len: 0,
            key: derive_key(new_pw, &bak_salt, unlocked.version).unwrap(),
            entries: Vec::new(),
        };
        assert_eq!(bak_session.decrypt(&bak).unwrap().len(), 1);
    }
}
