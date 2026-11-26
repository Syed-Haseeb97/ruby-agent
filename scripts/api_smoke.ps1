# Ruby API Skills Smoke Test
# Hits each manifest's smoke_url once and writes docs/evidence/apis/smoke.json
# Records status, latency_ms, and ok/dead; or UNVERIFIED if offline / no network.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ManifestDir = Join-Path $RepoRoot "skills\apis"
$OutDir = Join-Path $RepoRoot "docs\evidence\apis"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutFile = Join-Path $OutDir "smoke.json"

$manifests = Get-ChildItem -Path $ManifestDir -Filter "*.toml" | Sort-Object Name
$results = @()

foreach ($file in $manifests) {
    $raw = Get-Content -Path $file.FullName -Raw
    $id = if ($raw -match '(?m)^id\s*=\s*"([^"]+)"') { $Matches[1] } else { $file.BaseName }
    $smokeUrl = if ($raw -match '(?m)^smoke_url\s*=\s*"([^"]+)"') { $Matches[1] } else { $null }

    if ([string]::IsNullOrWhiteSpace($smokeUrl)) {
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $null
            status = "UNVERIFIED"
            http_status = $null
            latency_ms = $null
            error = "Missing smoke_url in manifest"
        }
        continue
    }

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $resp = Invoke-WebRequest -Uri $smokeUrl -Method Get -Headers @{
            "Accept" = "application/json"
            "User-Agent" = "RubyAssistant-Smoke/0.1"
        } -TimeoutSec 8 -UseBasicParsing
        $sw.Stop()
        $ct = $resp.Headers["Content-Type"]
        $isJson = ($ct -and $ct -match "json")
        $state = if ($resp.StatusCode -ge 200 -and $resp.StatusCode -lt 300 -and $isJson) { "ok" } else { "dead" }
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $smokeUrl
            status = $state
            http_status = [int]$resp.StatusCode
            latency_ms = [int64]$sw.ElapsedMilliseconds
            content_type = $ct
        }
    }
    catch {
        $sw.Stop()
        $msg = $_.Exception.Message
        $statusCode = $null
        if ($_.Exception.Response) {
            try { $statusCode = [int]$_.Exception.Response.StatusCode } catch {}
        }
        $isOffline = ($null -eq $statusCode) -and ($msg -match "Unable to connect|NameResolutionFailure|No such host|timed out|could not be resolved|ConnectFailure|offline|SSL")
        $state = if ($isOffline) { "UNVERIFIED" } else { "dead" }
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $smokeUrl
            status = $state
            http_status = $statusCode
            latency_ms = [int64]$sw.ElapsedMilliseconds
            error = $msg
        }
    }
}

$okCount = @($results | Where-Object { $_.status -eq "ok" }).Count
$deadCount = @($results | Where-Object { $_.status -eq "dead" }).Count
$unverifiedCount = @($results | Where-Object { $_.status -eq "UNVERIFIED" }).Count

$summary = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
    total = $results.Count
    ok = $okCount
    dead = $deadCount
    unverified = $unverifiedCount
    overall = if ($deadCount -gt 0) { "PARTIAL_OR_DEAD" } elseif ($unverifiedCount -eq $results.Count) { "UNVERIFIED" } else { "OK" }
    results = $results
}

$summary | ConvertTo-Json -Depth 5 | Out-File -Encoding utf8 $OutFile
Write-Host "API smoke complete: total=$($results.Count) ok=$okCount dead=$deadCount unverified=$unverifiedCount -> $OutFile"
