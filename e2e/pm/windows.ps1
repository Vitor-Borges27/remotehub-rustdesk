# PR 17508 e2e: KeePassXC and KeePass 2 on a Windows controller. The host's clipboard is logged on the host.
param([string]$Secret, [string]$Root, [string]$Out, [string]$Cases = 'kpxc,kp2')
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$lines = [IO.File]::ReadAllLines($Secret)
$hostIp, $hostPort = $lines[0].Split(':'); $hostPw = $lines[1]
# An alias keeps the address out of the session window's title in screenshots.
Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`n$hostIp pm17508-host"
$hostAddr = "pm17508-host:$hostPort"

Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern int CountClipboardFormats();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
}
"@

function Log($m) { $t = (Get-Date).ToUniversalTime().ToString('HH:mm:ss.fff'); $l = "$t $m"; Write-Host $l; Add-Content "$Out\timeline.txt" $l }
# Another process (RustDesk) can hold the clipboard open for a moment.
function GetClip() {
  for ($i = 0; $i -lt 20; $i++) { try { return (Get-Clipboard -Raw) } catch { Start-Sleep -Milliseconds 100 } }
  throw 'Get-Clipboard kept failing'
}
function SetClip($v) {
  for ($i = 0; $i -lt 20; $i++) { try { Set-Clipboard -Value $v; return } catch { Start-Sleep -Milliseconds 100 } }
  throw 'Set-Clipboard kept failing'
}
function Clip() {
  $t = GetClip
  if ($null -eq $t) { $t = '' }
  "formats=$([W]::CountClipboardFormats()) text=[$($t.Substring(0, [Math]::Min(40, $t.Length)))]"
}
function Shot($name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $bmp.Save("$Out\$name.png"); $g.Dispose(); $bmp.Dispose()
}
function Front($proc) {
  $h = (Get-Process -Id $proc.Id).MainWindowHandle
  [W]::ShowWindow($h, 9) | Out-Null
  [W]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [W]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
  [W]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 500
  $h
}
function Click($x, $y) { [W]::SetCursorPos([int]$x, [int]$y) | Out-Null; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
function WriteLf($path, $text) { [IO.File]::WriteAllText($path, $text.Replace("`r`n", "`n")) }

# One round: copy with the manager, watch the controller's clipboard until the manager clears it, then copy text.
function Round($label, $proc, $entryPw, $select) {
  Log "== ${label}: copy"
  $h = Front $proc
  if ($select) { & $select $h }
  [Windows.Forms.SendKeys]::SendWait('^c')
  $deadline = (Get-Date).AddSeconds(5)
  while ((GetClip) -ne $entryPw -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
  Log "   copied: $(Clip)"
  $prev = ''
  $deadline = (Get-Date).AddSeconds(25)
  while ((Get-Date) -lt $deadline) {
    $c = Clip
    if ($c -ne $prev) { Log "   ctl: $c"; $prev = $c }
    if ([W]::CountClipboardFormats() -eq 0) { break }
    Start-Sleep -Milliseconds 50
  }
  Start-Sleep -Seconds 5
  Log "   +5s after clear: $(Clip)"
  Shot "$label-cleared"
  SetClip "after-$label"
  Log "   recopied: $(Clip)"
  Start-Sleep -Seconds 6
}

# RustDesk controller
$cfg = "$env:APPDATA\RustDesk\config"
New-Item -ItemType Directory -Force $cfg | Out-Null
WriteLf "$cfg\RustDesk2.toml" "[options]`ncustom-rendezvous-server = '127.0.0.1:1'`nenable-lan-discovery = 'N'`n"
WriteLf "$cfg\RustDesk_local.toml" "[options]`nenable-check-update = 'N'`n"
$rd = Start-Process "$Root\rustdesk\rustdesk.exe" -ArgumentList '--connect', $hostAddr, '--password', $hostPw -PassThru
Start-Sleep -Seconds 30
Shot 'session'
$remote = @(Get-Process rustdesk -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like '*Remote Desktop*' }).Count
Log "rustdesk processes: $(@(Get-Process rustdesk).Count), remote desktop windows: $remote"
SetClip 'probe-windows-1'
Log "probe copied: $(Clip)"
Start-Sleep -Seconds 6

$dbpw = -join ((48..57) + (97..102) | Get-Random -Count 16 | ForEach-Object { [char]$_ })
$entryPw = 'pm-secret-win-' + (-join ((48..57) + (97..102) | Get-Random -Count 8 | ForEach-Object { [char]$_ }))
WriteLf "$Out\..\create.in" "$dbpw`n$dbpw`n"
WriteLf "$Out\..\add.in" "$dbpw`n$entryPw`n"
WriteLf "$Out\..\open.in" "$dbpw`n"
Log "entry password pattern: pm-secret-win-********"

