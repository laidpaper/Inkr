# A tiny local web server for the smoke scripts: serves the pages below on localhost and logs every
# request ("GET /page cache-control=...") to -Log. Stops on GET /quit.
param([Parameter(Mandatory)][int]$Port, [Parameter(Mandatory)][string]$Log)

# The title reports the viewport size, so a script can see zoom and layout changes from outside.
function Page($name, $body) {
  return "<!doctype html><meta charset=utf-8><title>$name</title><body style='margin:0;font:16px sans-serif'>$body" +
    "<script>function t(){document.title='$name '+innerWidth+'x'+innerHeight}addEventListener('resize',t);t()</script>"
}

$pages = @{
  # Who is blocking: Inkr's test list refuses the tracker, the test extension the app script.
  "/probe" = "<!doctype html><title>loading</title><script src='/ads/tracker.js'></script><script src='/ads/app.js'></script><script>addEventListener('load',()=>document.title='probe tracker='+(window.tracked?1:0)+' app='+(window.app?1:0))</script>"
  # Requests to real trackers (only with a real blocking extension).
  "/trackers" = "<!doctype html><title>loading</title><script>var r={};function t(n,u){fetch(u,{mode:'no-cors',cache:'no-store'}).then(()=>r[n]='loaded',()=>r[n]='blocked')}t('criteo','https://static.criteo.net/js/ld/ld.js');t('score','https://sb.scorecardresearch.com/beacon.js');t('control','https://www.wikipedia.org/favicon.ico');setTimeout(()=>document.title='trackers criteo='+r.criteo+' score='+r.score+' control='+r.control,6000)</script>"
  "/one"  = Page "one"  "<h1>First page</h1><p><a href='/two' style='display:block;width:600px;height:200px;background:#ddd'>second page</a></p>"
  "/two"  = Page "two"  "<h1>Second page</h1>"
  # Clicking anywhere asks for element fullscreen.
  "/video" = Page "video" "<div id=v style='width:100vw;height:60vh;background:#333'></div><script>addEventListener('click',()=>v.requestFullscreen())</script>"
  # Content blocking: the title says what got through (see scripts/fixtures/filters.txt).
  "/ads"  = "<!doctype html><meta charset=utf-8><title>loading</title><div class=ad-box style='height:80px;background:#c33'>AD</div>" +
    "<img id=i src='/banner/1.png'><iframe src='/ads/frame'></iframe><script src='/ads/tracker.js'></script><script src='/ads/app.js'></script>" +
    "<script>addEventListener('load',()=>setTimeout(()=>{document.title='ads script='+(window.tracked?1:0)+' image='+(i.naturalWidth?1:0)+' frame='+(window.framed?1:0)+' box='+document.querySelector('.ad-box').offsetHeight},300))</script>"
  "/ads/frame" = "<script>parent.framed=1</script>"
  "/ads/tracker.js" = "window.tracked=1"
  "/ads/app.js" = "window.app=1"
  # What real uBlock scriptlets should have done before the page's first script ran.
  "/ubo" = "<!doctype html><head><script>var r=['const='+window.inkrFlag];try{window.inkrTrap;r.push('trap=read')}catch(e){r.push('trap=aborted')}" +
    "r.push('pruned='+!('ads' in JSON.parse('{`"ads`":1,`"x`":2}')));r.push('cookie='+document.cookie.includes('inkrTrusted'))</script><title>loading</title>" +
    "<script>addEventListener('load',()=>document.title='ubo '+r.join(' '))</script>"
  # Generic hiding: elements named only by rules for every site, one of them added later.
  "/generic" = "<!doctype html><title>loading</title><style>div{height:40px}</style><div class=generic-ad>a</div><div id=generic-banner>b</div><div class=content>c</div>" +
    "<script>setTimeout(()=>{const d=document.createElement('div');d.className='late-ad';document.body.appendChild(d)},200);" +
    "setTimeout(()=>{const h=s=>document.querySelector(s).offsetHeight;document.title='generic ad='+h('.generic-ad')+' banner='+h('#generic-banner')+' late='+h('.late-ad')+' content='+h('.content')},1500)</script>"
  # Scriptlets: the first script of the page looks for what one should have left there.
  "/scriptlet" = "<!doctype html><head><script>window.early=window.fromScriptlet||0</script><title>loading</title><script>addEventListener('load',()=>document.title='scriptlet early='+window.early)</script>"
  # Signing in and asking who is signed in (profiles and private browsing).
  "/login" = "<!doctype html><title>loading</title><script>document.cookie='user='+new URLSearchParams(location.search).get('as')+'; max-age=3600; path=/';document.title='signed in'</script>"
  "/who" = "<!doctype html><title>loading</title><script>document.title='who ['+document.cookie+']'</script>"
  # "needle" appears exactly 7 times in the visible text.
  "/find" = Page "find" ("<h1>Haystack</h1>" + ("<p>hay hay needle hay</p>" * 7))
  # A very quiet tone, started by a click (autoplay needs one).
  "/tone" = Page "tone" "<h1>Tone</h1><script>addEventListener('click',()=>{const c=new AudioContext(),o=c.createOscillator(),g=c.createGain();g.gain.value=0.002;o.connect(g).connect(c.destination);o.start()},{once:true})</script>"
}

