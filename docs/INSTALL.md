# Installing & Running Ruby Assistant (Windows)

## 1. Install
1. Double-click **`Ruby-Setup.exe`**.
2. If Windows SmartScreen shows **"Windows protected your PC"**:
   - Click **More info**
   - Click **Run anyway**
3. Follow the installer prompts (per-user install into `%LOCALAPPDATA%\Programs\Ruby` — **no administrator password required**).
4. Desktop and Start Menu shortcuts (**Ruby**) are created automatically, and Ruby launches at the end of setup.

## 2. Upgrading Over an Existing Version
- Run the new **`Ruby-Setup.exe`** directly.
- Upgrading keeps all of your existing data intact because Ruby never stores user data inside the program install folder.

## 3. Where Your Data Lives
All personal data is stored outside the install directory:
- **Memory database (`ruby_memory.db`), backups (`ruby_memory.db.v1.bak`), config (`config.json`), and logs (`logs/`)**:
  - `%LOCALAPPDATA%\Ruby\` (typically `C:\Users\<YourName>\AppData\Local\Ruby\`)
- **API keys & secrets**:
  - Stored securely in **Windows Credential Manager** (keyring service `ruby-agent`), never in `config.json`.

## 4. Backing Up Your Memory Database by Hand
1. Close Ruby completely (right-click the system tray icon -> **Quit**, or close from Task Manager).
2. Press `Win + R`, type `%LOCALAPPDATA%\Ruby`, and press **Enter**.
3. Copy `ruby_memory.db` (and optionally `config.json`) to a safe folder (for example, `D:\backup\ruby_memory.db`).

## 5. Uninstalling
1. Open **Windows Settings -> Apps -> Installed apps -> Ruby -> Uninstall** (or run `uninstall.exe` from `%LOCALAPPDATA%\Programs\Ruby`).
2. During uninstall, Ruby **keeps** your memory database, settings, and Windows Credential Manager entries by default.
3. Only if you explicitly click **Yes** on the uninstall data-cleanup prompt will `%LOCALAPPDATA%\Ruby` be deleted.
