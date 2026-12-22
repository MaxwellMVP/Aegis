<div align="center">

<img src="frontend/brand.png" alt="Aegis" width="110" />

# Aegis

**Твої паролі — локально та під надійним шифруванням.**<br>
Легкий менеджер паролів для Windows і розширення для Chromium-браузерів на Rust — нативний, швидкий і без хмари.

[![Release](https://img.shields.io/github/v/release/MaxwellMVP/Aegis?style=for-the-badge&color=eba269&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/MaxwellMVP/Aegis/total?style=for-the-badge&color=5a8dee&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/MaxwellMVP/Aegis/build.yml?branch=main&style=for-the-badge&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/actions/workflows/build.yml)

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6?style=flat-square&labelColor=201510)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-dea584?style=flat-square&logo=rust&logoColor=white&labelColor=201510)
![Crypto](https://img.shields.io/badge/crypto-Argon2id%20%2B%20XChaCha20-eba269?style=flat-square&labelColor=201510)
![Browsers](https://img.shields.io/badge/browsers-Chrome%20%C2%B7%20Edge%20%C2%B7%20Brave%20%C2%B7%20Vivaldi%20%C2%B7%20Opera-4c8bf5?style=flat-square&labelColor=201510)
[![Stars](https://img.shields.io/github/stars/MaxwellMVP/Aegis?style=flat-square&color=f4bc7d&labelColor=201510)](https://github.com/MaxwellMVP/Aegis/stargazers)

[Завантажити](https://github.com/MaxwellMVP/Aegis/releases/latest) · [Встановлення](#встановлення) · [Можливості](#можливості) · [Безпека](#безпека) · [Збірка](#збірка-з-вихідного-коду)

[English](README.md) · **Українська**

<br>

<img src="docs/preview-vault.png" alt="Головне вікно сховища Aegis" width="880" />

</div>

---

## Огляд

Aegis — локальний менеджер паролів для Windows x64 з українським інтерфейсом і розширенням для всіх браузерів на базі Chromium (**Chrome, Brave, Edge, Vivaldi, Opera, Chromium**). Написаний на **Rust** із використанням **Microsoft Edge WebView2**, без сторонніх серверів, хмари чи телеметрії.

<details>
<summary>Інші скріншоти (екран розблокування, генератор паролів, розширення для браузера)</summary>

<br>

| Екран розблокування | Генератор паролів | Розширення для браузера |
|---|---|---|
| ![Екран розблокування](docs/preview-unlock.png) | ![Генератор паролів](docs/preview-generator.png) | ![Розширення для браузера](docs/preview-extension.png) |

</details>

---

## Встановлення

Завантаж останню версію зі сторінки [**GitHub Releases**](https://github.com/MaxwellMVP/Aegis/releases/latest):

### Варіант 1: Інсталятор (рекомендовано)
Запусти **`Aegis-*-Windows-x64-Setup.exe`**:
- Встановлює у `%LOCALAPPDATA%\Programs\Aegis` (без прав адміністратора).
- Зберігає сховище у `%LOCALAPPDATA%\Aegis\vault.aegis` (зберігається при оновленні та видаленні).
- Автоматично запускає `Connect-Browser` і відкриває сторінку розширень браузера разом із папкою `extension/` для швидкого підключення через **Load unpacked** (або перетягуванням).

### Варіант 2: Portable
Розпакуй **`Aegis-*-Windows-x64-Portable.zip`** у будь-яку папку або на флешку:
- Містить файл-маркер `.portable` поруч з `aegis.exe`, тому сховище зберігається локально в `.\data\vault.aegis`.
- Для інтеграції з браузером запусти `Connect-Browser.cmd` і завантаж `extension/` у `chrome://extensions` (або `brave://extensions`, `edge://extensions`).

---

## Можливості

- **Робота зі сховищем:** миттєвий пошук, обране в один клік, режими перегляду й редагування, згорнуті порожні нотатки, клікабельні адреси сайтів.
- **Генератор паролів:** довжина `12–64` символи, вибір наборів символів, фільтри читабельності та кнопка **Копіювати й використати**.
- **Інтеграція з Chromium-браузерами:** Native Messaging (`app.aegis.vault`) для Chrome, Edge, Brave, Vivaldi, Opera та Chromium — автозаповнення звичайного й двоетапного входу та генерація паролів при реєстрації.
- **Локальний імпорт CSV:** імпорт експортованих паролів із браузера з автоматичним відсіванням дублікатів (`сайт + логін + пароль`).
- **Автоблокування:** блокування через 5 хвилин бездіяльності або вручну.

---

## Безпека

- **Криптографія:** `Argon2id` (`128 MiB`, `t=3`, `p=2` для v2-сховищ; повна зворотна сумісність із v1) + автентифіковане шифрування `XChaCha20-Poly1305` з AAD заголовка.
- **Пам'ять і буфер обміну:** best-effort очищення ключів і буферів у Rust через `zeroize`. Скопійовані паролі виключені з історії буфера Windows (`Win+V` та хмарної синхронізації) й автоматично очищуються після заданої паузи (типово **20 с**) або при блокуванні/закритті.
- **Автоблокування та захист від перебору:** блокується при бездіяльності, блокуванні Windows (`Win+L`) або переході в сон; ступінчаста затримка при невдалих спробах входу.
- **Оновлення:** перевіряє GitHub Releases через HTTPS і звіряє цілісність завантаженого файлу за `SHA256SUMS.txt`.
- **Атомарний запис і бекап:** запис через тимчасовий файл, `sync_all()`, автоматичне збереження попередньої копії у `vault.aegis.bak` перед заміною.
- **Ізоляція WebView2:** кастомний протокол `aegis://localhost/`, суворий CSP (`default-src 'none'`), режим інкогніто та `deny_unknown_fields` для всіх IPC-команд.

---

## Збірка з вихідного коду

Потрібні **Windows x64**, **Rust** та **MSVC / Windows SDK** (для `embed-resource`).

```powershell
cargo test --locked
cargo build --locked --release
```

Пакування обох релізних збірок локально:

```powershell
.\scripts\package-portable.ps1
# І за наявності Inno Setup 6:
iscc .\installer\aegis.iss
```
