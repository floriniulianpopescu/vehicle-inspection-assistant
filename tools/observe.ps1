# Passive discovery recorder. Reads only: never clicks, types or focuses anything.
# Records foreground-window changes, user idle time, running AutoHotkey scripts,
# and window screenshots while SIRAR (or a dialog of it) is in front.
# Does NOT record keystrokes or clipboard contents.
# Output: sessions/<timestamp>/events.jsonl + shots/*.jpg  (sessions/ is gitignored: personal data)
# Stop: create a file named STOP in the session folder, or kill the process.
param(
    [string]$Root = (Join-Path $PSScriptRoot '..\sessions'),
    [int]$PollMs = 300,          # how often to look at the foreground window
    [int]$ShotEveryMs = 2000,    # periodic screenshot while SIRAR is in front and the user is active
    [int]$ActiveMs = 4000,       # "active" = input within this many ms
    [double]$Scale = 0.6,        # downscale screenshots
    [string[]]$Watch = @('SIRAR', 'SIRAR-Launcher', 'application')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class ObsW {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LII i);
  [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct LII { public uint cbSize; public uint dwTime; }
  public static long IdleMs() { var i = new LII(); i.cbSize = (uint)Marshal.SizeOf(i); GetLastInputInfo(ref i); return (long)((uint)Environment.TickCount - i.dwTime); }
  public static string Text(IntPtr h) { var s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
  public static string Cls(IntPtr h)  { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
}
"@
[void][ObsW]::SetProcessDPIAware()

$session = Join-Path $Root (Get-Date -Format 'yyyy-MM-dd_HHmmss')
$shots = Join-Path $session 'shots'
New-Item -ItemType Directory -Force $shots | Out-Null
$log = Join-Path $session 'events.jsonl'
$sw = [Diagnostics.Stopwatch]::StartNew()
$jpeg = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$encParams = New-Object Drawing.Imaging.EncoderParameters 1
$encParams.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 70L

function Write-Ev($o) {
    $o['t'] = $sw.ElapsedMilliseconds
    $o['wall'] = (Get-Date -Format 'HH:mm:ss.fff')
    Add-Content -Path $log -Value ($o | ConvertTo-Json -Compress) -Encoding UTF8
}

function Save-Shot($hwnd, $why) {
    $r = New-Object ObsW+RECT
    if (-not [ObsW]::GetWindowRect($hwnd, [ref]$r)) { return $null }
    $vs = [Windows.Forms.SystemInformation]::VirtualScreen
    $l = [Math]::Max($r.L, $vs.Left); $t = [Math]::Max($r.T, $vs.Top)
    $w = [Math]::Min($r.R, $vs.Right) - $l; $h = [Math]::Min($r.B, $vs.Bottom) - $t
    if ($w -lt 50 -or $h -lt 50) { return $null }
    $bmp = New-Object Drawing.Bitmap $w, $h
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($l, $t, 0, 0, $bmp.Size)
    $sw2 = [int]($w * $Scale); $sh2 = [int]($h * $Scale)
    $small = New-Object Drawing.Bitmap $bmp, $sw2, $sh2
    $name = ('{0:D7}_{1}.jpg' -f $sw.ElapsedMilliseconds, $why)
    $small.Save((Join-Path $shots $name), $jpeg, $encParams)
    $g.Dispose(); $bmp.Dispose(); $small.Dispose()
    return @{ file = $name; rect = @($l, $t, $w, $h) }
}

function Get-Ahk {
    Get-CimInstance Win32_Process -Filter "Name LIKE 'AutoHotkey%'" |
        ForEach-Object { if ($_.CommandLine -match '"([^"]+\.ahk)"') { Split-Path $Matches[1] -Leaf } else { $_.Name } } |
        Sort-Object
}
Add-Type -AssemblyName System.Windows.Forms

Write-Ev @{ ev = 'start'; session = (Split-Path $session -Leaf); screen = "$([Windows.Forms.SystemInformation]::VirtualScreen)"; os = [Environment]::OSVersion.VersionString }
$lastAhk = (Get-Ahk) -join ','
Write-Ev @{ ev = 'ahk_running'; scripts = $lastAhk }

$procCache = @{}
$last = ''; $lastShot = -99999; $lastIdle = 0; $wasActive = $false; $lastClip = [ObsW]::GetClipboardSequenceNumber(); $lastAhkCheck = 0

while (-not (Test-Path (Join-Path $session 'STOP'))) {
    try {
        $h = [ObsW]::GetForegroundWindow()
        $pid2 = [uint32]0; [void][ObsW]::GetWindowThreadProcessId($h, [ref]$pid2)
        if (-not $procCache.ContainsKey($pid2)) {
            $procCache[$pid2] = try { (Get-Process -Id $pid2).ProcessName } catch { '?' }
        }
        $proc = $procCache[$pid2]
        $watched = $Watch -contains $proc
        # Window titles of non-watched apps can hold personal data (file names, mail subjects): log the process only.
        $title = if ($watched) { [ObsW]::Text($h) } else { '' }
        $cls = if ($watched) { [ObsW]::Cls($h) } else { '' }
        $key = "$h|$proc|$title"
        $idle = [ObsW]::IdleMs()
        $active = $idle -lt $ActiveMs

        if ($key -ne $last) {
            $ev = @{ ev = 'focus'; proc = $proc; title = $title; cls = $cls; hwnd = [int64]$h }
            if ($watched) { $s = Save-Shot $h 'focus'; if ($s) { $ev.shot = $s.file; $ev.rect = $s.rect; $lastShot = $sw.ElapsedMilliseconds } }
            Write-Ev $ev
            $last = $key
        }
        if ($active -ne $wasActive) { Write-Ev @{ ev = $(if ($active) { 'active' } else { 'idle' }); proc = $proc }; $wasActive = $active }
        # Input since last poll while SIRAR in front -> count it (kind of input is not recorded).
        if ($watched -and $active -and ($sw.ElapsedMilliseconds - $lastShot) -ge $ShotEveryMs) {
            $s = Save-Shot $h 'tick'
            if ($s) { Write-Ev @{ ev = 'shot'; proc = $proc; shot = $s.file; idle = $idle }; $lastShot = $sw.ElapsedMilliseconds }
        }
        $clip = [ObsW]::GetClipboardSequenceNumber()
        if ($clip -ne $lastClip) { Write-Ev @{ ev = 'clipboard_changed'; proc = $proc }; $lastClip = $clip }
        if ($sw.ElapsedMilliseconds - $lastAhkCheck -ge 15000) {
            $a = (Get-Ahk) -join ','
            if ($a -ne $lastAhk) { Write-Ev @{ ev = 'ahk_running'; scripts = $a }; $lastAhk = $a }
            $lastAhkCheck = $sw.ElapsedMilliseconds
        }
    } catch {
        Write-Ev @{ ev = 'error'; msg = $_.Exception.Message }
    }
    Start-Sleep -Milliseconds $PollMs
}
Write-Ev @{ ev = 'stop' }
