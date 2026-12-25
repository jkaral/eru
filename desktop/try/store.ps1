# Install the Store package on this computer with a throwaway certificate, use it the way a
# person and an AI app would, and remove it. Needs Windows PowerShell 5 as administrator.
param([string]$Package)
$ErrorActionPreference = 'Stop'
$Package = (Resolve-Path $Package).Path
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($Package)
$reader = New-Object IO.StreamReader ($zip.GetEntry('AppxManifest.xml').Open())
$identity = ([xml]$reader.ReadToEnd()).Package.Identity
$reader.Close(); $zip.Dispose()

# The Store signs the real one. Here a certificate made on the spot stands in for it.
$test = "$env:TEMP\eru-test.msix"
Copy-Item $Package $test -Force
$cert = New-SelfSignedCertificate -Type Custom -Subject $identity.Publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
Export-Certificate -Cert $cert -FilePath "$env:TEMP\eru.cer" | Out-Null
Import-Certificate -FilePath "$env:TEMP\eru.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $test
if ($LASTEXITCODE -ne 0) { throw 'could not sign the test copy' }
Add-AppxPackage $test
$installed = Get-AppxPackage $identity.Name
$alias = "$env:LOCALAPPDATA\Microsoft\WindowsApps\eru.exe"
Write-Host "Installed $($installed.PackageFullName)"

# AI apps start eru by an address without a version in it.
& $alias --version
if ($LASTEXITCODE -ne 0) { throw 'the eru command does not run' }

# Notes, and a settings file for each AI app: one that exists, one that doesn't yet.
$notes = "$env:TEMP\eru-notes"
New-Item -ItemType Directory -Force $notes, "$env:APPDATA\Claude", "$env:APPDATA\Code\User", "$env:USERPROFILE\.cursor" | Out-Null
Set-Content "$notes\graphs.md" "# Graphs`nDijkstra's algorithm uses a priority queue."
[IO.File]::WriteAllText("$env:APPDATA\Claude\claude_desktop_config.json", '{"theme":"dark"}')
Remove-Item "$env:APPDATA\Code\User\mcp.json" -ErrorAction SilentlyContinue
# Claude Desktop from the Store reads this one instead.
$claude = "$env:LOCALAPPDATA\Packages\Claude_test\LocalCache\Roaming\Claude"
New-Item -ItemType Directory -Force $claude | Out-Null
[IO.File]::WriteAllText("$claude\claude_desktop_config.json", '{}')
& $alias init $notes
& $alias index
if ($LASTEXITCODE -ne 0) { throw 'reading the notes failed' }
$data = "$env:LOCALAPPDATA\Packages\$($installed.PackageFamilyName)\LocalState"
if (-not (Test-Path "$data\data\eru.db")) { throw "no database in $data" }

$problems = @()
foreach ($app in @(
        @{ id = 'claude-desktop'; file = "$env:APPDATA\Claude\claude_desktop_config.json"; key = 'mcpServers' },
        @{ id = 'claude-desktop'; file = "$claude\claude_desktop_config.json"; key = 'mcpServers' },
        @{ id = 'cursor'; file = "$env:USERPROFILE\.cursor\mcp.json"; key = 'mcpServers' })) {
    & $alias connect $app.id
    if (-not (Test-Path $app.file)) { $problems += "$($app.id): $($app.file) isn't there for other apps"; continue }
    $settings = Get-Content $app.file -Raw | ConvertFrom-Json
    $command = $settings.($app.key).eru.command
    if ($command -ne $alias) { $problems += "$($app.id): starts '$command'" }
    Write-Host "$($app.id): $command"
}
# Windows would hide a new file from the other app, so eru has to say what to do instead.
$ErrorActionPreference = 'Continue'
$message = & $alias connect vscode 2>&1 | Out-String
$code = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($code -eq 0 -or $message -notlike '*no settings file yet*') { $problems += "vscode without settings: $message" }
if ((Get-Content "$env:APPDATA\Claude\claude_desktop_config.json" -Raw | ConvertFrom-Json).theme -ne 'dark') { $problems += 'other settings were lost' }

