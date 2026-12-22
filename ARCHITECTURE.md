# Riko Flow | desktop architecture

The React 19 view in src/ uses typed Tauri IPC. Rust owns every side effect.
The following contracts describe the target design. A successful build alone
does not establish microphone, inference or injection readiness.

## Project map

| src-tauri/src module | Responsibility |
| --- | --- |
| audio | Device lifetime, bounded PCM queue, denoising, pre-roll and speech segmentation |
| os_hooks | Native key edges, hold and release recognition and session state |
| context | Foreground identity and optional UI Automation snapshot |
| stt | Speech to text with language and vocabulary hints |
| llm | Structured cleanup or selected-text edit |
| injector | Validate target, replace selection and return undo receipt |
| db | Single SQLite writer, migrations, search and latency records |
| models | Engine identity, execution location and model lifecycle |
| meetings | Timestamped mic and loopback segments |

## Session lifecycle

The global hook tracks both left and right Ctrl and Windows keys while the shortcut is enabled. After a 120 ms grace period, a valid hold opens the microphone and shows the indicator. A third key cancels the gesture. Taps shorter than 200 ms are discarded.

On release of either modifier the capture loop detaches the microphone, hides the indicator using Win32, and drops the stream before dispatching the buffered audio for processing. Physical key state provides a fallback if the hook misses a release. The meeting recorder has a separate lifetime and requires an explicit start and stop.

The worker checks policy and foreground identity before recognition and again before insertion. Errors appear in the main window. Double-tapping does not start recording.

## Execution and safety

The device callback only converts samples and pushes into a bounded single-producer
queue. The consumer owns resampling, recurrent model state and the rolling buffer.
Overflow must invalidate a recording. Keyboard callbacks post edges and return.
A dedicated message loop owns the hook. Keep COM objects on their owning thread.
Send owned snapshots across thread boundaries. No mutex guard spans an await.
CPU inference runs on a blocking worker. Serialize injection and check ownership
before restoring clipboard contents. The HUD receives levels and state only.

Resolve privacy before reading text or routing either inference stage. A denied
target cancels capture. Unknown identity fails closed. Local-only sessions must
exclude all remote transports and fallback paths. Zero retention skips persistence,
audio replay and content logs. Apply aliases before cleanup. Require a parsed
cleaned_text field and treat spoken words as data. Expand private snippets locally
after cleanup to keep clipboard contents out of provider requests.

## Latency targets

For a short warm dictation, target 20 ms trim, 280 ms recognition, 150 ms cleanup,
and 40 ms injection, leaving 10 ms for dispatch in a 500 ms budget. Measure from
release through insertion with a monotonic clock. Track cold starts separately.
These are design targets, not benchmark results. Aim for a first HUD update within
one 16.7 ms display frame and interpolate between level events.


