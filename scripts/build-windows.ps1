[CmdletBinding()]
param(
    [switch] $Cuda,
    [switch] $NoZip,
    [switch] $NoInstaller,
    [string] $LlamaDir = ''
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $argsList = @('xtask', 'bundle-windows')
    if ($Cuda) {
        $argsList += '--cuda'
    }
    if (-not $NoZip) {
        $argsList += '--zip'
    }
    if (-not $NoInstaller) {
        $argsList += '--installer'
    }
    if ($LlamaDir) {
        $argsList += @('--llama-dir', $LlamaDir)
    }

    & cargo @argsList
    if ($LASTEXITCODE -ne 0) {
        throw "Windows packaging failed with exit code $LASTEXITCODE."
    }
} finally {
    Pop-Location
}
