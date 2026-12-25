# Troubleshooting

## SmartScreen shows a warning

Release installers are signed when the signing secrets are configured. If the installer is unsigned, Windows SmartScreen can show a warning; choose **More info → Run anyway**. Verify the file with `SHA256SUMS.txt` from the same release.

## The mic is not detected

1. Open **Settings → Health check** in Murmur. It shows the real state of the engine, model, and microphone.
2. Check Windows **Settings → Privacy & security → Microphone** and allow Murmur.
3. Pick the right input device in Murmur, then in Windows sound settings.

## Nothing is transcribed

- Confirm a voice model is installed on the Dictation page. One model is enough.
- Speak close to the mic, in a quiet room. The island shows **Listening...** while it records.
- Murmur detects the spoken language on its own, including mixed languages in one sentence. On the Dictation page, **Main language** is only the fallback for cleanup and AI Writer.
- Make sure the installed voice model supports the language. Parakeet v3 declares pt-PT, en, es, fr, de and it (pt-PT validated); Whisper base and WhisperX detect the language from the audio.

## Text lands in the wrong app

Murmur inserts into the focused window. Focus the field you want, then dictate. If focus changed, the draft waits in the companion card when **Show me the draft before it lands** is on.

## Paste does not work in an app

Some apps block paste. Switch the insert method to **Type** on the Dictation page.

## AI Writer or Murmur does nothing

- Check the provider on the AI Writer page: local GGUF, Ollama/LM Studio/LocalAI, a cloud API key, or a CLI agent.
- For local servers, make sure Ollama, LM Studio, or LocalAI is running and the address matches.
- For a CLI agent, make sure the command (`claude`, `codex`, `opencode`, `kilocode`, `gemini`) is installed and on your PATH.

## The companion says “Waiting for you” after I stop speaking

The card opens for attention only after a real error or a task pause. Murmur’s own companion window no longer counts as a window change, and typing alone no longer pauses the watcher. If the card is open from an earlier pause, say **Continue**, press **Confirm**, or start a new order.

## The app does not start

- Make sure the WebView2 Runtime is installed. Windows 11 includes it. On Windows 10, install it from Microsoft.
- Run `target/debug/dictate.exe app` from a source build to see the error in the terminal.
- Check **Settings → Health check** for what is missing.

## Uninstall

Uninstall Murmur from Windows **Settings → Apps**. Your local data stays in `%APPDATA%\murmur` until you delete that folder.

## Portable mode

Place a file named `dictate.portable` beside the executable. Murmur then stores data in `dictate-data` beside it instead of `%APPDATA%\murmur`.
