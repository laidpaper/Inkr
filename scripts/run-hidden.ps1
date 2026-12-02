# Runs one of the other scripts on a Windows desktop of its own, so that nothing it opens (the
# app's window, its menus, page popups) is ever shown on your screen or takes your focus. The test
# script and the app both run on that hidden desktop; their output is collected and printed here
# when the script ends.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p5-smoke
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 lifecycle-smoke -TimeoutMinutes 15
#
# The exit code is the script's own (its number of failures).
param(
  [Parameter(Mandatory)][string]$Name,
  [int]$TimeoutMinutes = 30
)
$Repo = Split-Path -Parent $PSScriptRoot
$script = Join-Path $PSScriptRoot "$Name.ps1"
if (-not (Test-Path $script)) { throw "No such script: $script" }
$OutDir = Join-Path $env:TEMP "inkr-smoke"
New-Item -ItemType Directory -Force $OutDir | Out-Null
$outFile = Join-Path $OutDir "hidden-$Name.txt"
Remove-Item $outFile -ErrorAction SilentlyContinue

Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class HiddenDesktop {
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern IntPtr CreateDesktop(string name, string device, IntPtr devmode, int flags, uint access, IntPtr sa);
  [DllImport("user32.dll", SetLastError=true)] static extern bool CloseDesktop(IntPtr desktop);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb; public string lpReserved; public string lpDesktop; public string lpTitle;
    public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
    public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern bool CreateProcess(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit,
    uint flags, IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

  // Starts `commandLine` on a new desktop and waits for it. Returns its exit code, -1 on timeout,
  // or -2 if it could not be started (`error` says why).
  public static int Run(string desktopName, string commandLine, string cwd, int timeoutMs, out string error, out int pid) {
    error = ""; pid = 0;
    IntPtr desktop = CreateDesktop(desktopName, null, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);   // GENERIC_ALL
    if (desktop == IntPtr.Zero) { error = "CreateDesktop failed: " + Marshal.GetLastWin32Error(); return -2; }
    try {
      var si = new STARTUPINFO();
      si.cb = Marshal.SizeOf(typeof(STARTUPINFO));
      si.lpDesktop = "WinSta0\\" + desktopName;
      PROCESS_INFORMATION pi;
      var cmd = new StringBuilder(commandLine);
      if (!CreateProcess(null, cmd, IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, cwd, ref si, out pi)) {   // CREATE_NO_WINDOW
        error = "CreateProcess failed: " + Marshal.GetLastWin32Error(); return -2;
      }
      pid = pi.dwProcessId;
      uint wait = WaitForSingleObject(pi.hProcess, (uint)timeoutMs);
      int result = -1;
      if (wait == 0) { uint code; GetExitCodeProcess(pi.hProcess, out code); result = (int)code; }
      CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
      return result;
    } finally { CloseDesktop(desktop); }
  }
}
"@

$desktopName = "inkr-test-$PID"
# cmd does the redirection, so everything the script prints ends up in the file.
$commandLine = "cmd.exe /c powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$script`" > `"$outFile`" 2>&1"
"Running $Name on a hidden desktop ($desktopName); this window shows the result when it is done..."
$error_ = ""; $childPid = 0
$code = [HiddenDesktop]::Run($desktopName, $commandLine, $Repo, $TimeoutMinutes * 60000, [ref]$error_, [ref]$childPid)
if ($code -eq -2) { throw $error_ }
if ($code -eq -1) {
  "TIMED OUT after $TimeoutMinutes minutes; stopping what the script started."
  & taskkill.exe /T /F /PID $childPid | Out-Null
}
if (Test-Path $outFile) { Get-Content $outFile -Encoding UTF8 }
else { "(the script wrote no output)" }
exit $code
