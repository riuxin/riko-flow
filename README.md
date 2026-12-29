# Riko Flow

Riko Flow is a Windows voice dictation app. Hold **Ctrl + Win** to speak into the active text field. Releasing either key stops microphone capture and hides the dark blue waveform. Recognition finishes locally with Whisper on Vulkan or CPU by default.

The desktop app combines Tauri 2, Rust, React 19 and SQLite. It includes per-app privacy rules, searchable local history, voice snippets, optional cloud providers and a separate meeting recorder.

For a first build, follow [Build from source](#build-from-source). See [verification and limitations](VERIFICATION.md) for test results and known gaps.

## Open the portable build

Keep the executable, WebView2Loader.dll and resources directory together. Launch Riko Flow.exe. WebView2 and the Microsoft Visual C++ x64 runtime must be available. The portable build uses Cargo's development profile and embeds the production React assets. It is unsigned.

1. Open Riko Flow and wait for **Ready**. The shortcut is enabled automatically after engine warm-up. No microphone input is opened while idle.
2. Click an editable field, hold Ctrl + Win, wait for the small dark blue waveform, and speak. Release either key to hide the waveform immediately. Release both keys to allow insertion into the original field. Processing continues in the background. Check the main window for errors. Riko Flow previews text in its own window. Double-tapping never starts hands-free recording.
3. Choose Pause shortcut to suspend dictation. Closing the main window keeps Riko Flow in the system tray. Left-click its icon or reopen from Start to restore the window. Right-click its icon and choose Quit Riko Flow to exit.

## English dictation

Open Vocabulary and choose English speech. Mixed English uses Delhi, Los Angeles and London terms together. Choose India, United States or Britain for a focused vocabulary, or Personal only to skip regional hints. Local Whisper uses English with vocabulary prompts. These are not separate city accent models. If you have already configured Deepgram, selecting a region also selects its English locale. No cloud service is enabled by these preferences.

When using Turbo, set the language to en in Engines for English rules. Regional settings apply on the next hold. Fast is the default local decoder. Careful uses three beam search candidates for clips of at least 1.1 seconds and can increase latency and memory use.

Ordinary English dictation defaults to Commas only. This removes sentence-ending punctuation and converts pauses to commas when appropriate. Final period adds one at the end. Original keeps the recognizer or editor punctuation. Formatting preserves common technical tokens such as decimals and email addresses. Local agreement fixes are limited. Optional spelling rules cover common words and give personal vocabulary priority. Raw and code styles bypass this formatting. Shortcuts expanded as snippets retain their saved text.

## Single words and consecutive holds

Hold Ctrl + Win until the waveform appears. The shortcut now waits 50 ms before requesting the microphone. Windows audio startup takes additional time. Release either key to end capture. Very brief taps under 125 ms are discarded. Release both keys so the app can type.

Local clips under 2.5 seconds use Whisper's internal timing to stop at word boundaries. Clips under 1.1 seconds omit the vocabulary prompt to reduce invented text. Dictionary spelling and alias cleanup still apply in normal style. For clips under two seconds that produce two identical words, Riko Flow checks the same audio again with a short leading silence and no vocabulary prompt. This adds a second decoding pass only for suspected pairs. A fallback check collapses short single-word loops and rejects suspicious repeated phrases. Intentional rapid repetition can also trigger that check.

You can start another hold while one result is processing. Two pending results are the limit. If the previous result is ready while modifiers stay down for more than 750 ms, insertion can be blocked. Check the latest preview before retrying. A disconnected speech process gets one retry with the same audio before insertion.

## Personal vocabulary and fast dictation

Each Windows account has its own vocabulary. Add names and terminology in Vocabulary or save a correction under Phonetic aliases. With history enabled, Teach alias also saves a correction. Select just the misheard words. Dictation reloads changes on each hold. Local Whisper gets a short hint from dictionary entries and correction targets of up to four words, with a 320-byte budget. Aliases still apply during cleanup even when they do not fit the hint. Raw style skips those replacements. The model weights stay unchanged.

Local English rules tidy sentence starts, first-person contractions and punctuation spacing in default and professional styles. Set the language to English when using Turbo to enable these rules. Use raw style to preserve the recognizer's own wording. Review important names and numbers.

Local dictation waits for at least eight seconds and a half-second quiet tail before splitting at a pause. Tiny shows partial previews. Turbo skips those previews to prioritize the final transcript. Final recognition uses the buffered speech, including the last audio queued at release. Rebuild both native workers with the app when upgrading.

The status reports the time from hotkey release through dispatch. The target application may take additional time to render. Short phrases can change while recognition is running. Pauses let the worker process earlier phrases before release. The app does not type each partial hypothesis into other applications.

## Privacy and storage

Local recognition and rules are the defaults. The microphone opens for each dictation or meeting. Wait for the waveform before speaking because there is no idle pre-roll. A preview stays visible until replaced or the app closes. Saving history is off by default. Enabling history saves text, not audio, in the local SQLite database under %LOCALAPPDATA%\dev.rikoflow.voice. Turning history off leaves previous records in place. The database is not encrypted. API keys use Windows Credential Manager under Riko Flow.

Cloud STT transmits audio and vocabulary. Cloud editing can send the transcript, selection, surrounding text, and vocabulary. Pause the shortcut before changing settings. Rules use executable and title substrings. They cannot detect sensitive domains hidden from the window title. Add rules for sensitive apps and pause the shortcut before entering private data. A local rule prevents both cloud stages. A private rule also disables history. Explicit copy and export actions still work.

Use Groq, Deepgram or OpenAI with your own keys. Custom endpoints require an HTTPS base URL including the API version, a saved key and appropriate model names. Ollama uses its local OpenAI-compatible service at 127.0.0.1 port 11434. Supply an installed model name. Selecting a remote service may incur fees.

## Engines and meetings

The portable folder contains Whisper Tiny English, Silero VAD, ONNX Runtime, and CPU and Vulkan workers. The optional verified Turbo Q5 download enables language selection and translation. Pause and re-enable the shortcut after model changes. The local worker uses whisper.cpp model files. Arbitrary GGUF files are unsupported. GPU selection prefers a discrete Vulkan device. No Vulkan SDK is needed to run. Install a graphics driver that supports Vulkan or set RIKO_CPU=1 before starting. Set RIKO_GPU to override the Vulkan adapter index.

Set RIKO_PROJECT to the absolute path of a trusted Git working tree to extract modified and untracked filenames and symbols at the start of IDE dictations. These hints can be included in cloud requests. Leave it unset for confidential code.

For meetings, obtain permission from everyone, pause the shortcut, and choose Start recording. Stop to process the last chunk. The local English model processes mic and speaker tracks separately. Notes use opening transcript excerpts and keyword matching. Check decisions and owners against the transcript. Markdown exports go to Documents\Riko Flow. Avoid changing audio devices during a meeting.

## Build from source

Use Windows x64, current Node.js and npm, Rust stable, WebView2 and a full MinGW-w64 x64 toolchain including gcc.exe, windres and dlltool. Run PowerShell from the repository root. The setup script verifies SHA-256 digests for the pinned dependencies and builds the CPU and Vulkan speech workers. Run it once before building. Quit the app first if updating runtime files.

    .\setup-runtime.ps1
    npm ci
    npm run build
    cargo check --manifest-path src-tauri/Cargo.toml
    cargo test --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol -- --test-threads=1 --nocapture
    npm run tauri -- dev
    npm run tauri -- build

With pnpm installed you can also use pnpm tauri dev and pnpm tauri build. Stop development mode before building. For an unpackaged binary with embedded assets run the following command after npm run build.

    cargo build --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol

The native worker binaries are generated locally. To rebuild just the workers from src-tauri with the GCC toolchain use the following commands.

    gcc -O3 native/worker.c resources/whisper.dll resources/ggml.dll -o resources/riko-worker.exe
    gcc -O3 native/gpu.c resources/vulkan/whisper.dll resources/vulkan/ggml-whisper.dll resources/vulkan/ggml-base-whisper.dll -o resources/vulkan/riko-worker.exe

## Troubleshooting

- If the mic fails, check Windows microphone permissions and default device. Wait for reconnect or pause and re-enable. Interrupted audio may be lost.
- If typing is blocked, try a standard non-elevated editor. Focus changes and inaccessible controls can cancel insertion. Review the preview before retrying. The Unicode injector does not replace the clipboard. Some targets cannot accept long Unicode input reliably.
- Only Ctrl + Win triggers dictation. F8 and F9 remain available to other applications.
- For the 100-word regression test, run cargo test from src-tauri with the filter hundred_words and -- --nocapture. The fixture uses synthetic English speech. The separate --verify-input debug argument focuses Riko Flow, types the fixture into its own text box and verifies the selection and clipboard sequence. Leave the app focused until it exits.





