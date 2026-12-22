# Privacy

Murmur works on your computer. In local mode, speech audio never leaves the machine. There is no telemetry.

## What stays on this computer

| Item | Where | Kept |
| --- | --- | --- |
| Settings | `%APPDATA%\murmur\config.json` | Until you delete it. |
| API keys and tokens | Windows Credential Manager, under `murmur.*` | Until you remove them. They are never written in plain text to the config file. |
| Dictation history | `%APPDATA%\murmur\history.json` | For the days you set in Settings. Set 0 to keep every entry. |
| Local models | The models folder you choose | Until you remove the model in the app. |
| Logs | `%APPDATA%\murmur\` | Short files for troubleshooting. |

In portable mode (a `dictate.portable` file beside the program), all of these live in `dictate-data` beside the program instead.

## What can leave this computer

- **Model downloads.** Downloading a local model contacts Hugging Face or GitHub. No audio or personal data is sent.
- **Updates.** `Murmur` asks GitHub for the latest release when it starts and when you press **Check for updates**. The request carries no audio, no identifiers and no telemetry.
- **A cloud provider or model you choose.** If you pick a cloud speech or writing provider, the audio or text for that request goes to that provider. The app shows which provider is in use. Local mode sends nothing.

## What the app refuses to write

Murmur does not type into password fields. It checks the focused field before inserting text and stops with a clear message.

## Screen and desktop actions

**Keep a short screen memory** is on by default and keeps the last 30 frames of the front window in memory only. Turn it off in AI Writer settings to capture the screen only when you ask a screen question. Desktop actions (clicking, typing, files and commands) stay off until you turn on **Let Murmur click and type in your apps**. Frontier mode sends the screen and request to the cloud provider you chose.
