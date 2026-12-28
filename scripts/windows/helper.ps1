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
  [DllImport("user32.dll")] public static extern short VkKeyScan(char c);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int vk);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int what, out Box box, int size);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int what);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Box box);
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr l);
  // From the front to the back, with a star at the one that has the keyboard: every window that is shown, and all of this process.
  public static string Stack(uint mine) {
    var all = new StringBuilder(); var front = GetForegroundWindow();
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid != mine && h != front && !IsWindowVisible(h)) return true;
      var name = new StringBuilder(100); GetClassName(h, name, 100);
      var title = new StringBuilder(60); GetWindowText(h, title, 60);
      Box b; GetWindowRect(h, out b);
      all.AppendFormat("{0}{1:x} {2}{3} [{4}] '{5}' {6},{7} {8}x{9} ex {10:x}; ", h == front ? "*" : "", h.ToInt64(), pid == mine ? "ours " : "",
        IsWindowVisible(h) ? (IsIconic(h) ? "minimised" : "shown") : "hidden", name, title, b.Left, b.Top, b.Right - b.Left, b.Bottom - b.Top, GetWindowLong(h, -20));
      return true;
    }, IntPtr.Zero);
    return "in front " + front.ToInt64().ToString("x") + ": " + all.ToString().Replace("\n", " ").Replace("\r", " ");
  }
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
}
'@
[void][Native]::SetProcessDPIAware()
$keys = @{ ctrl = 0x11; alt = 0x12; shift = 0x10; space = 0x20; escape = 0x1B; p = 0x50; w = 0x57; enter = 0x0D; win = 0x5B; d = 0x44; x = 0x58; c = 0x43; v = 0x56; a = 0x41; e = 0x45; k = 0x4B; n = 0x4E; f9 = 0x78; f8 = 0x77; f4 = 0x73; rctrl = 0xA3; capslock = 0x14; left = 0x25; right = 0x27; up = 0x26; enterkey = 0x0D }
$in = New-Object System.IO.StreamReader ([Console]::OpenStandardInput())
while ($true) {
  # Messages keep flowing while nothing is asked. Windows waits for the last copy's owner before anyone may copy next.
  $next = $in.ReadLineAsync()
  while (-not $next.Wait(5)) { [System.Windows.Forms.Application]::DoEvents() }
  $line = $next.Result
  if ($null -eq $line) { break }
  $c, $rest = $line -split ' ', 2
  try {
    $answer = 'ok'
    switch ($c) {
      'press' {
        # A keyboard marks these as extended keys. Without that, Windows takes a right Ctrl for the left one.
        $extended = { param($k) [int](($k -ge 0x21 -and $k -le 0x28) -or $k -in 0x2D, 0x2E, 0x5B, 0x5C, 0xA3, 0xA5) }
        # Several, with a space between, come as quickly as fingers do.
        foreach ($chord in $rest -split ' ') {
          $codes = @($chord -split '\+' | ForEach-Object { if (-not $keys.ContainsKey($_)) { throw "no key called $_" }; [byte]$keys[$_] })
          foreach ($k in $codes) { [Native]::keybd_event($k, 0, (& $extended $k), [UIntPtr]::Zero) }
          Start-Sleep -Milliseconds 20
          for ($i = $codes.Count - 1; $i -ge 0; $i--) { [Native]::keybd_event($codes[$i], 0, 2 + (& $extended $codes[$i]), [UIntPtr]::Zero) }
          Start-Sleep -Milliseconds 20
        }
      }
      'type' {
        # As fast as a quick typist, on the keys this layout has for each letter.
        foreach ($letter in $rest.ToCharArray()) {
          $k = [Native]::VkKeyScan($letter)
          if ($k -band 0x100) { [Native]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero) }
          [Native]::keybd_event([byte]($k -band 0xff), 0, 0, [UIntPtr]::Zero)
          [Native]::keybd_event([byte]($k -band 0xff), 0, 2, [UIntPtr]::Zero)
          if ($k -band 0x100) { [Native]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero) }
          Start-Sleep -Milliseconds 30
        }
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
      'colour' {
        # The mean of a few pixels on the screen, as red, green and blue.
        $x, $y = $rest -split ' '
        $image = New-Object System.Drawing.Bitmap 4, 4
        $g = [System.Drawing.Graphics]::FromImage($image)
        $g.CopyFromScreen([int]$x - 2, [int]$y - 2, 0, 0, $image.Size)
        $sum = 0, 0, 0
        foreach ($i in 0..15) { $p = $image.GetPixel($i % 4, [math]::Floor($i / 4)); $sum[0] += $p.R; $sum[1] += $p.G; $sum[2] += $p.B }
        $g.Dispose(); $image.Dispose()
        $answer = ($sum | ForEach-Object { [math]::Round($_ / 16) }) -join ' '
      }
      'responds' {
        $process = Get-Process -Id $rest
        $waits = $process.Threads | Group-Object WaitReason | ForEach-Object { "$($_.Count) $($_.Name)" }
        $answer = "responds: $($process.Responding), threads: $($waits -join ', ')"
      }
      'stuck' {
        # Modifiers that nobody holds any more. They come up again, for the sake of what follows.
        $names = @{ 0xA0 = 'left Shift'; 0xA1 = 'right Shift'; 0xA2 = 'left Ctrl'; 0xA3 = 'right Ctrl'; 0xA4 = 'left Alt'; 0xA5 = 'right Alt'; 0x5B = 'left Win'; 0x5C = 'right Win' }
        $down = @($names.Keys | Where-Object { [Native]::GetAsyncKeyState($_) -lt 0 })
        foreach ($k in $down) { [Native]::keybd_event([byte]$k, 0, 2 + [int]($k -in 0xA3, 0xA5, 0x5B, 0x5C), [UIntPtr]::Zero) }
        if ([Console]::CapsLock) {
          $down += 0x14; $names[0x14] = 'Caps Lock is on'
          [Native]::keybd_event(0x14, 0, 0, [UIntPtr]::Zero); [Native]::keybd_event(0x14, 0, 2, [UIntPtr]::Zero)
        }
        $answer = ($down | ForEach-Object { $names[$_] }) -join ', '
      }
      'front' {
        $h = [Native]::GetForegroundWindow(); $p = 0
        [void][Native]::GetWindowThreadProcessId($h, [ref]$p)
        $answer = (Get-Process -Id $p).ProcessName
      }
      'stack' { $answer = [Native]::Stack([uint32]$rest) }
      'startup' {
        $answer = "$((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Ajar)"
      }
      'title' {
        $text = New-Object System.Text.StringBuilder 300
        [void][Native]::GetWindowText([Native]::GetForegroundWindow(), $text, 300)
        $answer = "$text"
      }
      'frame' {
        # What can be seen of the window in front, and the work area it stands on.
        $h = [Native]::GetForegroundWindow(); $b = New-Object Native+Box
        [void][Native]::DwmGetWindowAttribute($h, 9, [ref]$b, 16)
        $s = [System.Windows.Forms.Screen]::FromHandle($h)
        $answer = ConvertTo-Json -Compress @{
          frame = @($b.Left, $b.Top, ($b.Right - $b.Left), ($b.Bottom - $b.Top)); zoomed = [Native]::IsZoomed($h)
          area = @($s.WorkingArea.X, $s.WorkingArea.Y, $s.WorkingArea.Width, $s.WorkingArea.Height)
          display = @($s.Bounds.X, $s.Bounds.Y, $s.Bounds.Width, $s.Bounds.Height)
        }
      }
      'copy' { Set-Clipboard -Value $rest }
      'copyfile' {
        $files = New-Object System.Collections.Specialized.StringCollection
        [void]$files.Add($rest)
        [System.Windows.Forms.Clipboard]::SetFileDropList($files)
      }
      'copysecret' {
        # As a password manager marks what it copies.
        $data = New-Object System.Windows.Forms.DataObject
        $data.SetText($rest)
        $data.SetData('ExcludeClipboardContentFromMonitorProcessing', (New-Object System.IO.MemoryStream (, [byte[]](1, 0, 0, 0))))
        [System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
      }
      'copyimage' {
        $image = New-Object System.Drawing.Bitmap 640, 200
        $g = [System.Drawing.Graphics]::FromImage($image)
        $g.Clear([System.Drawing.Color]::White)
        $g.DrawString($rest, (New-Object System.Drawing.Font 'Segoe UI', 44), [System.Drawing.Brushes]::Black, 20, 50)
        [System.Windows.Forms.Clipboard]::SetImage($image)
        $g.Dispose(); $image.Dispose()
      }
      'clipboardkinds' { $answer = [System.Windows.Forms.Clipboard]::GetDataObject().GetFormats($false) -join ',' }
      'snap' {
        # The window in front takes the left third, clear of the palette.
        Add-Type -Namespace U -Name W -ErrorAction SilentlyContinue -MemberDefinition '[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);'
        [void][U.W]::MoveWindow([Native]::GetForegroundWindow(), 0, 420, 900, 330, $true)
      }
      'hold' {
        $x, $y = $rest -split ' '
        [void][Native]::SetCursorPos([int]$x, [int]$y); Start-Sleep -Milliseconds 100
        [Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
      }
      'move' {
        # Slowly, by so much, as a hand would.
        $dx, $dy = $rest -split ' ' | ForEach-Object { [int]$_ }
        $p = [System.Windows.Forms.Cursor]::Position
        for ($i = 1; $i -le 25; $i++) {
          [void][Native]::SetCursorPos([int]($p.X + $dx * $i / 25), [int]($p.Y + $dy * $i / 25)); Start-Sleep -Milliseconds 25
        }
      }
      'letgo' { [Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
      'drag' {
        $x, $y, $tx, $ty = $rest -split ' ' | ForEach-Object { [int]$_ }
        [void][Native]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 120
        [Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 120
        for ($i = 1; $i -le 20; $i++) {
          [void][Native]::SetCursorPos([int]($x + ($tx - $x) * $i / 20), [int]($y + ($ty - $y) * $i / 20)); Start-Sleep -Milliseconds 40
        }
        Start-Sleep -Milliseconds 300
        [Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
      }
      'clipboard' { $answer = "$(Get-Clipboard -Raw)" -replace '\s+', ' ' }
      'animations' {
        # Windows Server comes with them off, and the app follows that.
        Add-Type -Namespace U -Name A -ErrorAction SilentlyContinue -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint what, uint n, IntPtr value, uint how);'
        [void][U.A]::SystemParametersInfo(0x1043, 0, [IntPtr][int]$rest, 3)
      }
      'wallpaper' {
        Add-Type -Namespace U -Name P -ErrorAction SilentlyContinue -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint what, uint n, string value, uint how);'
        [void][U.P]::SystemParametersInfo(20, 0, $rest, 3)
      }
      'desktops' {
        # How many virtual desktops there are, and which of them is up.
        $kept = Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops
        $hex = { param($bytes) [Convert]::ToHexString($bytes) }
        $all = & $hex $kept.VirtualDesktopIDs
        $answer = "$($all.Length / 32) $($all.IndexOf((& $hex $kept.CurrentVirtualDesktop)) / 32)"
      }
      'capslock' { $answer = "$([Console]::CapsLock)" }
      'clear' {
        # GitHub's machine greets with a message about its paging file, which can't be minimised.
        Get-Process SystemPropertiesPerformance -ErrorAction SilentlyContinue | Stop-Process -Force
        (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep -Milliseconds 1500
      }
      'copyimagefile' {
        $image = [System.Drawing.Image]::FromFile($rest)
        [System.Windows.Forms.Clipboard]::SetImage($image)
        $image.Dispose()
      }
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
        # Once for all of them: every question on its own takes many seconds. The raw figure needs no second look.
        $held = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, Name, WorkingSetPrivate
        $parts = $held | Where-Object { $ids -contains [int]$_.IDProcess } | ForEach-Object {
          "$($_.Name -replace '#.*', ''):$([math]::Round($_.WorkingSetPrivate / 1MB, 1).ToString([cultureinfo]::InvariantCulture))"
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
