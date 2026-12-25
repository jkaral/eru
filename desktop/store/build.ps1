# Make the Microsoft Store package from eru.exe and eru-app.exe.
# Without the Partner Center values it makes one that only works for testing.
param(
    [Parameter(Mandatory)][string]$Eru,
    [Parameter(Mandatory)][string]$App,
    [Parameter(Mandatory)][string]$Out,
    [string]$Name = $env:STORE_NAME,
    [string]$Publisher = $env:STORE_PUBLISHER,
    [string]$PublisherName = $env:STORE_PUBLISHER_NAME
)
$ErrorActionPreference = 'Stop'
if (-not ($Name -and $Publisher -and $PublisherName)) {
    Write-Host 'No Partner Center values, so this package is only for testing.'
    $Name = 'eru.test'; $Publisher = 'CN=eru test'; $PublisherName = 'eru test'
}

# The Store refuses versions that start with 0 or don't end in 0: 0.7.1 becomes 1.7.1.0, and 1.0.0 becomes 2.0.0.0.
$cargo = Get-Content "$PSScriptRoot\..\..\Cargo.toml" -Raw
if ($cargo -notmatch '(?m)^version = "(\d+)\.(\d+)\.(\d+)"') { throw 'no version in Cargo.toml' }
$version = "$([int]$Matches[1] + 1).$($Matches[2]).$($Matches[3]).0"

$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName

$dir = Join-Path ([IO.Path]::GetTempPath()) "eru-store-$PID"
New-Item -ItemType Directory "$dir\package" | Out-Null
Copy-Item $Eru "$dir\package\eru.exe"
Copy-Item $App "$dir\package\eru-app.exe"
Copy-Item "$PSScriptRoot\..\..\LICENSE" "$dir\package"
Copy-Item "$PSScriptRoot\assets" "$dir\package\assets" -Recurse
$values = @{ NAME = $Name; PUBLISHER = $Publisher; PUBLISHER_NAME = $PublisherName; VERSION = $version }
$manifest = Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw
foreach ($key in $values.Keys) {
    $manifest = $manifest.Replace("{$key}", [Security.SecurityElement]::Escape($values[$key]))
}
[IO.File]::WriteAllText("$dir\package\AppxManifest.xml", $manifest)

function Run($exe) {
    & "$kit\$exe" @args | Select-Object -Last 5 | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$exe failed" }
}
# An index of the icon sizes, so the taskbar shows the icon without a coloured square behind it.
Run makepri.exe createconfig /cf "$dir\pri.xml" /dq en-US /o
Run makepri.exe new /pr "$dir\package" /cf "$dir\pri.xml" /of "$dir\package\resources.pri" /mn "$dir\package\AppxManifest.xml" /o
Run makeappx.exe pack /d "$dir\package" /p $Out /o
Remove-Item $dir -Recurse
Write-Host "Made $Out, version $version, for $Name."
