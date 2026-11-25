# Ruby Performance Budget Measurement Script (Hardened)
# Refuses to write numeric metrics unless a live ruby-desktop.exe process is detected.
param(
    [int]$Minutes = 5,
    [int]$SampleIntervalSeconds = 5
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $RepoRoot "docs\evidence\perf"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$jsonPath = Join-Path $OutDir "perf_metrics.json"
$rawPath = Join-Path $OutDir "perf_raw.txt"

$proc = Get-Process -Name "ruby-desktop" -ErrorAction SilentlyContinue | Select-Object -First 1
$hostCpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
$cores = [Environment]::ProcessorCount

if ($null -eq $proc) {
    $metrics = [ordered]@{
        timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
        host_cpu = $hostCpu
        logical_cores = $cores
        live_process_detected = $false
        status = "UNVERIFIED"
        reason = "ruby-desktop.exe is not running; refused to record non-live or test-suite timings as app performance"
        targets = [ordered]@{
            idle_cpu_pct_max = 2.0
            idle_ram_mb_max = 250.0
            orb_single_core_pct_max = 4.0
            orb_idle_fps_cap = 12
            orb_active_fps_cap = 30
        }
        measured = [ordered]@{
            idle_cpu_avg_pct = "UNVERIFIED"
            idle_cpu_peak_pct = "UNVERIFIED"
            idle_ram_avg_mb = "UNVERIFIED"
            idle_ram_peak_mb = "UNVERIFIED"
            startup_to_orb_ms = "UNVERIFIED"
        }
    }
    $metrics | ConvertTo-Json -Depth 5 | Out-File -Encoding utf8 $jsonPath
    @(
        "Ruby Performance Measurement Log ($(Get-Date -Format 'o'))",
        "Host CPU: $hostCpu ($cores cores)",
        "Live ruby-desktop.exe detected: False",
        "Status: UNVERIFIED (ruby-desktop.exe not running; refused to write metrics)"
    ) | Out-File -Encoding utf8 $rawPath
    Write-Host "UNVERIFIED: ruby-desktop.exe not running. Wrote UNVERIFIED-only files to $OutDir"
    exit 0
}

# Live idle sampling mode (-Minutes 5 default)
$totalSeconds = [Math]::Max(5, $Minutes * 60)
$samples = [Math]::Floor($totalSeconds / $SampleIntervalSeconds)
$cpuSamples = @()
$ramSamples = @()

for ($i = 0; $i -lt $samples; $i++) {
    $cpuStart = $proc.CPU
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $SampleIntervalSeconds
    $proc.Refresh()
    $sw.Stop()
    $cpuDelta = $proc.CPU - $cpuStart
    $cpuPct = [Math]::Round(($cpuDelta / ($sw.Elapsed.TotalSeconds * $cores)) * 100.0, 3)
    $ramMb = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
    $cpuSamples += $cpuPct
    $ramSamples += $ramMb
}

$avgCpu = [Math]::Round(($cpuSamples | Measure-Object -Average).Average, 3)
$peakCpu = [Math]::Round(($cpuSamples | Measure-Object -Maximum).Maximum, 3)
$avgRam = [Math]::Round(($ramSamples | Measure-Object -Average).Average, 2)
$peakRam = [Math]::Round(($ramSamples | Measure-Object -Maximum).Maximum, 2)

# Read startup_to_orb_ms from latest orb_window_first_shown log line
$startupToOrbMs = "UNVERIFIED"
$logDir = Join-Path $env:LOCALAPPDATA "Ruby\logs"
if (Test-Path $logDir) {
    $latestLog = Get-ChildItem -Path $logDir -File | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($latestLog) {
        $match = Select-String -Path $latestLog.FullName -Pattern "orb_window_first_shown" | Select-Object -Last 1
        if ($match -and $match.Line -match "startup_to_orb_ms=(\d+)") {
            $startupToOrbMs = [int64]$Matches[1]
        }
    }
}

$metrics = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
    host_cpu = $hostCpu
    logical_cores = $cores
    live_process_detected = $true
    sample_minutes = $Minutes
    sample_count = $cpuSamples.Count
    status = "MEASURED_ON_DEVICE"
    measured = [ordered]@{
        idle_cpu_avg_pct = $avgCpu
        idle_cpu_peak_pct = $peakCpu
        idle_ram_avg_mb = $avgRam
        idle_ram_peak_mb = $peakRam
        startup_to_orb_ms = $startupToOrbMs
    }
}

$metrics | ConvertTo-Json -Depth 5 | Out-File -Encoding utf8 $jsonPath
@(
    "Ruby Performance Measurement Log ($(Get-Date -Format 'o'))",
    "Host CPU: $hostCpu ($cores cores)",
    "Live ruby-desktop.exe detected: True (PID $($proc.Id))",
    "Sample window: $Minutes min ($($cpuSamples.Count) samples @ ${SampleIntervalSeconds}s)",
    "Idle CPU Avg %: $avgCpu% | Peak %: $peakCpu% (target < 2%)",
    "Idle RAM Avg MB: $avgRam MB | Peak MB: $peakRam MB (target < 250 MB)",
    "Startup-to-orb ms: $startupToOrbMs"
) | Out-File -Encoding utf8 $rawPath
Write-Host "Wrote live perf metrics to $jsonPath and $rawPath"
