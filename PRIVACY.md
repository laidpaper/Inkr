# What Inkr sends, and what it keeps

**Inkr itself sends no telemetry:** no usage statistics, no crash reports, no identifiers.

## Connections made on your behalf
- **The pages you visit**, and whatever they load.
- **Searches** typed in the address bar go to DuckDuckGo.
- **Filter lists** for ad and tracker blocking: EasyList and EasyPrivacy are downloaded from
  `easylist.to` on the first start and again when they are a week old. Nothing about you or your
  browsing is part of that request.

## The web engine
Pages are shown by Microsoft's WebView2 runtime. It keeps Microsoft Defender SmartScreen on (it
checks addresses against known harmful sites), and what the runtime itself reports to Microsoft
follows your Windows diagnostic data settings.

## What is kept on your computer
In `%LOCALAPPDATA%\Inkr`: per profile, history, bookmarks, the open tabs, per-site settings and the
web engine's cookies and caches; shared, the filter lists and logs. Ctrl+Shift+Delete clears
history, cookies and caches. A private window writes no history, tabs or site settings, and its
cookies are gone when it closes; bookmarks you add there are kept.
