# Using TinyWispr

## Verify the download

Download the installer and `SHA256SUMS.txt` from the [same release](https://github.com/Harsidak/TinyWispr/releases/latest). From Downloads, run:

```powershell
Get-FileHash .\TinyWispr-Setup.exe -Algorithm SHA256
```

Compare the full hash with the checksums file. A matching hash checks file integrity. This release has no Authenticode signature. Only run software you trust. For a machine without WebView2, obtain Microsoft's [Evergreen Standalone Installer for x64](https://developer.microsoft.com/microsoft-edge/webview2/) before going offline.

## Controls

| Action | Default |
|---|---|
| Hold to speak | F8 |
| Toggle hands-free | Double-tap F8 to start, tap to stop |
| Cancel | Esc |
| Open settings | Click the tray icon |
| Quit | Right-click the tray icon and choose Quit |

Closing settings keeps TinyWispr running. Choose an unused shortcut if F8 is taken. Choose Windows default for microphones that share the same device name. Start with Windows is optional.

## Spoken commands

Pause for about half a second, say the command alone, then pause again. A phrase inside a sentence should stay literal.

| Say | Effect |
|---|---|
| New line | Line break |
| New paragraph | Blank line |
| Bullet point | New bullet |
| Scratch that | Remove the previous segment or undo a verified insertion |
| Undo that | Undo the last supported edit |
| Press enter | Send Enter, which can submit a form |

Practice in Notepad before using a chat or terminal. Elevated apps, password fields and custom controls can reject insertion. Check the field before retrying. Use History to copy a failed insertion. Only explicit Copy replaces the clipboard.

## Words and snippets

In Words & snippets, use one line per entry. Put the preferred spelling first.

```text
RiverStone | river stone
weekly update => This week I finished the following tasks.
```

For context-sensitive corrections, see the [JSON example](../evals/dictionary.example.json). Back up your dictionary before editing. Reload JSON applies changes.

## Local data

The default folder is `%LOCALAPPDATA%\Programs\TinyWispr`. Audio is processed in memory. The last 50 dictations and personal rules use Windows DPAPI for the current user. Settings, the JSON dictionary and trial scores are plain files. Programs running under the same Windows account may access them.

Use Clear history to remove saved entries. Quit first when upgrading or uninstalling. Uninstall leaves personal data in place. Review the remaining folder before deleting anything. WebView2 maintains a separate Windows profile. TinyWispr itself sends no telemetry and requires no transcription service.

### Review a correction

Choose History, then Correct. Save the edited text. If a short eligible word change appears, review the proposed mapping. Leave the checkbox empty to correct only this history entry. Checking it also adds an always-on rule to the local plain-text dictionary. Avoid sensitive content.

Use **Undo last dictionary addition** in History to reverse the most recent learned mapping without reverting the corrected history text. Undo lasts for this app session until another addition or a manual dictionary reload. If the file has changed externally, the app refuses to restore an older copy. Clearing history leaves separately approved dictionary entries in place.
