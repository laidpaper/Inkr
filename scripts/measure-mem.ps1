# Memory of V-Browser: our process (vbrowser.exe) and the engine (the msedgewebview2.exe processes
# using this app's profile folder), as a table. Read-only: it only looks at process counters.
#
#   powershell -ExecutionPolicy Bypass -File scripts\measure-mem.ps1
#
# "Working set" is what Task Manager calls memory (shared pages are counted in every process that
# maps them, so the engine total is an upper bound); "private" is memory only that process uses.
# Also usable from other scripts: `. scripts\measure-mem.ps1; Get-MemorySnapshot`.
function Get-MemorySnapshot([int]$AppId = 0) {
  $apps = @(Get-Process vbrowser -ErrorAction SilentlyContinue | Where-Object { $AppId -eq 0 -or $_.Id -eq $AppId })
  # The engine's processes are told apart from other WebView2 apps by the profile folder.
  $engine = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -match 'VBrowser' })
  $rows = @()
  foreach ($p in $apps) {
    $rows += [pscustomobject]@{ Group = "app"; Id = $p.Id; Kind = "vbrowser"; WorkingSetMB = $p.WorkingSet64 / 1MB; PrivateMB = $p.PrivateMemorySize64 / 1MB }
  }
  foreach ($e in $engine) {
    $p = Get-Process -Id $e.ProcessId -ErrorAction SilentlyContinue
    if (-not $p) { continue }
    $kind = if ($e.CommandLine -match '--type=([\w-]+)') { $Matches[1] } else { "browser" }
    $rows += [pscustomobject]@{ Group = "engine"; Id = $p.Id; Kind = $kind; WorkingSetMB = $p.WorkingSet64 / 1MB; PrivateMB = $p.PrivateMemorySize64 / 1MB }
  }
  return $rows
}

function Show-MemorySnapshot($rows) {
  $rows | Group-Object Group, Kind | ForEach-Object {
    [pscustomobject]@{
      Group = $_.Group[0].Group; Kind = $_.Group[0].Kind; Count = $_.Count
      WorkingSetMB = [math]::Round(($_.Group | Measure-Object WorkingSetMB -Sum).Sum, 1)
      PrivateMB = [math]::Round(($_.Group | Measure-Object PrivateMB -Sum).Sum, 1)
    }
  } | Sort-Object Group, @{ Expression = "WorkingSetMB"; Descending = $true } | Format-Table -AutoSize
  foreach ($g in "app", "engine") {
    $part = @($rows | Where-Object Group -eq $g)
    "{0,-7} working set {1,8:N1} MB   private {2,8:N1} MB   ({3} processes)" -f $g,
      ($part | Measure-Object WorkingSetMB -Sum).Sum, ($part | Measure-Object PrivateMB -Sum).Sum, $part.Count
  }
}

if ($MyInvocation.InvocationName -ne '.') {
  $rows = Get-MemorySnapshot
  if (-not $rows) { "No V-Browser process found."; exit 1 }
  Show-MemorySnapshot $rows
}
