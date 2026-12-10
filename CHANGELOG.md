# Changelog

Each version's section becomes the notes of its GitHub release: the Build workflow, started by hand
with "release" ticked on `master`, publishes `v<version>` from the version in `Cargo.toml` and the
section headed `## <version>` below. Raise the version and add its section before releasing.

## Unreleased

## 0.1.0

The first release.

- Tabs, windows, profiles and private windows; session restore.
- Address bar with suggestions, history, bookmarks, find in page, zoom per site.
- Ad and tracker blocking built in (EasyList, EasyPrivacy, uBlock Origin's lists and scriptlets),
  with a per-site switch; browser extensions from a folder or `.zip`.
- Its own downloads, permission questions, certificate warning, sign-in form and popup blocker.
- Background tabs are suspended and unloaded to save memory.
- Light and dark "Paper & Ink" themes; a settings page (Ctrl+,).
- Graphics acceleration can be switched off, and is off by default on Intel graphics cards known
  to freeze a monitor.
- Installs for the current user without administrator rights and can be chosen as the default
  browser.