# Talk to it the way Claude and Cursor do: Node starts the command and uses its input and output.
$env:ERU_COMMAND = $alias
@'
const p = require('child_process').spawn(process.env.ERU_COMMAND, ['serve'], { windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
const send = (m) => p.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...m }) + '\n');
const fail = (why) => { console.error(why); p.kill(); process.exit(1); };
setTimeout(() => fail('eru did not answer'), 30000);
p.on('error', (e) => fail(String(e)));
let text = '';
p.stdout.on('data', (d) => {
  text += d;
  let i;
  while ((i = text.indexOf('\n')) >= 0) {
    const m = JSON.parse(text.slice(0, i)); text = text.slice(i + 1);
    if (m.id === 1) {
      send({ method: 'notifications/initialized' });
      send({ id: 2, method: 'tools/call', params: { name: 'search_notes', arguments: { query: 'Dijkstra' } } });
    }
    if (m.id === 2) {
      const answer = JSON.stringify(m.result || m.error);
      if (!answer.includes('priority queue')) fail('wrong answer: ' + answer);
      console.log('An AI app found the note through the Store version.');
      p.kill(); process.exit(0);
    }
  }
});
send({ id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'try', version: '1' } } });
'@ | Set-Content "$env:TEMP\ask.js"
node "$env:TEMP\ask.js"
if ($LASTEXITCODE -ne 0) { $problems += 'an AI app could not use eru' }
Get-Process eru -ErrorAction SilentlyContinue | Stop-Process -Force

# Someone who used the normal version before: this app still starts another program.
Set-Content "$env:USERPROFILE\.cursor\mcp.json" '{"mcpServers":{"eru":{"command":"C:\\Windows\\notepad.exe","args":["serve"]}}}'

# The window, opened from the Start menu.
Start-Process "shell:AppsFolder\$($installed.PackageFamilyName)!App"
$port = $null
foreach ($i in 1..60) {
    $server = Get-CimInstance Win32_Process -Filter "Name='eru.exe'" | Where-Object CommandLine -like '*ui --app*' | Select-Object -First 1
    if ($server) { $port = (Get-NetTCPConnection -State Listen -OwningProcess $server.ProcessId -ErrorAction SilentlyContinue).LocalPort }
    if ($port) { break }
    Start-Sleep 1
}
if (-not $port) { $problems += 'the window did not open' } else {
    Start-Sleep 5
    $state = (Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$port/api/state").Content
    Write-Host $state
    # The window has to use the same notes and address as the AI apps.
    $state = $state | ConvertFrom-Json
    if (-not ($state.folders -like '*\eru-notes')) { $problems += "the window doesn't see the notes" }
    if (($state.snippet | ConvertFrom-Json).mcpServers.eru.command -ne $alias) { $problems += "the window offers $($state.snippet)" }
    if (($state.apps | Where-Object id -eq 'claude-desktop').status -ne 'connected') { $problems += "the window doesn't see that Claude Desktop is connected" }
    if (($state.apps | Where-Object id -eq 'cursor').status -ne 'moved') { $problems += "the window doesn't notice that Cursor starts another program" }
    Start-Sleep 8
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $b.Width, $b.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
    $image.Save("$PWD\screenshot.png")
}
Get-Process eru-app -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
if (Get-Process eru -ErrorAction SilentlyContinue) { $problems += 'eru kept running after the window closed' }

Remove-AppxPackage $installed.PackageFullName
Start-Sleep 2
if (Test-Path $data) { $problems += "uninstalling left $data" }

# Microsoft's own checks, the ones the Store starts with. Optional ones are only shown.
$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
& $kit reset | Out-Null
& $kit test -appxpackagepath $test -reportoutputpath "$PWD\certification.xml" | Out-Null
$tests = ([xml](Get-Content "$PWD\certification.xml")).SelectNodes('//TEST')
if ($tests.Count -eq 0) { $problems += "Microsoft's checks did not run" }
foreach ($t in $tests) {
    $result = $t.SelectSingleNode('RESULT').InnerText.Trim()
    if ($result -eq 'PASS') { continue }
    $why = ($t.SelectNodes('.//MESSAGE') | Select-Object -First 3 | ForEach-Object { $_.TEXT }) -join ' '
    Write-Host "Microsoft's check '$($t.NAME)': $result (optional: $($t.OPTIONAL)). $why"
    if ($result -eq 'FAIL' -and $t.OPTIONAL -ne 'TRUE') { $problems += "Microsoft's check '$($t.NAME)' failed" }
}

if ($problems) { $problems | ForEach-Object { Write-Host "PROBLEM: $_" }; exit 1 }
Write-Host 'The Store version works.'
