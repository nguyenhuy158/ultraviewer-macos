# UltraViewer client for macOS

An experimental Rust viewer for attended connections to Windows computers running UltraViewer. The Mac asks for the partner ID and masks the session password. Windows interoperability is being tested in [the feature and UI checklist](https://github.com/nguyenhuy158/ultraviewer-macos/issues/1).

With Rust and Xcode Command Line Tools installed on macOS, run:

```sh
git submodule update --init
cargo run --locked
```

When prompted, complete the UltraViewer security check in its separate window. The answer stays in memory for one registration retry.

The window and protocol implementation come from a pinned revision of [MacViewer's Rust viewer](https://github.com/DeanOpen/MacViewer/tree/04873b5994981a989eb52dc19dc8a746e562eb91/LinuxViewer). Its viewer enables clipboard sharing when connected. Review upstream third-party notices before redistributing built binaries, which embed a vendor screen dictionary.
