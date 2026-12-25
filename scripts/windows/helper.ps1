# Reads one command per line and answers with one line, so the driver pays for one PowerShell only.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Native {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
}
'@
[void][Native]::SetProcessDPIAware()
$keys = @{ ctrl = 0x11; alt = 0x12; shift = 0x10; space = 0x20; escape = 0x1B; enter = 0x0D; win = 0x5B; d = 0x44; x = 0x58; c = 0x43; v = 0x56 }
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $c, $rest = $line -split ' ', 2
  try {
    $answer = 'ok'
    switch ($c) {
      'press' {
        $codes = $rest -split '\+' | ForEach-Object { [byte]$keys[$_] }
        foreach ($k in $codes) { [Native]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }
        for ($i = $codes.Count - 1; $i -ge 0; $i--) { [Native]::keybd_event($codes[$i], 0, 2, [UIntPtr]::Zero) }
      }
      'shot' {
        $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
        $g = [System.Drawing.Graphics]::FromImage($image)
        $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
        $image.Save($rest, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $image.Dispose()
        $answer = "$($b.Width)x$($b.Height)"
      }
      'front' {
        $h = [Native]::GetForegroundWindow(); $p = 0
        [void][Native]::GetWindowThreadProcessId($h, [ref]$p)
        $answer = (Get-Process -Id $p).ProcessName
      }
      'clipboard' { $answer = "$(Get-Clipboard -Raw)" -replace '\s+', ' ' }
      'transparency' {
        Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize EnableTransparency ([int]$rest)
        # What the Settings app does after writing the value.
        Add-Type -Namespace U -Name M -ErrorAction SilentlyContinue -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, UIntPtr w, string l, uint f, uint t, out UIntPtr r);'
        $r = [UIntPtr]::Zero
        [void][U.M]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'ImmersiveColorSet', 2, 2000, [ref]$r)
      }
      'memory' {
        # Private bytes that sit in RAM, for the app and every process it started.
        $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
        $ids = @([int]$rest); $i = 0
        while ($i -lt $ids.Count) { $all | Where-Object { $_.ParentProcessId -eq $ids[$i] } | ForEach-Object { $ids += [int]$_.ProcessId }; $i++ }
        $parts = foreach ($id in $ids) {
          $p = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$id"
          if ($p) { "$($p.Name -replace '#.*', ''):$([math]::Round($p.WorkingSetPrivate / 1MB, 1))" }
        }
        $answer = $parts -join ','
      }
      'click' {
        $x, $y = $rest -split ' '
        [void][Native]::SetCursorPos([int]$x, [int]$y); Start-Sleep -Milliseconds 60
        [Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
      }
    }
    [Console]::Out.WriteLine($answer)
  } catch { [Console]::Out.WriteLine("error $($_.Exception.Message -replace '\s+', ' ')") }
}
