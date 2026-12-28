<img src="docs/logo.png" width="96" alt="CleanZior logo">

# CleanZior

**by Nubzior** · **NubWare** series · [Polski](README.md)

A fast program that frees up disk space on Windows. It first analyzes what can be deleted and how much space it takes, and deletes only after you confirm.

## Download

Both versions are in [Releases](../../releases/latest):

| File | Who it is for |
| --- | --- |
| [CleanZior-instalator.exe](../../releases/latest/download/CleanZior-instalator.exe) | Installer. Adds the program to the Start menu and, if you want, to the desktop. You can uninstall it in Windows Settings. |
| [CleanZior-portable.exe](../../releases/latest/download/CleanZior-portable.exe) | A single file that works right away, without installation. |

The installer does not need administrator rights. Registry backups stay on the drive even after uninstalling.

- Windows 10 or 11, 64-bit, with Microsoft Edge WebView2 (Windows 11 already has it).
- The files are not digitally signed, so Windows may show a SmartScreen warning.
- Windows system files require running as administrator. The program has a button for that.

### Updates

Since version 1.2.0 the program asks GitHub at startup whether a newer release exists. It sends no data about your computer or files. If you agree, it downloads the new version, checks its SHA-256 checksum and restarts. If the new version does not start, the previous one comes back.

Versions 1.0.0 and 1.1.0 have to be updated manually.

## Languages

Polski, English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, Українська, Türkçe, 简体中文, 日本語, 한국어.

The program starts in the language of Windows, or in English if that language is missing. You can change it at the bottom of the left panel, and the program remembers your choice.

The translations were made by AI and have not been checked by native speakers. If something sounds wrong, please [open an issue](../../issues).

To add or correct a language:

1. Copy `lang/en.json` as `lang/<code>.json` and change `code`, `name`, `locale` and `plural`. The Polish text on the left is the key, so translate only the right side. Keep `{1}`, `{2}` and so on.
2. In entries with `|` give one form for each item in `plural`, in the same order.
3. To try it without building, put the file in a folder named `lang` next to the program and restart it.

Missing texts are shown in English.

## What it does

| Tab | What it finds | How it deletes |
| --- | --- | --- |
| **Cleanup** | Temporary files, caches, logs, leftovers and downloaded models of AI tools (such as Claude and Trae) | Permanently |
| **Large and rarely used** | Files from 100 MB and folders on the drives you choose | To the Recycle Bin |
| **Duplicates** | Identical files from 10 MB and folders from 50 MB | To the Recycle Bin |

- Items marked as your decision are not selected by default.
- A game or program is shown as one whole folder, never in parts.
- The list of duplicates is based on samples. Before deleting, the program compares the whole content and always keeps one copy.

### Desktop

The Desktop tab arranges icons by category: games next to games, and programs next to similar programs. It collects loose files into folders on the desktop, such as Documents and Archives. It also finds broken and duplicate shortcuts.

- You first see a preview with your own icons and wallpaper. The desktop changes only after you confirm.
- At first it shows the preview, a few ready layouts and a short summary of what will happen. The other options are behind the Customize button.
- In the preview you can drag whole categories or single icons, or shuffle the layout. The program remembers the layout you apply.
- Folders go into one shared folder. Those used by a running program or a shortcut, and programming projects, stay in place unless you select them yourself.
- Shortcuts not used for over 60 days are suggested for a separate folder, with the date shown. The date comes from the Windows launch history or, for Steam games, from Steam files. If the date is unknown, the program says so and selects nothing.
- The program suggests several layouts, such as Gaming or Work, and learns from the ones you approve. A layout is shown only when it suits the desktop, so Gaming needs games. It is a set of rules that remembers your choices, not a language model. It works on your computer and sends nothing.
- Click an icon in the preview to change its category.
- The names of new folders follow the program language. After you change the language, existing folders are still recognized.
- A backup is saved before any change. Items removed from the desktop go to `%LOCALAPPDATA%\Cleaner\Pulpit` and can be restored one by one or together with the whole layout.

### Startup

The Startup tab shows programs that start when you sign in: from the registry, the Startup folders, the Store and Task Scheduler. You can disable them and enable them again. Entries are not deleted, and disabling a registry or folder entry also shows in Task Manager. Entries for all users and scheduled tasks require administrator rights.

### Registry

After cleaning, the program checks whether the deleted items left entries in the registry. If so, it asks whether to delete them too and shows their size. This is not a general registry cleaner.

Before deleting, it saves a `.reg` backup in `%LOCALAPPDATA%\Cleaner\Kopie rejestru`. Double-click the backup to restore the entries.

### Safe Mode

The Safe Mode button restarts the computer once in Safe Mode and opens the program there. The next restart is normal again.

## Not tested yet

- A real restart into Safe Mode. This feature was tested only on a simulated system.
- Whether the program window works in Safe Mode. If it does not open, the program should show simpler messages.
- Deleting registry entries that require administrator rights. Other registry deletion was tested on artificial entries.
- Tidying a desktop on several screens, and with automatic icon arrangement on a real desktop.
- Disabling real Store apps and entries that require administrator rights in the Startup tab. These were tested on artificial entries.
- Translations: checked for missing texts and for fitting in the window, but not by native speakers.
- Computers other than the one the program was made on.

Deletion in the Cleanup tab cannot be undone, so review the list before you click.

## Building from source

You need [Rust](https://rustup.rs) and the Visual Studio C++ tools.

```
cargo test
powershell -ExecutionPolicy Bypass -File build.ps1
```

Both versions are created in the `dist` folder. The tests delete only artificial files and registry entries that they create themselves.

List of changes (in Polish): [CHANGELOG.md](CHANGELOG.md)

## NubWare

CleanZior is the first program in the NubWare series of useful programs by Nubzior. All programs in the series have the [`nubware`](https://github.com/topics/nubware) topic on GitHub.

## Contributors

- [V0ID1337x](https://github.com/V0ID1337x): Startup tab

## License

[MIT](LICENSE). You may use, modify and distribute the program as long as you keep the author notice.
