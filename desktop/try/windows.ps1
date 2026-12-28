# Install eru without clicking, open it, check that its page answers, install again over the
# running copy (an update), and uninstall.
param([string]$Setup)
$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\eru"

function Install {
    $p = Start-Process ".\$Setup" -ArgumentList '/S' -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "the installer stopped with code $($p.ExitCode)" }
}

Install
Get-ChildItem $dir | Format-Table Name, Length
foreach ($exe in 'eru.exe', 'eru-app.exe') {
    # Nothing in here may need a separate runtime download.
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$dir\$exe"))
    $found = [regex]::Matches($text, '(?i)(vcruntime|msvcp|vcomp)\d+\w*\.dll') | ForEach-Object Value | Sort-Object -Unique
    if ($found) { throw "$exe needs $found" }
}
& "$dir\eru.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'eru.exe does not run' }
if (-not (Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'eru.lnk')) { throw 'no Start menu entry' }

$app = Start-Process "$dir\eru-app.exe" -PassThru
$port = $null
foreach ($i in 1..60) {
    $server = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='eru.exe'"
    if ($server) { $port = (Get-NetTCPConnection -State Listen -OwningProcess $server.ProcessId -ErrorAction SilentlyContinue).LocalPort }
    if ($port) { break }
    Start-Sleep 1
}
(Invoke-WebRequest "http://127.0.0.1:$port/api/state").Content
Start-Sleep 8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = New-Object Drawing.Bitmap $b.Width, $b.Height
[Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
$image.Save("$PWD\screenshot.png")

# With "Keep eru running" on, closing the window leaves eru and it starts with Windows.
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# Not MainWindowHandle: the app also has a window of its own that nobody sees.
Add-Type -Namespace Eru -Name Windows -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
'@
function Get-Window {
    $w = [Eru.Windows]::FindWindowW([NullString]::Value, 'eru')
    if ($w -ne [IntPtr]::Zero -and [Eru.Windows]::IsWindowVisible($w)) { $w }
}
function Starts-With-Windows { (Get-ItemProperty $run -ErrorAction SilentlyContinue).eru }
function Set-Always-On($on) {
    $body = @{ on = $on } | ConvertTo-Json
    Invoke-WebRequest "http://127.0.0.1:$port/api/always-on" -Method Post -ContentType 'application/json' -Body $body | Out-Null
    Start-Sleep 3
}
$problems = @()
if (Starts-With-Windows) { $problems += 'eru starts with Windows without being asked to' }
Set-Always-On $true
if ((Starts-With-Windows) -ne "`"$dir\eru-app.exe`" --hidden") { $problems += "wrong start command: $(Starts-With-Windows)" }
$window = Get-Window
if (-not $window) { throw 'there is no window to close' }
$WM_CLOSE = 0x10
[Eru.Windows]::PostMessageW($window, $WM_CLOSE, 0, 0) | Out-Null
Start-Sleep 5
if ($app.HasExited) { $problems += 'closing the window stopped the app' }
(Invoke-WebRequest "http://127.0.0.1:$port/api/state").StatusCode
if (Get-Window) { $problems += 'the window is still there' }
# Opening eru again shows it.
Start-Process "$dir\eru-app.exe"
Start-Sleep 8
if (-not (Get-Window)) { $problems += 'the window did not come back' }
# The way Windows starts it: no window.
Stop-Process -Id $app.Id -Force
Start-Sleep 2
$app = Start-Process "$dir\eru-app.exe" -ArgumentList '--hidden' -PassThru
Start-Sleep 10
if ($app.HasExited) { $problems += 'eru did not stay after a hidden start' }
if (Get-Window) { $problems += 'a hidden start showed a window' }
$server = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='eru.exe'"
$port = (Get-NetTCPConnection -State Listen -OwningProcess $server.ProcessId).LocalPort
# Turned off without a window: nothing is left.
Set-Always-On $false
if (Starts-With-Windows) { $problems += 'eru still starts with Windows' }
if (-not $app.HasExited) { $problems += 'the app stayed although it was turned off' }
if (Get-Process eru -ErrorAction SilentlyContinue) { $problems += 'eru kept running after it was turned off' }

# Ending the app by force may not leave eru running either. Uninstalling has to clean up.
$app = Start-Process "$dir\eru-app.exe" -PassThru
Start-Sleep 10
$server = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='eru.exe'"
$port = (Get-NetTCPConnection -State Listen -OwningProcess $server.ProcessId).LocalPort
Set-Always-On $true
Stop-Process -Id $app.Id -Force
Start-Sleep 2
if (Get-Process eru -ErrorAction SilentlyContinue) { throw 'eru kept running' }

# An AI app has eru running while an update is installed.
$start = New-Object Diagnostics.ProcessStartInfo "$dir\eru.exe", 'ui --app'
$start.RedirectStandardInput = $true
$start.UseShellExecute = $false
$busy = [Diagnostics.Process]::Start($start)
Start-Sleep 2
if ($busy.HasExited) { throw 'eru did not stay open for the update test' }
Install
if (-not $busy.HasExited) { throw 'the update did not stop the old eru' }
& "$dir\eru.exe" --version
if (-not (Starts-With-Windows)) { throw 'the update turned off starting with Windows' }

# An update from inside the app: the page's button fetches it, and the new eru opens by itself.
if (Test-Path update) {
    $files = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1' -WorkingDirectory "$PWD\update" -PassThru
    # On a busy machine it can take half a minute to answer, and eru tries only once per click.
    curl.exe -fsS --retry 120 --retry-delay 1 --retry-connrefused -o NUL http://127.0.0.1:8123/eru-update.json
    if ($LASTEXITCODE) { throw 'the test update is not being served' }
    # The installer writes its version here. Anything else shows that it ran.
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\eru'
    Set-ItemProperty $entry DisplayVersion 'old'
    $app = Start-Process "$dir\eru-app.exe" -PassThru
    function Get-Page($id) {
        foreach ($i in 1..60) {
            $server = Get-CimInstance Win32_Process -Filter "ParentProcessId=$id AND Name='eru.exe'"
            if ($server) { $found = (Get-NetTCPConnection -State Listen -OwningProcess $server.ProcessId -ErrorAction SilentlyContinue).LocalPort }
            if ($found) { return "http://127.0.0.1:$found/api" }
            Start-Sleep 1
        }
        throw 'eru has no page'
    }
    $page = Get-Page $app.Id
    foreach ($i in 1..20) { if ((Invoke-RestMethod "$page/state").update.installs) { break }; Start-Sleep 1 }
    Invoke-RestMethod "$page/update" -Method Post
    foreach ($i in 1..90) {
        if (-not $app.HasExited) { try { (Invoke-RestMethod "$page/state" -TimeoutSec 5).update | Out-Host } catch {} }
        $new = Get-Process eru-app -ErrorAction SilentlyContinue | Where-Object Id -ne $app.Id
        if ($new) { break }
        Start-Sleep 1
    }
    if (-not $new) { throw 'no new eru opened after the update' }
    if ((Get-ItemProperty $entry).DisplayVersion -eq 'old') { throw 'the installer did not run' }
    Get-Page $new.Id
    if (-not (Starts-With-Windows)) { throw 'updating from inside the app turned off starting with Windows' }
    Stop-Process -Id $new.Id, $files.Id -Force
    Start-Sleep 3
}

Start-Process "$dir\uninstall.exe" -ArgumentList '/S' -Wait
Start-Sleep 5
if (Test-Path "$dir\eru.exe") { throw 'eru.exe is still there after uninstalling' }
if (Starts-With-Windows) { $problems += 'uninstalling left the entry that starts eru' }
if ($problems) { $problems | ForEach-Object { Write-Host "PROBLEM: $_" }; exit 1 }
