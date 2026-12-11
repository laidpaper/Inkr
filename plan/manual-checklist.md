# Manual checklist

Everything the smoke scripts cannot check, gathered from the phase files and `notes/` (P9 task
9.1). Work it on the **installed** release build (a hand-run Build of master, then
`InkrSetup.exe`), on a real screen with a real keyboard and mouse. Write `ok`, or a short note and
the issue number, in the Result column, and the date and build at the top of `notes/P9-findings.md`.

## Install and Windows integration (P8)
| # | Check | Steps | Result |
|---|---|---|---|
| 1 | Fresh install | New Windows user account. Run `InkrSetup.exe` (SmartScreen: "More info", "Run anyway"). Inkr starts at the end; it is in the Start menu; installed under `%LOCALAPPDATA%\Programs\Inkr` without an administrator prompt. | |
| 1b | Runtime missing | On a Windows 10 machine (or VM) without the WebView2 Runtime: the installer downloads and installs it, then Inkr starts and shows pages. With the network off: the installer says it could not download, installs anyway, and Inkr's first start explains how to get the runtime. | |
| 2 | Default browser | Settings → General → "Make default" opens Windows Default apps; Inkr is listed and can be chosen for http, https, .htm and .html. | |
| 3 | Links from other apps | With Inkr running, click a link in another app (e.g. Mail, a PDF reader) and run `start https://example.com` in a terminal: each opens as a new tab in the running window, which comes to the front. | |
| 4 | Address on the command line | With Inkr closed, `inkr.exe https://example.com` starts it on that page. | |
| 5 | Upgrade | Install a newer build over the old one while Inkr runs: Inkr is closed, replaced, and profiles, tabs and settings are kept. | |
| 6 | Uninstall, keep data | Uninstall from Windows Settings, answer **No** to deleting data: program folder, Start-menu shortcut and the registry keys (`HKCU\Software\Classes\InkrHTML`, `HKCU\Software\Clients\StartMenuInternet\Inkr`, the `Inkr` value in `HKCU\Software\RegisteredApplications`) are gone; `%LOCALAPPDATA%\Inkr` stays. | |
| 7 | Uninstall, delete data | Reinstall, uninstall, answer **Yes**: `%LOCALAPPDATA%\Inkr` is gone too. | |
| 8 | Snap layouts | Windows 11: hover the maximize button; the snap-layout panel appears. | |

## Graphics acceleration (ADR-013)
| # | Check | Steps | Result |
|---|---|---|---|
| 9 | Default on the Intel UHD 630 machine | New profile: Settings → Performance shows acceleration **off**; the log has the adapter list; no monitor freeze at start. | |
| 10 | Default on another graphics card | New profile on a non-Intel or newer card: acceleration **on**. | |
| 11 | Restart notice | Flip the switch: "Restart Inkr to apply" shows; after a restart it is gone and the setting is in effect. | |
| 12 | Private window after a change | Flip the switch without restarting, open a private window: it opens (the engine retries with the running process's switches). | |
| 13 | Crash fallback | With acceleration on, kill the GPU process (`msedgewebview2.exe --type=gpu-process`) three times within ten minutes: the setting turns off and a notice bar says so. | |

## Look and display (PD, P1)
| # | Check | Steps | Result |
|---|---|---|---|
| 14 | Live light/dark | Switch Windows between light and dark mode while Inkr runs: Paper and Ink themes follow at once (Theme setting on "System"). | |
| 15 | Display scale | 125% and 150% scale: title bar, tabs, icons crisp and aligned; the page fills the content area with no gap or overlap. | |
| 16 | Window handling | Drag by the tab strip, double-click to maximize, resize from every edge, move between monitors with different scales. | |

## Tabs and keyboard (P2, P3)
| # | Check | Steps | Result |
|---|---|---|---|
| 17 | Shortcuts with the page focused | Click into a text field on a page, then: Ctrl+T, Ctrl+W, Ctrl+Shift+T (reopens with its address), Ctrl+L (address selected), Ctrl+Tab, F5, Alt+Left. | |
| 18 | Typing stays the page's | In the same field, Ctrl+C / Ctrl+V / Ctrl+A / Ctrl+Z work on the text. | |
| 19 | Link click | A real click on a `target=_blank` link opens a new tab. | |
| 20 | Zoom | Ctrl+wheel and Ctrl+plus/minus/0 change zoom; the badge follows; the level is kept per site. | |
| 21 | Find | Ctrl+F on a long article: matches highlighted, Enter/Shift+Enter step through them. | |
| 22 | Fullscreen | F11 fills the screen and back; a YouTube video's fullscreen enters and exits cleanly. | |
| 23 | Menus when maximized | Browser menu, tab menu and address-bar suggestions open in the right place with the window maximized. | |
| 24 | DevTools | F12 opens DevTools for the tab. | |

## Performance and lifecycle (P4)
| # | Check | Steps | Result |
|---|---|---|---|
| 25 | Audio tab | Play music in a background tab for 20 minutes: it keeps playing and is never suspended. | |
| 26 | Many restored tabs | Quit with 50 tabs open, start again: the window is usable at once and only the active tab loads. | |

## Privacy and downloads (P6, P7)
| # | Check | Steps | Result |
|---|---|---|---|
| 27 | Blocking on real sites | Browse a few news and video sites with blocking on: ads gone, nothing on the page broken; video ads inside players noted. | |
| 28 | Camera and microphone | A site asking for the real camera and microphone (e.g. a video-call test page): the permission bar asks, the answer is remembered, the device works. | |
| 29 | Notification toast | Allow notifications on a test page and trigger one: Windows shows the toast. | |
| 30 | Failed download | Start a large download, cut the network midway, reconnect, resume from the download page. | |

## Downloads (P9)
| # | Check | Steps | Result |
|---|---|---|---|
| 32 | Close while downloading | Start a large download, close the window: a dialog asks; "Keep downloading" leaves the window open and the download going; closing again and "Close and cancel" closes it and the download shows as cancelled at the next start. | |
| 33 | `target=_blank` download | Click a link with `target="_blank"` to a file (e.g. a release asset on GitHub): the download starts and no empty tab is left; the page with the link is in front. | |

## Crash reports (P9)
| # | Check | Steps | Result |
|---|---|---|---|
| 31 | Minidump | Debug build: `$env:INKR_CRASH="access-violation"; cargo run -p app`. The process dies at once and `%LOCALAPPDATA%\Inkr\crashes` has a new `crash-…-<pid>.dmp` that opens in WinDbg or Visual Studio with the faulting line in `crash_for_test`. The next start logs "newest crash dump". | |

## Updates (P9, ADR-014)
| # | Check | Steps | Result |
|---|---|---|---|
| 34 | Update end to end | Install release `v0.1.0`. Release `v0.1.1` (raise the version, add a changelog section, hand-run Build with "release"). Start the installed 0.1.0 with a day since the last check (or Settings → "Check now"): the bar says "Inkr 0.1.1 is ready to install"; "Restart to update" closes Inkr, installs quietly and starts 0.1.1 with all windows and tabs back. | |
| 35 | Not installed | Run a downloaded plain `inkr.exe` 0.1.0 with 0.1.1 out: the bar says "Inkr 0.1.1 is out"; "Download page" opens the release page in a tab. | |
| 36 | Switched off | Turn "Check for updates daily" off: "Check now" still works, and no request goes out at start (the log has no "update check" line). | |
