# Neural TAA experiment (engine/docs/log/2026-12-24-neural-taa.md): capture
# training and test clips with terrain_fly --neural-capture. Per clip: the
# temporal-quality inputs, native TAA output and a K-sample reference.
# Usage (repository root, release build of terrain_fly):
#   pwsh engine/tools/neural-taa-capture.ps1 -Out C:\dev\perf\2026-12-24-neural-taa
param(
    [string]$Out = "build/neural-taa",
    [string]$Exe = "target/release/examples/terrain_fly.exe",
    [string]$Size = "640x360",
    [int]$Frames = 40,
    [int]$Samples = 64,
    [string[]]$Only = @()
)
# Not "Stop": Windows PowerShell 5.1 would turn the exe's stderr into a fatal
# error. Failures are caught by the exit code below.
$ErrorActionPreference = "Continue"
$world = @("--style", "alpine", "--regions", "polder", "--town", "--seed", "1", "--size", $Size, "--dump-warm", "30", "--no-hud")
$clips = [ordered]@{
    "forest_pan"  = @("--at", "0,1150,1.7,0,-0.05", "--pan", "0.3")
    "near_pan"    = @("--at", "60,1600,1.7,0.3,0", "--pan", "-0.4")
    "forest_walk" = @("--at", "0,1150,1.7,0,-0.05", "--dump-forward", "--speed", "2")
    "hill_pan"    = @("--at", "-550,1500,40,-1.57,-0.15", "--pan", "0.15")
}
foreach ($name in $clips.Keys) {
    if ($Only.Count -gt 0 -and -not ($Only -contains $name)) { continue }
    $cam = $clips[$name]
    $dir = Join-Path $Out $name
    New-Item -ItemType Directory -Force $dir | Out-Null
    $runs = [ordered]@{
        "in"  = @("--upscale", "temporal-quality")
        "taa" = @("--upscale", "native", "--taa", "1")
        "ref" = @("--upscale", "native", "--taa", "0", "--ref-samples", "$Samples")
    }
    foreach ($run in $runs.Keys) {
        $target = Join-Path $dir $run
        $t = [Diagnostics.Stopwatch]::StartNew()
        & $Exe @world @cam @($runs[$run]) --neural-capture $Frames $target *> (Join-Path $dir "$run.log")
        if ($LASTEXITCODE -ne 0) { throw "$name/$run failed, see $dir/$run.log" }
        "{0}/{1}: {2:n1} s" -f $name, $run, $t.Elapsed.TotalSeconds
    }
    tar -cf (Join-Path $Out "$name.tar") -C $Out $name
}
