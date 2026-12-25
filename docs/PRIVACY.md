# Privacy

Murmur works on your computer. In local mode, speech audio never leaves the machine. There is no telemetry.

## What stays on this computer

| Item | Where | Kept |
| --- | --- | --- |
| Settings | `%APPDATA%\murmur\config.json` | Until you delete it. |
| API keys and tokens | Windows Credential Manager, under `murmur.*` | Until you remove them. They are never written in plain text to the config file. |
| Dictation history | `%APPDATA%\murmur\history.jsonl` | For the days you set in Settings. Set 0 to keep every entry. Each line is sealed with Windows DPAPI for the current Windows account, so other accounts and anyone reading the file cannot see the text. |
| Notes, recent actions and task memory | `%APPDATA%\murmur\notes.json`, `activity.json`, `task.json`, `task_history.json` | Until you delete them. Activity keeps the last 60 actions; task history keeps the last 20 finished tasks. Keys and typed text are redacted. |
| Local models | The models folder you choose | Until you remove the model in the app. |
| Logs | `%APPDATA%\murmur\` | Short files for troubleshooting. |
| Readiness report | `%APPDATA%\murmur\readiness.json` | Written by `murmur doctor` and the health check. Names each check and whether it is ready. No keys, audio or typed text. |

In portable mode (a `dictate.portable` file beside the program), all of these live in `dictate-data` beside the program instead.

Settings → **Memory** → **Forget memory** (also `reset memory`, `forget everything` or `POST /memory/clear`) erases dictation history, notes, task memory and task history, learned recipes, reminders, screen memory and recent actions from this computer. Settings, vocabulary and saved phrases stay.

Screen frames are never saved. Murmur can see the screen: it captures the display where the front window is, including other windows on that display. Screen capture pauses while a password manager window (KeePass, KeePassXC, 1Password, Bitwarden, Dashlane, Enpass, LastPass, NordPass, Proton Pass, Keeper and similar apps), an app you listed under **Never capture these apps** (`excluded_apps` on the AI Writer page), or a Windows security prompt such as UAC or the sign-in screen is visible on the captured screen, and Murmur never reads or captures those windows. The **Clear screen memory** button on the AI Writer page erases the frames and caches at once. Frames stay in memory on this PC. Password fields (UI Automation `IsPassword`) are painted black in screenshots and screen frames before OCR, hashing or a vision model sees them. In local mode screen data never leaves this PC.

## What can leave this computer

No request is sent without a reason you can see. This is every case:

| When | What leaves the computer | Where it goes |
| --- | --- | --- |
| You download a local model | The model name only | Hugging Face or GitHub |
| Murmur checks for updates | Nothing about you or your audio | GitHub Releases |
| You dictate in local mode | Nothing | Nowhere |
| You dictate with a cloud speech provider you chose | That recording's audio | That provider |
| You write with a cloud, server, or CLI model you chose | The request and a summary of the window in front | That provider or tool |
| You ask a screen question with a cloud model | The frame of the display where the front window is, including other windows on that display, and your question | That provider |
| Frontier mode is on | The screen and your request, after you accept the consent step | The provider you chose |

The app shows the active provider on every page where it matters. Local mode sends nothing.

Settings → **What leaves this PC**, `GET /egress` and `murmur doctor` list the provider and the data that leave this computer right now. In local mode the list is empty.

## What the app refuses to write

- Murmur does not type into password fields. It checks the focused field before inserting text and stops with a clear message. It asks before typing into sign-in, username, card number, verification code and security code fields named in English, Portuguese, Spanish, French, German or Italian.
- Murmur never captures or reads password manager windows. Screen memory clears when one of those windows comes to the front or becomes visible on the captured screen, and a screen question about it is refused.
- Murmur asks before it types into sign-in and payment fields (username, login, verification code, card number, CVV, OTP, PIN), and before Enter in a message box.
- Keys, tokens, URL passwords, and typed field values are replaced with `[redacted]` or `[typed text]` in activity and task history and in logs.

## Screen and desktop actions

**Keep a short screen memory** is off until you allow it on Home, then keeps the last 30 frames of the display where the front window is, including other windows on that display, in memory only, never on disk. With screen memory off, Murmur captures the screen only when you ask a screen question. The AI Writer page and the Health check in Settings state clearly that Murmur can see the screen, that frames stay in memory on this PC, and that in local mode they never leave this PC; only a cloud screen question sends the image to the provider you chose. Desktop actions (clicking, typing, files and commands) stay off until you turn on **Let Murmur click and type in your apps**.

Every action passes the safety gate before it runs. Sending, deleting, buying or paying, entering credentials, quitting an app, and closing a window always ask first. If a confirmation is not answered within 60 seconds, nothing is done. Move the mouse to pause, press `Esc` to stop, or press `Esc` twice within 1 second to stop and hide Murmur from anywhere.

While a call app (Zoom, Teams, Slack, Discord, WebEx and similar) is in front, Murmur refuses voice orders so another voice on the call cannot drive it. Stop and pause always work. Turn **Refuse voice orders during a call** off on the AI Writer page to change this.

## Speed and fail state

Murmur measures real timings on this PC and shows them under **Speed on this PC** in Settings. When speech to text or the first AI word takes 3 seconds or more, Murmur says **Slow on this PC** on Home and on the model page, and suggests a smaller model. No timing shown there is an estimate.
