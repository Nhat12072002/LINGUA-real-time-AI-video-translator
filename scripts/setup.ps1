# Checks what is needed to build LINGUA, and installs the packages of the interface.
# It changes nothing outside of this folder: for a missing program it prints the command that installs it.
#
#   powershell -ExecutionPolicy Bypass -File scripts/setup.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$missing = 0

function Show-Result([bool]$Good, [string]$Name, [string]$Found, [string]$Help) {
    if ($Good) { Write-Host "  ok       $Name $Found"; return }
    Write-Host "  missing  $Name" -ForegroundColor Yellow
    Write-Host "           $Help"
    $script:missing++
}

function Get-ToolVersion([string]$Command) {
    if (-not (Get-Command $Command -ErrorAction SilentlyContinue)) { return $null }
    if ("$(& $Command --version)" -match '(\d+)\.(\d+)(\.\d+)?') { return [version]$Matches[0] }
    return $null
}

Write-Host 'LINGUA needs:'
$node = Get-ToolVersion 'node'
Show-Result ($node -ge [version]'22.12') 'Node.js 22.12 or newer' "($node)" 'winget install OpenJS.NodeJS.LTS'
$rust = Get-ToolVersion 'rustc'
Show-Result ($rust -ge [version]'1.94') 'Rust 1.94 or newer' "($rust)" 'winget install Rustlang.Rustup   or   rustup update stable'

# The linker itself says more than the list of installed components, which can be incomplete.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$places = if (Test-Path $vswhere) { & $vswhere -all -products * -property installationPath }
$linker = $places | ForEach-Object { Get-Item "$_\VC\Tools\MSVC\*\bin\Hostx64\x64\link.exe" -ErrorAction SilentlyContinue }
Show-Result ([bool]$linker) 'C++ build tools of Visual Studio' "($(@($linker)[-1].VersionInfo.ProductVersion))" `
    'winget install Microsoft.VisualStudio.2022.BuildTools   then choose "Desktop development with C++"'

$key = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$webview = foreach ($place in "HKLM:\SOFTWARE\WOW6432Node\$key", "HKLM:\SOFTWARE\$key", "HKCU:\SOFTWARE\$key") {
    if (Test-Path $place) { (Get-ItemProperty $place).pv }
}
Show-Result ([bool]$webview) 'WebView2' "($(@($webview)[0]))" 'winget install Microsoft.EdgeWebView2Runtime'

if ($missing -gt 0) {
    Write-Host "`nInstall what is missing, open a new terminal and start this script again."
    exit 1
}

Write-Host "`nInstalling the packages of the interface"
Push-Location $root
try {
    npm ci
    if ($LASTEXITCODE -ne 0) { throw 'npm ci has failed.' }
} finally {
    Pop-Location
}
Write-Host "`nReady."
Write-Host '  npm run preview:ui   the interface with sample data, in the browser'
Write-Host '  npm run app          the application. The first build takes a while'
Write-Host '  npm run release      the setup program and the portable folder'
