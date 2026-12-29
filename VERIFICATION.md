# Riko Flow verification

This is a development build. It is not a release certification.

## English preferences

The local Turbo Vulkan worker recognized Delhi Metro and Connaught Place, Los Angeles and Santa Monica, and Paddington and Leicester Square in three synthetic sentences with the matching regional hints. Fast and Careful both returned the expected words, allowing case differences. These fixtures used one US English SAPI voice. This checks terms, not real-world accent accuracy. No paid transcription service was used.

## Single-word regression

A Windows SAPI voice at rate +3 generated 16 separate English words at 16 kHz. Clips were cut close to the active audio, leaving 192 to 421 ms per clip. The original Turbo Vulkan worker repeated all 16 words with a generic vocabulary hint. With internal timestamps enabled, the new worker returned zero loops across both the tight cut and a second pass with 450 ms extra silence per clip.

In a separate pass through Silero and Turbo Vulkan, 15 of 16 words matched when numeral formatting was accepted. The model returned "fest" for "fast". Recognition times ranged from 242 to 410 ms on that run. The test excludes microphone startup, shortcut timing, and text insertion. No live voice recordings were used.

A separate Turbo Vulkan decoder check used synthesized single and double utterances of "hello" and "no" at voice rates 0, +3 and +5. The tight cut and variants with 300 ms of leading or trailing silence gave the expected word counts in all 36 cases. A unit test also injects a false double into the verifier to check correction, intentional repetition and the ordinary single-pass path.

The Rust suite uses the generated hello, go and stop fixtures under src-tauri/tests, including a forced exit of a test worker between words. It also checks queue order, repeat filtering and short gestures.

## Local speech benchmark

Windows SAPI generated hundred.wav from hundred.txt with 16 kHz mono PCM. The reference contains exactly 100 English words over 38.6 seconds. The engine uses Tiny English with a warm CPU backend. Recognition includes voice detection and basic cleanup. The test processes earlier phrases at pauses before timing the last segment. It does not measure microphone capture, cold model startup, queue contention during real-time speech, or network latency.

| Latest CPU regression suite | Final processing | Normalized word errors |
| --- | --- | --- |
| Original trailing pause | 11.3, 15.6, 13.1 ms | 0 / 100 each |
| Trailing silence removed | 852.9, 1268.2, 1308.5 ms | 0 / 100 each |

A previous immediate-stop run measured 127–184 ms. Results vary with load. Word error rate uses edit distance after lowercasing and trimming punctuation from word boundaries. One synthesized voice cannot establish general accuracy.

## 100-word Windows insertion

The final successful self-test decoded the same recording with trailing silence removed. The clock starts after earlier phrases have finished. The app targets its own WebView2 textarea with Unicode SendInput and verifies the complete text through UI Automation.

| Event | Cumulative time |
| --- | ---: |
| Final phrase recognition and cleanup | 65.7 ms |
| Input dispatch returned | 441.5 ms |
| All 100 words observed in the field | 1,657.1 ms |

The uppercase selection replacement passed and the clipboard sequence number did not change. Another successful run took 2,023 ms. Some repeat runs canceled when the target changed. Readback includes selection and polling overhead. This is not a measurement of first-character paint. A 100 ms word-to-screen guarantee has not been achieved.

## Hold-to-talk release

The Windows HUD regression test simulated three releases and checked the native visibility flag. The release-to-hidden measurements were 3.27 ms, 2.37 ms and 5.90 ms. These timings exclude the physical keyboard and microphone drivers. Tests also cover key order, repeated holds, double-taps, third-key cancellation and quiet speech.

## Coverage and gaps

- Strict TypeScript and Vite production build, Clippy with warnings denied, 31 Rust tests passed. The overlay foreground check and in-app input benchmark were run on a previous build. The GNU linker emitted a duplicate manifest warning.
- No live microphone, loopback meeting, paid API, Ollama, optional Turbo download, extended memory soak, Bluetooth disconnect, physical suspend or elevated-editor test was performed.
- The app uses only Ctrl + Win with automatic shortcut registration and on-demand microphone capture. It lacks the full onboarding wizard, configurable shortcuts, global undo and restyle, history audio replay, provider price estimates and per-stage charts. The Rust undo helper requires a matching selection.
- Local cleanup uses limited rules. Cloud cleanup is optional. The meeting summary is extractive and action owners are not independently inferred. Local meetings use the bundled English model. The local worker uses prompt hints on clips of at least 1.1 seconds. Project hints come from modified and untracked Git files.
- Use a single instance. Monitor the preview when switching fields. Unicode typing is not atomic across applications. No clipboard swap is performed. The code is Windows-specific. The app has not been benchmarked against Wispr Flow.




