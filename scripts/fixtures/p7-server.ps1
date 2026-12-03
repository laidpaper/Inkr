# The local web server of scripts/p7-smoke.ps1. Unlike server.ps1 it answers requests side by side,
# so a slow download does not hold up the pages. Logs "GET /path" to -Log; stops on GET /quit.
param([Parameter(Mandatory)][int]$Port, [Parameter(Mandatory)][string]$Log)

$serve = {
  param($context, $log)
  $request = $context.Request
  $response = $context.Response
  $path = $request.Url.AbsolutePath
  function Send($text, $type = "text/html; charset=utf-8") {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($text)
    $response.ContentType = $type
    $response.ContentLength64 = $bytes.Length
    $response.OutputStream.Write($bytes, 0, $bytes.Length)
  }
  try {
    if ($path -eq "/page") {
      Send "<!doctype html><meta charset=utf-8><title>dl page</title><h1>Downloads</h1>"
    } elseif ($path -like "/file/*") {
      # A download of ?mb= megabytes, sent in 64 KB pieces ?ms= apart. Ranges are honoured, so an
      # interrupted download can be taken up again.
      $mb = [int]$request.QueryString["mb"]
      $wait = [int]$request.QueryString["ms"]
      $total = [long]$mb * 1MB
      $from = [long]0
      if ($request.Headers["Range"] -match "bytes=(\d+)-") {
        $from = [long]$Matches[1]
        $response.StatusCode = 206
        $response.Headers.Add("Content-Range", "bytes $from-$($total - 1)/$total")
      }
      $response.ContentType = "application/octet-stream"
      $response.Headers.Add("Content-Disposition", "attachment; filename=" + $path.Substring(6))
      $response.Headers.Add("Accept-Ranges", "bytes")
      $response.Headers.Add("ETag", "`"fixed-$mb`"")
      $response.ContentLength64 = $total - $from
      $piece = New-Object byte[] 65536
      for ($at = $from; $at -lt $total; $at += $piece.Length) {
        $response.OutputStream.Write($piece, 0, [int][Math]::Min($piece.Length, $total - $at))
        $response.OutputStream.Flush()
        if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
      }
    } else {
      $response.StatusCode = 404
      Send "not here"
    }
    $response.Close()
  } catch {
    # The browser went away (a cancelled download).
    try { $response.Abort() } catch {}
  }
}

$listener = New-Object System.Net.HttpListener
$listener.Prefixes.Add("http://localhost:$Port/")
try { $listener.Prefixes.Add("http://127.0.0.1:$Port/") } catch {}
$listener.Start()
$pool = [runspacefactory]::CreateRunspacePool(1, 8)
$pool.Open()
try {
  while ($listener.IsListening) {
    $context = $listener.GetContext()
    $path = $context.Request.Url.AbsolutePath
    Add-Content -Path $Log -Value ("{0} {1}" -f $context.Request.HttpMethod, $path)
    if ($path -eq "/quit") { $context.Response.Close(); break }
    $worker = [powershell]::Create()
    $worker.RunspacePool = $pool
    $worker.AddScript($serve).AddArgument($context).AddArgument($Log) | Out-Null
    $worker.BeginInvoke() | Out-Null
  }
} finally {
  $listener.Stop()
  [Environment]::Exit(0)
}
