# Optional: Telegram source (Eurocomics)

ZorraManga works without Telegram. The Eurocomics source stays off until you add your Telegram keys.

Eurocomics is a set of members-only Telegram chats. The default chats are `Eurocomicsss` and `Junior`. Each chat has one `.cbz` or `.cbr` file per volume. ZorraManga signs in as **you**, like Telegram Desktop does. It searches the chats and downloads the volume files.

## 1. Get your api_id and api_hash

1. Open <https://my.telegram.org> and sign in with your phone number.
2. Click **API development tools**.
3. Create an application. The name does not matter.
4. Copy the **App api_id** (a number) and the **App api_hash** (a long text).

Keep both private.

## 2. Enter the keys in ZorraManga

1. Open **Settings > Telegram**.
2. Paste the api_id and api_hash. Save.
3. Enter your phone number with the country code, for example `+34600123456`. Send the code.
4. Telegram sends a login code to your Telegram app. Enter it and confirm.
5. If your account has two-step verification, enter your two-step password and confirm.

When the section shows **Connected**, the source is ready.

## 3. Join the chats first

Your Telegram account must already be a member of the chats. The app cannot join them for you.

The app resolves the chats when it starts. It saves the result in `telegram-chats.json`.

## 4. Download

Search for a manga. Pick the **Eurocomics** source. Choose volumes and download. Each volume is saved as `<Series>/<Series> - Vol 03.cbz`.

## Where the session is stored

The session file is `telegram.session`. It lives in the app config folder with `settings.json` and `telegram-chats.json`:

- Linux: `~/.config/dev.zen.zorramanga/`
- Windows: `%APPDATA%\dev.zen.zorramanga\`

The session survives restarts.

If you used an older version (`manga-tui`), the first start copies your settings and session from the old `dev.zen.manga-tui` folder. You do not need to log in again.

## Extra tools for CBR, RAR, 7z and PDF

### 7-Zip (CBR, RAR, 7z)

Many Eurocomics volumes are `.cbr` files. They need 7-Zip.

- **Linux**: Arch: `sudo pacman -S 7zip`. Debian or Ubuntu: `sudo apt install 7zip`.
- **Windows**: install 7-Zip from <https://www.7-zip.org>. ZorraManga looks for `7z.exe` in two places:
  1. Every folder on your `PATH`.
  2. `C:\Program Files\7-Zip\7z.exe`, the default install folder.

  If you use the default install folder, you do not need to change `PATH`.

`unrar` also works for RAR files if it is on your `PATH`. The proprietary UnRAR is not bundled.

### Poppler (PDF)

PDF files need poppler. ZorraManga uses `pdfimages` or `pdftoppm`.

- **Linux**: install poppler utilities. Arch: `sudo pacman -S poppler`. Debian or Ubuntu: `sudo apt install poppler-utils`.
- **Windows**: install a poppler build and add its `bin` folder to `PATH`.

## Log out

Open **Settings > Telegram** and click **Disconnect**. The app signs out and deletes the local `telegram.session` file. Your api_id and api_hash stay saved.

To remove the keys too, delete the `telegramApiId` and `telegramApiHash` lines from `settings.json`.

## Privacy

- The api_hash is stored in plain text in `settings.json`. Anyone with access to that file can use your keys.
- `telegram.session` logs in as you. Never share it. Never copy it to another Telegram app.
- Do not run ZorraManga and another Telegram client with the same session file. ZorraManga has its own session. It never touches your other clients.
