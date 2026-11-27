# Performance notes

## Release binary size (`target/release/vbrowser.exe`, fat LTO, strip, panic=abort)
| When | Bytes | MiB | Notes |
|---|---|---|---|
| End of P0 | 6,318,080 | 6.0 | one window + one WebView2 page, placeholder bar |
| After P1 + fonts | 12,079,104 | 11.5 | tab strip, toolbar, omnibox (gpui-component `Input`), Lucide SVG assets, Inter + Newsreader |

- **Fonts alone:** the two variable TTFs embedded with `include_bytes!` are 876,576 (Inter) +
  451,664 (Newsreader) = **1,328,240 bytes (~1.27 MiB)**, matching the 1–1.5 MB estimate in
  `PD.2`. The rest of the P0→P1 growth (~4.4 MiB) is GPUI/gpui-component code pulled in by the
  UI (text input, theme, SVG rendering) — not measured per-feature.
- Budget: the design spec treats 20 MB as the ceiling; we are at ~58% of it.
- Not measured yet (P4): startup time, memory, per-tab cost. Disabling GPUI's DirectComposition
  (needed for the page to be visible, see `P0-findings.md`) may affect compositing cost.
