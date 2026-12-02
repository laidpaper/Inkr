# Finds the browser window of a process. `Process.MainWindowHandle` is not reliable on a desktop of
# its own (see run-hidden.ps1): Windows adds overlay windows to the process there, and it may pick
# one of those. The browser's window is the visible top-level window of class "Zed::Window".
if (-not ("InkrWin" -as [type])) {
  Add-Type @"
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public static class InkrWin {
  delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  // The oldest visible Zed::Window of the process (popup menus are Zed::Windows too, but open later).
  public static IntPtr FindMain(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h)) return true;
      var name = new StringBuilder(64); GetClassName(h, name, 64);
      if (name.ToString() == "Zed::Window" && (found == IntPtr.Zero || (long)h < (long)found)) found = h;
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
}
function Wait-MainWindow($proc, $seconds = 30) {
  $end = (Get-Date).AddSeconds($seconds)
  do { Start-Sleep -Milliseconds 100; $window = [InkrWin]::FindMain([uint32]$proc.Id) } while ($window -eq [IntPtr]::Zero -and (Get-Date) -lt $end)
  return $window
}
