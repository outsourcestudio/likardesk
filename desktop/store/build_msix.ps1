# Builds the unsigned package for the Microsoft Store: the app, the guideline lists and
# the AI engine in one file. The Store signs it after certification.
#
#   powershell -File build_msix.ps1 -App ..\src-tauri\target\release\likardesk.exe -Engine likardesk-engine-windows-x86_64.tar.gz -Out dist
param(
    [Parameter(Mandatory)] [string]$App,
    [Parameter(Mandatory)] [string]$Engine,
    [Parameter(Mandatory)] [string]$Out
)
. "$PSScriptRoot\common.ps1"

$identity = Get-Content "$Store\identity.json" -Raw | ConvertFrom-Json
$appVersion = (Get-Content "$Desktop\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version
if ($identity.publisher -eq 'CN=LikarDesk Test') {
    Write-Warning 'Test identity: this package cannot be uploaded to the Store. See desktop/store/README.md.'
} elseif ($appVersion.StartsWith('0.')) {
    throw "The Store does not accept version $appVersion : the first number cannot be 0."
}

New-Item $Out -ItemType Directory -Force | Out-Null
$work = Join-Path $Out 'work'
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$stage = Join-Path $work 'package'
New-Item "$stage\packs", "$stage\ollama" -ItemType Directory -Force | Out-Null

Copy-Item $App "$stage\likardesk.exe"
Copy-Item "$Desktop\..\packs\*.json" "$stage\packs"
Copy-Item "$Desktop\..\LICENSE", "$Desktop\..\NOTICE", "$Desktop\..\TRADEMARK.md" $stage
Invoke-Tool "$env:SystemRoot\System32\tar.exe" @('-xzf', $Engine, '-C', "$stage\ollama")
if (-not (Test-Path "$stage\ollama\ollama.exe")) { throw 'The engine archive does not contain ollama.exe' }

$manifest = Get-Content "$Store\AppxManifest.xml" -Raw
$values = @{
    name = $identity.name
    publisher = $identity.publisher
    publisherDisplayName = $identity.publisherDisplayName
    version = "$appVersion.0" # the fourth number belongs to the Store
}
foreach ($key in $values.Keys) {
    $manifest = $manifest.Replace("{$key}", [Security.SecurityElement]::Escape($values[$key]))
}
$manifestPath = Join-Path (Resolve-Path $stage) 'AppxManifest.xml'
[IO.File]::WriteAllText($manifestPath, $manifest)

# Index the icons alone, so that the engine files are not treated as app resources
New-Item "$work\icons" -ItemType Directory | Out-Null
Copy-Item "$Store\Assets" "$work\icons\Assets" -Recurse
Invoke-Tool (Find-SdkTool 'makepri.exe') @('new', '/pr', "$work\icons", '/cf', "$Store\priconfig.xml", '/mn', $manifestPath, '/of', "$stage\resources.pri", '/o')
Copy-Item "$Store\Assets" "$stage\Assets" -Recurse

$package = Join-Path $Out "LikarDesk_${appVersion}_x64.msix"
Invoke-Tool (Find-SdkTool 'makeappx.exe') @('pack', '/d', $stage, '/p', $package, '/o')
Remove-Item $work -Recurse -Force
'{0}: {1:N1} MB' -f (Split-Path $package -Leaf), ((Get-Item $package).Length / 1MB)
