# Security policy

## Reporting a vulnerability

Please do not open a public issue. Use **Security → Report a vulnerability** on the GitHub repository. Include the steps to reproduce, the affected commit and the impact. Never include real API keys, transcripts or recordings.

Only the latest commit on `main` is supported.

## What the app protects

- API keys are kept in Windows Credential Manager, never in the database. Changing the custom endpoint to another server deletes the saved custom key.
- Remote requests require HTTPS, ignore system proxies and do not follow redirects. Plain HTTP is allowed only to 127.0.0.1.
- Privacy rules can force local processing or block capture. An unknown target is not captured.
- Backend commands are accepted only from the main window. The web view runs under a restrictive content security policy.
- Dictated text cannot contain control or bidirectional override characters, and line breaks are not typed into known terminals.
- Downloaded runtime files and models are checked against pinned SHA-256 digests.

## Known limits

- The history database is not encrypted. Anyone with access to your Windows account can read it. Use **Delete all** to erase saved text.
- Privacy rules match the executable name and window title only.
- Terminals built into editors cannot be told apart from the editor itself.
- Builds are not code signed.
- Distribute release builds (`npm run tauri -- build`). Development builds contain test switches such as `--verify-input`.