# KeePassXC
$kx = (Get-ChildItem "$Root\kpxc" -Recurse -Filter KeePassXC.exe | Select-Object -First 1)
$cli = (Get-ChildItem "$Root\kpxc" -Recurse -Filter keepassxc-cli.exe | Select-Object -First 1).FullName
$ini = "[General]`nConfigVersion=2`nUpdateCheckMessageShown=true`n`n[GUI]`nCheckForUpdates=false`n`n[Security]`nClearClipboard=true`nClearClipboardTimeout=10`n"
New-Item -ItemType Directory -Force "$env:APPDATA\KeePassXC", "$($kx.DirectoryName)\config" | Out-Null
WriteLf "$env:APPDATA\KeePassXC\keepassxc.ini" $ini
WriteLf "$($kx.DirectoryName)\config\keepassxc.ini" $ini
$db = "$Root\pm.kdbx"
Start-Process $cli -ArgumentList 'db-create', '-p', $db -RedirectStandardInput "$Out\..\create.in" -NoNewWindow -Wait
Start-Process $cli -ArgumentList 'add', '-q', '-u', 'e2e-user', '-p', $db, 'e2e-entry' -RedirectStandardInput "$Out\..\add.in" -NoNewWindow -Wait
Log "KeePassXC $((Get-Item $kx.FullName).VersionInfo.ProductVersion)"
$p = Start-Process $kx.FullName -ArgumentList '--pw-stdin', $db -RedirectStandardInput "$Out\..\open.in" -PassThru
Start-Sleep -Seconds 10
Shot 'keepassxc'
if ($Cases -like '*kpxc*') {
  Round 'kpxc-win-1' $p $entryPw $null
  Round 'kpxc-win-2' $p $entryPw $null
}
Stop-Process -Id $p.Id -Force

# KeePass 2: select the entry through UI Automation, then Ctrl+C.
$kp = "$Root\kp2\KeePass.exe"
$xml = "<?xml version=`"1.0`" encoding=`"utf-8`"?>`n<Configuration xmlns:xsd=`"http://www.w3.org/2001/XMLSchema`" xmlns:xsi=`"http://www.w3.org/2001/XMLSchema-instance`">`n<Application><Start><CheckForUpdate>false</CheckForUpdate><CheckForUpdateConfigured>true</CheckForUpdateConfigured></Start></Application>`n</Configuration>`n"
WriteLf "$Root\kp2\KeePass.config.xml" $xml
New-Item -ItemType Directory -Force "$env:APPDATA\KeePass" | Out-Null
WriteLf "$env:APPDATA\KeePass\KeePass.config.xml" $xml
Log "KeePass $((Get-Item $kp).VersionInfo.ProductVersion)"
$p = Start-Process $kp -ArgumentList "`"$db`"", "-pw:$dbpw" -PassThru
Start-Sleep -Seconds 12
Shot 'keepass2'
$select = {
  param($h)
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $ct = [Windows.Automation.AutomationElement]::ControlTypeProperty
  $items = @($root.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($ct, [Windows.Automation.ControlType]::ListItem))))
  Log "   list items: $(($items | ForEach-Object { $_.Current.Name }) -join ', ')"
  $item = $items | Where-Object { $_.Current.Name -like '*e2e*' } | Select-Object -First 1
  if ($item) {
    $r = $item.Current.BoundingRectangle
    Click ($r.X + 20) ($r.Y + $r.Height / 2)
  } else {
    # Fall back to the first row of the entry list, below its header.
    $lists = @($root.FindAll([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.PropertyCondition($ct, [Windows.Automation.ControlType]::List))))
    $list = $lists | Sort-Object { $_.Current.BoundingRectangle.X } -Descending | Select-Object -First 1
    $r = $list.Current.BoundingRectangle
    Log "   clicking the first row of the list at $($r.X),$($r.Y)"
    Click ($r.X + 40) ($r.Y + 35)
  }
  Start-Sleep -Milliseconds 500
  Log "   status: $((@($root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -like '*selected*' }) -join ' / ')"
}
Round 'kp2-win-1' $p $entryPw $select
Round 'kp2-win-2' $p $entryPw $select
Stop-Process -Id $p.Id -Force
Stop-Process -Id $rd.Id -Force -ErrorAction SilentlyContinue
Log 'done'
