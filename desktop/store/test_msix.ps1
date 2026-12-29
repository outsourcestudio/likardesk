# Installs the package the way the Store does and checks the app inside it. Needs an
# administrator and trusts a temporary certificate, so run it on a test machine only.
#
#   powershell -File test_msix.ps1 -Package dist\LikarDesk_1.0.0_x64.msix -Out report
param(
    [Parameter(Mandatory)] [string]$Package,
    [Parameter(Mandatory)] [string]$Out
)
. "$PSScriptRoot\common.ps1"

$Engine = 'http://127.0.0.1:18434'
$TestModel = 'all-minilm' # ~46 MB, enough to prove that models can be stored and run

function Wait-Until([string]$What, [int]$Seconds, [scriptblock]$Check) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        try { $value = & $Check } catch { $value = $null }
        if ($value) { Write-Host "OK: $What"; return $value }
        Start-Sleep -Milliseconds 500
    }
    throw "Did not happen within $Seconds s: $What"
}

function Save-Screenshot([string]$Path) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $area.Width, $area.Height
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
    $image.Save($Path)
    $canvas.Dispose(); $image.Dispose()
}

New-Item $Out -ItemType Directory -Force | Out-Null
$Out = Resolve-Path $Out
$identity = Get-Content "$Store\identity.json" -Raw | ConvertFrom-Json
$expected = (Get-Content "$Desktop\engine\upstream.json" -Raw | ConvertFrom-Json).ollama_version.TrimStart('v')
$title = (Get-Content "$Desktop\src-tauri\tauri.conf.json" -Raw -Encoding UTF8 | ConvertFrom-Json).app.windows[0].title

# Only a signed copy can be installed; the package for the Store stays unsigned
$signed = Join-Path $Out 'signed-for-test.msix'
Copy-Item $Package $signed
$cert = New-SelfSignedCertificate -Type Custom -Subject $identity.publisher -KeyUsage DigitalSignature `
    -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(1) `
    -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$cer = Join-Path $Out 'test.cer'
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople' | Out-Null
Invoke-Tool (Find-SdkTool 'signtool.exe') @('sign', '/fd', 'SHA256', '/sha1', $cert.Thumbprint, $signed)

try {
    Add-AppxPackage $signed
    $installed = Get-AppxPackage $identity.name
    Write-Host "Installed $($installed.PackageFullName)"

    Start-Process "shell:AppsFolder\$($installed.PackageFamilyName)!LikarDesk"
    try {
        $app = Wait-Until 'the window opens with the right title' 60 {
            Get-Process likardesk | Where-Object MainWindowTitle -eq $title
        }
        $answer = Wait-Until 'the engine answers' 60 { Invoke-RestMethod "$Engine/api/version" }
        if ($answer.version -ne $expected) { throw "Engine $($answer.version) instead of $expected" }
        $server = Get-CimInstance Win32_Process -Filter "Name='ollama.exe'" | Select-Object -First 1
        if (-not $server.ExecutablePath.StartsWith($installed.InstallLocation)) {
            throw "The engine runs from $($server.ExecutablePath), not from the package"
        }
        Write-Host "OK: engine $($answer.version) runs from the package"

        Invoke-RestMethod "$Engine/api/pull" -Method Post -Body (@{ model = $TestModel; stream = $false } | ConvertTo-Json) | Out-Null
        $reply = Invoke-RestMethod "$Engine/api/embed" -Method Post -Body (@{ model = $TestModel; input = 'fever in children' } | ConvertTo-Json)
        if ($reply.embeddings[0].Count -lt 100) { throw 'The model returned no result' }
        Write-Host 'OK: a model downloads, starts and answers'
    } finally {
        Save-Screenshot (Join-Path $Out 'screen.png')
    }

    $app.CloseMainWindow() | Out-Null
    Wait-Until 'the engine stops with the app' 30 { -not (Get-Process ollama, likardesk -ErrorAction SilentlyContinue) } | Out-Null

    $data = Join-Path $env:LOCALAPPDATA "Packages\$($installed.PackageFamilyName)"
    Get-ChildItem $data -Recurse -Filter '*.sqlite3' | ForEach-Object { Write-Host "Library: $($_.FullName)" }
    Remove-AppxPackage $installed.PackageFullName
    Wait-Until 'uninstalling removes the library and the models' 30 { -not (Test-Path $data) } | Out-Null
} finally {
    Get-AppxPackage $identity.name | Remove-AppxPackage
    Remove-Item "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)", "Cert:\CurrentUser\My\$($cert.Thumbprint)", $cer
}
