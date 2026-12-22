# Contributing

1. Follow [Build from source](README.md#build-from-source). Run `setup-runtime.ps1` first.
2. Make your change on a branch and add a test for new behaviour.
3. Before opening a pull request, run:

       npm run build
       cargo fmt --manifest-path src-tauri/Cargo.toml --check
       cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
       cargo test --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol -- --test-threads=1

Do not commit API keys, recordings, transcripts, databases or model files.

Security problems go through [SECURITY.md](SECURITY.md), not public issues.
