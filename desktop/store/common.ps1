$ErrorActionPreference = 'Stop'
$Store = $PSScriptRoot
$Desktop = Split-Path $Store

function Find-SdkTool([string]$Name) {
    $bin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $tool = Get-ChildItem $bin -Directory -Filter '10.*' |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$Name" } |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $tool) { throw "$Name was not found. Install the Windows SDK." }
    $tool
}

# Windows PowerShell does not stop when a program fails
function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    & $Tool @Arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path $Tool -Leaf) failed with code $LASTEXITCODE" }
}
