# Burnard

**Burnard** is a simple, safe USB image burner for **Windows, macOS, and Linux**.

It helps you put an **ISO** or **IMG** file onto a USB drive so you can install an operating system or create a bootable tool drive — without using the terminal.

> Designed for non-technical users: big buttons, plain language, and safety checks built in.

---

## Why Burnard is easy (and safer)

- **No command line.** Everything happens in a normal desktop window.
- **3 simple steps.** Pick an image → pick a USB drive → click **Start Burning**.
- **Safety first.** Burnard hides your computer’s system drive and only shows removable USB/SD drives by default.
- **Clear confirmation.** Before anything is erased, Burnard shows a plain-English warning and asks you to confirm.
- **Real progress.** You see a progress bar, speed, and time remaining.
- **Verification.** After writing, Burnard can check the USB drive for errors (on by default).
- **Looks the way you like.** 4 built-in themes, including a light mode.

> ⚠️ **Important:** Burning an image **erases everything** on the selected USB drive. Always double-check the drive name and size before confirming.

---

## Download & Install

Download the latest release from the **GitHub Releases** page:

| Platform | File to download | How to use it |
|---|---|---|
| **Windows** | `Burnard-x86_64.exe` | Download the `.exe`, double-click it. If Windows asks for permission, click **Yes** (Burnard needs permission to write to USB drives). |
| **macOS** | `Burnard-macOS.dmg` | Download the `.dmg`, open it, then drag **Burnard.app** to **Applications**. Open it from Applications. If macOS says the app is from an unidentified developer, right-click the app and choose **Open**, then click **Open** again. |
| **Linux** | `Burnard-x86_64.AppImage` | Download the `.AppImage`, then make it runnable and double-click it (or run it). See steps below. |

### Linux (AppImage) quick steps
1. Download `Burnard-x86_64.AppImage`.
2. Right-click the file → **Properties** → allow it to run as a program (wording varies by desktop), **or** run:
   ```bash
   chmod +x Burnard-x86_64.AppImage
   ./Burnard-x86_64.AppImage
   ```
3. When you start burning, Burnard may ask for your password so it can safely write to the USB drive.

---

## How to use Burnard (3 steps)

1. **Pick image**
   - Click **“Select ISO or IMG file”** (or drag and drop your file into the window).
   - Burnard shows the file name and size.

2. **Pick USB drive**
   - Plug in your USB drive and click **Refresh drives** if needed.
   - Choose the correct USB drive from the list (you’ll see the name and size).
   - *Your computer’s main drive is hidden for safety.*

3. **Burn!**
   - Click **Start Burning**.
   - Confirm the warning: *“Everything on [Drive Name] will be erased. Are you sure?”*
   - Wait for the progress bar to finish. You’ll see speed and time remaining.
   - When you see **“Done! It’s safe to unplug your USB.”**, you can remove the drive.

---

## Built-in themes

Use the **Theme** selector in the top-right corner. Your choice is saved automatically.

1. **Midnight Ember** (default) — dark charcoal with warm amber accents
2. **Clean Daylight** — light, crisp theme with blue accents
3. **Nordic Frost** — calm slate dark theme with icy cyan accents
4. **Retro Terminal** — high-contrast green-on-black look

---

## Safety notes

- Burnard is designed to show **removable USB/SD drives only**.
- It refuses to proceed if the target no longer looks like a safe removable drive.
- Writing requires administrator permission (this is normal for USB imaging tools).
- **Always back up** anything important on the USB drive before burning.

If something goes wrong, Burnard shows a plain-English error and suggestions for what to try next.

---

## For Developers / Contributing

Burnard is written in **pure Rust** using `eframe/egui` (no webview).

- See **[BUILD.md](BUILD.md)** for build and packaging instructions.
- Run in safe UI test mode (no real writes): `cargo run -- --dry-run`
- Project layout is documented in `BUILD.md`.

### Tech highlights
- Rust + `eframe/egui` GUI
- Native file dialogs via `rfd`
- Background worker thread + `mpsc` progress updates
- 4 MiB buffered raw writes with sync + SHA-256 read-back verification
- Cross-platform release workflow (GitHub Actions) producing AppImage / EXE / DMG

Contributions are welcome — bug reports, UX improvements, and platform testing are especially helpful.

---

## License

MIT — see [LICENSE](LICENSE).
# Burnard
# Burnard
