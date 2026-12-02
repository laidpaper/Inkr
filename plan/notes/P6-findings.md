# P6 findings

## 6.1–6.4 Ad blocking
- Wiring: ADR-007. `adblock` 0.13.6 without `single-thread` (so `Engine: Send + Sync`); `ureq` 3.5
  with `native-tls` and the system's certificate store.
- The page's own document is never refused: the request whose context is "document" and whose
  address is the one being navigated to. Other documents are asked about as sub-frames.
- Request interception uses `ICoreWebView2_22::AddWebResourceRequestedFilterWithRequestSourceKinds`
  (frames and workers too), falling back to `AddWebResourceRequestedFilter`.
- Element hiding: the site's own selectors as a style added at `ContentLoading`. Not done:
  scriptlets and `$redirect` (need uBlock's resource files), generic hiding by class/id, element
  hiding inside frames (→ `backlog.md`).
- Scripted runs never download lists: `INKR_FILTER_LISTS` names local files
  (`scripts/fixtures/filters.txt`).
- Test hook: `go <url>` navigates the active tab (typing is sometimes garbled on the hidden desktop).
