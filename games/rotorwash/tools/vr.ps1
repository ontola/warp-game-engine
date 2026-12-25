# Chopper Duo in a headset on Windows: build, fetch the OpenXR loader once,
# start the game on the PC's OpenXR runtime (Virtual Desktop, Quest Link,
# SteamVR). Start the headset's PC link first.
#   powershell -ExecutionPolicy Bypass -File games\rotorwash\tools\vr.ps1 [-Hot] [-Scale 0.73]
param([switch]$Hot, [switch]$AtObjective, [double]$Scale = 0.73)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\..\..\.."
Push-Location $root
try {
    cargo build --release -p rotorwash-app
    if ($LASTEXITCODE -ne 0) { throw "build failed" }
    $dll = Join-Path $root 'target\release\openxr_loader.dll'
    if (-not (Test-Path $dll)) {
        # Khronos' loader (Apache 2.0), the same file every OpenXR game ships.
        $version = '1.1.54'
        $zip = Join-Path $env:TEMP "openxr_loader_windows-$version.zip"
        Invoke-WebRequest "https://github.com/KhronosGroup/OpenXR-SDK-Source/releases/download/release-$version/openxr_loader_windows-$version.zip" -OutFile $zip
        $dir = Join-Path $env:TEMP "openxr_loader_$version"
        Expand-Archive $zip -DestinationPath $dir -Force
        Copy-Item (Join-Path $dir 'x64\bin\openxr_loader.dll') $dll
    }
    $env:RW_XR_SCALE = "$Scale"
    $gameArgs = @('--vr')
    if ($Hot) { $gameArgs += '--hot' }
    if ($AtObjective) { $gameArgs += '--at-objective' }
    & (Join-Path $root 'target\release\rotorwash.exe') @gameArgs
} finally { Pop-Location }
