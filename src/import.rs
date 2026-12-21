use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::UI::{
    Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER,
        OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
    Input::KeyboardAndMouse::GetActiveWindow,
};
use zeroize::Zeroizing;

use crate::vault::Draft;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 10_000;
const INVALID_FORMAT: &str = "Потрібен CSV із колонками url, username і password.";
const READ_ERROR: &str = "Не вдалося прочитати вибраний CSV.";
type Result<T> = std::result::Result<T, &'static str>;

pub fn choose_csv() -> Result<Option<PathBuf>> {
    let mut buffer = vec![0_u16; 32_768];
    let filter = "Файли CSV (*.csv)\0*.csv\0\0"
        .encode_utf16()
        .collect::<Vec<_>>();
    let title = "Імпорт паролів із браузера\0"
        .encode_utf16()
        .collect::<Vec<_>>();
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: unsafe { GetActiveWindow() },
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(None)
        } else {
            Err("Не вдалося відкрити вікно вибору файлу.")
        };
    }
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .ok_or(READ_ERROR)?;
    Ok(Some(OsString::from_wide(&buffer[..end]).into()))
}

pub fn read_csv(path: &Path) -> Result<(Vec<Draft>, usize)> {
    let file = File::open(path).map_err(|_| READ_ERROR)?;
    let metadata = file.metadata().map_err(|_| READ_ERROR)?;
    if !metadata.is_file() {
        return Err(READ_ERROR);
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| READ_ERROR)?;
    if bytes.len() > MAX_BYTES {
        return Err("Розмір CSV перевищує 8 МіБ.");
    }
    parse(&bytes)
}

fn parse(bytes: &[u8]) -> Result<(Vec<Draft>, usize)> {
    let mut csv = csv::Reader::from_reader(bytes);
    let header = csv.headers().map_err(|_| INVALID_FORMAT)?;
    let column = |name: &str| {
        header
            .iter()
            .position(|field| field.trim().eq_ignore_ascii_case(name))
    };
    let (Some(url), Some(username), Some(password)) =
        (column("url"), column("username"), column("password"))
    else {
        return Err(INVALID_FORMAT);
    };
    let name = column("name");
    let note = column("note");
    let mut entries = Vec::new();
    let mut skipped = 0;
    for (index, row) in csv.records().enumerate() {
        if index >= MAX_ROWS {
            return Err("Файл містить понад 10 000 записів.");
        }
        let row = match row {
            Ok(row) => row,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let (Some(address), Some(username), Some(password)) =
            (row.get(url), row.get(username), row.get(password))
        else {
            skipped += 1;
            continue;
        };
        let title = name.and_then(|column| row.get(column)).unwrap_or("").trim();
        let title = if title.is_empty() {
            url::Url::parse(address.trim())
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default()
        } else {
            title.to_owned()
        };
        entries.push(Draft {
            title,
            username: username.to_owned(),
            password: password.to_owned(),
            origin: address.to_owned(),
            notes: note
                .and_then(|column| row.get(column))
                .unwrap_or("")
                .to_owned(),
            favorite: false,
        });
    }
    Ok((entries, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Store;

    #[test]
    fn browser_csv_import_preserves_quoted_fields_and_is_repeatable() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::in_folder(directory.path().to_owned());
        let mut session = store.create("synthetic import test only").unwrap();
        let csv = b"\xef\xbb\xbfname,url,username,password,note\r\nMail,https://example.test/login,alice,\"one,two\",\"line 1\nline 2\"\r\n,https://example.test/signup,alice,new-password,\r\nBad,ftp://example.test,bob,ignored,\r\nshort,row\r\n";
        let (drafts, malformed) = parse(csv).unwrap();
        assert_eq!(malformed, 1);
        assert_eq!(store.import_batch(&mut session, drafts).unwrap(), (2, 0, 1));
        assert_eq!(session.entries[0].draft.password, "one,two");
        assert_eq!(session.entries[0].draft.notes, "line 1\nline 2");
        assert_eq!(session.entries[1].draft.title, "example.test");
        let (drafts, _) = parse(csv).unwrap();
        assert_eq!(store.import_batch(&mut session, drafts).unwrap(), (0, 2, 1));
        assert_eq!(session.entries.len(), 2);
        assert!(parse(b"unrelated,column\n1,2\n").is_err());
    }
}
