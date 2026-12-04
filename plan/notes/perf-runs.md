# Performance runs (`scripts/perf-run.ps1`)

| Label | Tabs | App WS MB | App private MB | Engine WS MB | Engine private MB | Engine procs | Startup ms | Worst tab-switch UI ms |
|---|---|---|---|---|---|---|---|---|
| baseline | 1 | 66 | 89 | 331 | 176 | 6 | 437.4 |  |
| baseline | 10 | 67 | 88 | 900 | 480 | 15 | 419.7 | 8.4 |
| baseline | 50 | 73 | 95 | 3,335 | 1,734 | 55 | 430.4 | 14.4 |
| lifecycle (4.2-4.3) | 10 | 68 | 90 | 520 | 445 | 15 | 428.5 | 12.8 |
| lifecycle (4.2-4.3) | 50 | 73 | 96 | 360 | 458 | 15 | 434.6 | 13.5 |
| 10 tabs, lifecycle off, no flags | 10 | 68 | 90 | 861 | 451 | 15 | 437.6 | 10.4 |
| 10 tabs, lifecycle off, --disable-background-networking | 10 | 68 | 90 | 865 | 449 | 15 | 464.1 | 10.9 |
| 10 tabs, lifecycle off, --renderer-process-limit=4 | 10 | 67 | 89 | 856 | 450 | 15 | 435.5 | 12 |
| 10 tabs, lifecycle off, no flags (repeat) | 10 | 68 | 89 | 866 | 457 | 15 | 436.9 | 14.4 |
| 20 tabs, 20 min idle | 20 | 67 | 91 | 341 | 174 | 6 | 439.8 | 23.6 |
| P8 1 tab(s), hidden desktop | 1 | 73 | 88 | 321 | 174 | 6 | 485.4 |  |
| P8 10 tab(s), hidden desktop | 10 | 74 | 88 | 905 | 487 | 15 | 439 | 6.9 |
