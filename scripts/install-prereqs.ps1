param([switch]$Preview)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."

function Invoke-SetupStep($Program, [string[]]$Arguments) {
    Write-Host "> $Program $Arguments"
    if ($Preview) { return }
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE). Resolve the error and rerun make prereqs." }
}

function Install-Dependency($Id, $Options = @()) {
    Invoke-SetupStep winget.exe (@('install', '--exact', '--id', $Id, '--source', 'winget',
        '--accept-source-agreements', '--accept-package-agreements') + $Options)
}

function Test-Executable($Name) {
    return [bool](Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue)
}

function Update-SetupPath {
    $env:Path = "$HOME\.cargo\bin;$env:Path;" + [Environment]::GetEnvironmentVariable('Path','Machine') +
        ';' + [Environment]::GetEnvironmentVariable('Path','User') + ";$env:ProgramFiles\7-Zip"
}

Update-SetupPath
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$component = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
if (!(Test-Path $vswhere) -or !(& $vswhere -products '*' -requires $component -property installationPath)) {
    Install-Dependency Microsoft.VisualStudio.2022.BuildTools @('--override',
        '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
}
if (!(Test-Executable rustup.exe)) { Install-Dependency Rustlang.Rustup }
if (!(Test-Executable ffmpeg.exe) -or !(Test-Executable ffprobe.exe)) { Install-Dependency Gyan.FFmpeg }
if (!(Test-Executable node.exe) -or [int](& node.exe -p "process.versions.node.split('.')[0]") -lt 20 -or !(Test-Executable npm.cmd)) {
    Install-Dependency OpenJS.NodeJS.LTS
}
if (!(Test-Executable 7z.exe) -and !(Test-Executable 7zz.exe)) { Install-Dependency 7zip.7zip }
Update-SetupPath
Invoke-SetupStep rustup.exe @('toolchain','install','stable','--profile','minimal')
Invoke-SetupStep rustup.exe @('target','add','wasm32-unknown-unknown','--toolchain','stable')
Invoke-SetupStep cargo.exe @('+stable','build','--locked','--bin','bevaudio')
Invoke-SetupStep npm.cmd @('--prefix','desktop','ci')
Invoke-SetupStep node.exe @('-e','process.exit(Number(parseInt(process.versions.node)<20))')
Invoke-SetupStep ffmpeg.exe @('-version')
Invoke-SetupStep ffprobe.exe @('-version')
Invoke-SetupStep '.\target\debug\bevaudio.exe' @('--help')
if (!$Preview) { Write-Host 'Setup complete. Open a new terminal before running make release.' }
