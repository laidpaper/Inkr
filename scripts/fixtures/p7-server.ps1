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
    } elseif ($path -eq "/perm") {
      # Asks for ?what=; the title says what became of it.
      Send ("<!doctype html><meta charset=utf-8><title>asking</title><h1>Permissions</h1><script>const w=new URLSearchParams(location.search).get('what');" +
        "const done=r=>document.title=w+' '+r;" +
        "if(w=='camera')navigator.mediaDevices.getUserMedia({video:true}).then(s=>{s.getTracks().forEach(t=>t.stop());done('granted')},e=>done(e.name));" +
        "if(w=='notify')Notification.requestPermission().then(done);" +
        "if(w=='state')navigator.permissions.query({name:'camera'}).then(s=>done(s.state));</script>")
    } elseif ($path -eq "/popups") {
      # A script opens a window with nobody clicking; a click anywhere opens one too.
      Send "<!doctype html><meta charset=utf-8><title>popups</title><a href='/page?clicked' target=_blank style='display:block;width:100vw;height:100vh'>open</a><script>setTimeout(()=>window.open('/page?scripted'),500)</script>"
    } elseif ($path -eq "/auth") {
      # HTTP authentication with a made-up account of this fixture.
      $expected = "Basic " + [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes("tester:fixture-pass-1"))
      if ($request.Headers["Authorization"] -eq $expected) { Send "<!doctype html><title>auth ok</title><h1>In</h1>" }
      else {
        $response.StatusCode = 401
        # HttpListener refuses this header by the front door.
        $add = [Net.WebHeaderCollection].GetMethod("AddWithoutValidate", [Reflection.BindingFlags]"Instance,NonPublic")
        $add.Invoke($response.Headers, [object[]]@("WWW-Authenticate", "Basic realm=`"Inkr test`"")) | Out-Null
        Send "<!doctype html><title>auth denied</title><h1>Not allowed</h1>"
      }
    } elseif ($path -eq "/upload") {
      Send "<!doctype html><meta charset=utf-8><title>upload</title><input type=file style='position:fixed;left:0;top:0;width:100vw;height:100vh;background:#ddd'>"
    } elseif ($path -eq "/alert") {
      Send "<!doctype html><meta charset=utf-8><title>alerting</title><script>setTimeout(()=>{alert('A message from the page');document.title='alert closed'},300)</script>"
    } elseif ($path -eq "/shownote") {
      Send "<!doctype html><meta charset=utf-8><title>asking</title><script>Notification.requestPermission().then(p=>{if(p!='granted'){document.title='note '+p;return}const n=new Notification('Inkr fixture');n.onshow=()=>document.title='note shown';n.onerror=()=>document.title='note error'})</script>"
    } elseif ($path -eq "/store") {
      Send "<!doctype html><meta charset=utf-8><title>loading</title><script>if(location.search=='?set'){document.cookie='kept=1; max-age=600; path=/';localStorage.kept='1'}document.title='store cookie='+(document.cookie.includes('kept')?1:0)+' local='+(localStorage.kept||0)</script>"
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
    Add-Content -Path $log -Value "error $path $($_.Exception.Message)"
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