# A page of the weight of an ordinary article, different for every number: /p/7.
function Article($n) {
  $paragraphs = (1..1200 | ForEach-Object { "<p>Article $n, paragraph ${_}: the quick brown fox jumps over the lazy dog while the page keeps some text and a few <a href='/p/$_'>links</a> around.</p>" }) -join ""
  $rows = (1..200 | ForEach-Object { "<tr><td>$_</td><td>row $_ of $n</td><td>" + ($_ * $n) + "</td></tr>" }) -join ""
  return Page "p$n" ("<h1>Article $n</h1>$paragraphs<table>$rows</table>" +
    "<script>window.data=Array.from({length:20000},(_,i)=>({i,s:'item '+i+' of $n'}))</script>")
}

$listener = New-Object System.Net.HttpListener
$listener.Prefixes.Add("http://localhost:$Port/")
# A second host name for the same pages (per-site settings need two sites).
try { $listener.Prefixes.Add("http://127.0.0.1:$Port/") } catch {}
$listener.Start()
try {
  while ($listener.IsListening) {
    $context = $listener.GetContext()
    $path = $context.Request.Url.AbsolutePath
    Add-Content -Path $Log -Value ("GET {0} cache-control={1}" -f $path, $context.Request.Headers["Cache-Control"])
    if ($path -eq "/quit") { $context.Response.Close(); break }
    $response = $context.Response
    if ($path -like "/asset/*") {
      $bytes = [System.Text.Encoding]::UTF8.GetBytes("window.a=(window.a||0)+1")
      $response.ContentType = "application/javascript"
      $response.Headers.Add("Cache-Control", "no-store")
    } elseif ($path -eq "/heavy") {
      $tags = (1..300 | ForEach-Object { "<script src='/asset/$_.js?r=$($context.Request.Url.Query.TrimStart('?'))'></script>" }) -join ""
      $bytes = [System.Text.Encoding]::UTF8.GetBytes("<!doctype html><title>heavy</title>$tags<script>document.title='heavy '+window.a</script>")
      $response.ContentType = "text/html; charset=utf-8"
    } elseif ($path -like "/banner/*") {
      # A 1x1 picture, so a page can tell whether it arrived.
      $bytes = [Convert]::FromBase64String("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
      $response.ContentType = "image/png"
    } elseif ($path -like "*.js") {
      $bytes = [System.Text.Encoding]::UTF8.GetBytes([string]$pages[$path])
      $response.ContentType = "application/javascript"
    } elseif ($path -match '^/p/(\d+)$') {
      $bytes = [System.Text.Encoding]::UTF8.GetBytes((Article ([int]$Matches[1])))
      $response.ContentType = "text/html; charset=utf-8"
    } elseif ($pages.ContainsKey($path)) {
      $bytes = [System.Text.Encoding]::UTF8.GetBytes($pages[$path])
      $response.ContentType = "text/html; charset=utf-8"
      # Cacheable, so that only a hard reload asks to bypass the cache.
      $response.Headers.Add("Cache-Control", "max-age=600")
    } else {
      $bytes = [byte[]]@()
      $response.StatusCode = 404
    }
    $response.ContentLength64 = $bytes.Length
    $response.OutputStream.Write($bytes, 0, $bytes.Length)
    $response.Close()
  }
} finally {
  $listener.Stop()
}
