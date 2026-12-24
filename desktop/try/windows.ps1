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

# Closing the window, even by force, may not leave eru running.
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

Start-Process "$dir\uninstall.exe" -ArgumentList '/S' -Wait
Start-Sleep 5
if (Test-Path "$dir\eru.exe") { throw 'eru.exe is still there after uninstalling' }
