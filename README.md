# Name Changer

> **A blazing-fast, zero-CMD Windows System Tray + Shortcut + Right-Click + CLI Bulk File & ZIP Renamer.**  
> Built with native Rust and Win32 APIs. Zero external dependencies.

---

## ✨ Built-In Windows Features (`NameChanger.exe`)

- **No CMD Window**: Runs natively as a clean Windows Setup GUI & silent System Tray app (`windows_subsystem = "windows"`).
- **One-Time Setup / Install**: Enter your default target name once during setup (e.g. `Pintu_chaudhary_06_DS_sem5`).
- **Instant Shortcut Key (`Ctrl + Shift` by default)**:
  - Click **or hover over** any `.zip` file (or folder) in Windows File Explorer or on the Desktop.
  - Press **`Ctrl + Shift`** (or choose `Ctrl+Shift+R`, `Alt+Shift+R`, `Ctrl+Alt+N` in Settings).
  - Instantly renames the `.zip` file itself, all inner folders (optional clean single-folder flatten), and every file inside it (preserving file extensions like `.twb`, `.xlsx`, `.pdf`, `.jpg`) — and shows a clean Windows notification!
- **Windows Right-Click Context Menu**: Adds **"Rename to `<Name>` (Name Changer)"** directly to `.zip` files and folders.
- **Drag & Drop Support**: Drag any `.zip` file onto `NameChanger.exe` to rename it immediately using your saved settings.
- **Auto-Start with Windows**: Optional silent startup in System Tray (next to the clock).
- **Safe & Collision-Free**: Auto-disambiguates duplicate names and notifies File Explorer to refresh immediately.

---

## 💻 CLI Tool (`name_changer_cli.exe`)

For terminal users, scripts, and batch automation:

### Quick Examples

```powershell
# Rename everything inside a ZIP (flattening nested folders) + rename the ZIP itself
name_changer_cli.exe "D:\pack.zip" --new-name "Pintu_chaudhary_06_DS_sem5" --flatten --rename-zip "Pintu_chaudhary_06_DS_sem5" -y

# Find & Replace text in a folder (dry-run preview first)
name_changer_cli.exe "D:\photos" --find "IMG_" --replace "Vacation_" --dry-run

# Add Prefix, Suffix, and Sequential Numbering
name_changer_cli.exe "D:\wallpapers" --prefix "Wall_" --number 1 --pad 3 -y

# Sanitize filenames (replace spaces/symbols) & lowercase
name_changer_cli.exe "D:\music" --clean --case lower -y
```

### CLI Options Reference

| Flag | Description |
| :--- | :--- |
| `[TARGET]` or `-t, --target <PATH>` | Target directory or `.zip` file |
| `-N, --new-name <NAME>` | Replace entire filename base with `NAME` |
| `--rename-zip <ZIP_NAME>` | Also rename the `.zip` file itself |
| `--flatten` | Flatten nested folders inside ZIP into 1 clean folder |
| `-f, --find <SEARCH>` | Text or regex to find in filenames |
| `-r, --replace <TEXT>` | Replacement text (omit to delete match) |
| `--regex` | Treat search string as a regular expression |
| `-I, --ignore-case` | Case-insensitive search |
| `-p, --prefix <TEXT>` | Prepend text to filename |
| `-s, --suffix <TEXT>` | Append text before file extension |
| `-n, --number <START>` | Start sequential numbering from `START` |
| `--pad <DIGITS>` | Padding digits for numbers (default: `3`) |
| `--num-sep <SEP>` | Separator before number (default: `_`) |
| `-c, --case <MODE>` | Casing: `lower`, `upper`, `title`, `snake`, `kebab` |
| `--clean` | Replace spaces and symbols with underscores |
| `-e, --ext <EXT>` | Change file extension (e.g., `png`) |
| `--filter-ext <EXTS>` | Filter file types (e.g., `jpg,png,pdf`) |
| `-R, --recursive` | Include subdirectories recursively |
| `-d, --dry-run` | Preview changes without modifying files |
| `-y, --yes` | Apply immediately without confirmation |
| `-i, --interactive` | Launch interactive CLI wizard |

---

## 🛠️ Building from Source

```bash
git clone https://github.com/pintudevv/name.git
cd name
cargo build --release
```

Outputs:
- `target/release/NameChanger.exe` (Windows GUI, Tray, Shortcut, Context Menu)
- `target/release/name_changer_cli.exe` (CLI & Interactive Terminal Tool)

---

## 📄 License

MIT License. Free to use, modify, and distribute.
