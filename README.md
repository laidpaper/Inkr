# Inkr

A small, fast web browser for Windows: its own interface drawn with
[GPUI](https://www.gpui.rs/), pages shown by Microsoft's WebView2, written in Rust.

![Inkr's settings page](assets/screenshots/settings.png)

## What it does
- Tabs, windows, profiles and private windows; session restore.
- Address bar with suggestions, history, bookmarks, find in page, zoom per site.
- Ad and tracker blocking built in (EasyList, EasyPrivacy, uBlock Origin's lists and scriptlets),
  with a per-site switch; browser extensions from a folder or `.zip`.
- Its own downloads, permission questions, certificate warning, sign-in form and popup blocker.
- Background tabs are suspended and unloaded to save memory.
- Light and dark "Paper & Ink" themes; a settings page (Ctrl+,).

What it sends and keeps is described in [PRIVACY.md](PRIVACY.md).

## Requirements
- Windows 10 or 11, 64-bit.
- The Microsoft Edge WebView2 Runtime (part of Windows 11).

## Build
Rust (stable) with the MSVC toolchain and a Windows SDK.

```powershell
cargo run -p app
```

```powershell
cargo build --release
```

The program is `target\release\inkr.exe`.

### Installer
With [Inno Setup 6](https://jrsoftware.org/isinfo.php) installed, after a release build:

```powershell
iscc installer\inkr.iss
```

The installer (`target\installer\`) installs for the current user, registers Inkr as a browser
that Windows' *Default apps* page can offer, and is not code-signed.

### Builds on GitHub
The *Build* workflow runs when started: on the repository's **Actions** tab, or

```powershell
gh workflow run build.yml
```

It tests and builds the program and the installer, and keeps both with the run. A build of
`master` also replaces the `latest-build` release, whose links
(`releases/download/latest-build/InkrSetup.exe` and `.../inkr.exe`) always give the newest `master`
build to people who can see the repository. A build of another branch never replaces it:

```powershell
gh workflow run build.yml --ref fix/some-branch
```

Every build also keeps a `SHA256SUMS` file. To publish a version, raise `version` in `Cargo.toml`,
add its section to [CHANGELOG.md](CHANGELOG.md), merge to `master`, then:

```powershell
gh workflow run build.yml -f release=true
```

This creates the release `v<version>` with that section as its notes. It stops if the release
exists already or the changelog has no section for the version.

### Not code-signed
Builds are not signed for now, so Windows SmartScreen warns the first time the installer or
`inkr.exe` runs: choose **More info**, then **Run anyway**.

### Command line
`inkr.exe [--profile <id>] [--private] [address or file ...]`. A start of a profile that is
already running hands its addresses to it.

## Development
```powershell
cargo test --workspace
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

End-to-end scripts live in `scripts\`. They drive the app with window messages on a hidden
desktop, never the real mouse or keyboard:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p8-smoke
```

The plan, decisions and findings are in [`plan/`](plan/README.md).
