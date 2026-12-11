# What Inkr sends, and what it keeps

**Inkr itself sends no telemetry:** no usage statistics, no crash reports, no identifiers.

## Connections made on your behalf
- **The pages you visit**, and whatever they load.
- **Searches** typed in the address bar go to DuckDuckGo.
- **Filter lists** for ad and tracker blocking: EasyList and EasyPrivacy from `easylist.to`, and
  uBlock Origin's `filters.txt` and `quick-fixes.txt` from GitHub, on the first start and again
  when they are a week old.
- **uBlock Origin's scriptlets**, from one fixed release on GitHub, once. These are small programs
  that run inside pages the lists name, to defeat ads and trackers there.
- **Updates**: once a day, a request to GitHub for the newest Inkr release
  (`api.github.com/repos/laidpaper/Inkr/releases/latest`). If there is a newer one, an installed
  Inkr downloads its installer and checksums from GitHub. Turn it off in Settings → General →
  "Check for updates daily".

  Nothing about you or your browsing is part of these requests.

## Extensions
Inkr adds only the extensions you choose from your own disk, and never downloads or updates one.
An extension can read and change the pages you visit, and may make connections of its own.

## The web engine
Pages are shown by Microsoft's WebView2 runtime. It keeps Microsoft Defender SmartScreen on (it
checks addresses against known harmful sites), and what the runtime itself reports to Microsoft
follows your Windows diagnostic data settings.

## What is kept on your computer
In `%LOCALAPPDATA%\Inkr`: per profile, history, bookmarks, the open tabs, per-site settings and the
web engine's cookies and caches; shared, the filter lists, logs, crash reports and downloaded updates. Ctrl+Shift+Delete clears
history, cookies and caches. A private window writes no history, tabs or site settings, and its
cookies are gone when it closes; bookmarks you add there are kept.
