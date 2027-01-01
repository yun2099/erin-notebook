#Requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '../..')).FullName
$exe = Join-Path $repo 'target/x86_64-pc-windows-msvc/release/erin-notebook.exe'
$sample = [System.IO.File]::ReadAllBytes((Join-Path $repo 'examples/sync.json'))
$folder = Join-Path ([System.IO.Path]::GetTempPath()) ("에린 수첩 " + [guid]::NewGuid().ToString('N'))
$portable = Join-Path $folder 'erin-notebook.exe'
$endpoint = Join-Path $folder 'data/endpoint.txt'
$csvFile = Join-Path $folder '재고.csv'
$app = $null
$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 8000)

# The test directory contains only the executable when the application starts.
New-Item -ItemType Directory -Path $folder | Out-Null
try {
    Copy-Item -LiteralPath $exe -Destination $portable
    try {
        $listener.ExclusiveAddressUse = $true
        $listener.Start()
    } catch [System.Net.Sockets.SocketException] {
        Write-Warning "Could not reserve port 8000. Continuing with the application's chosen port."
        $listener.Stop()
        $listener = $null
    }

    $app = Start-Process -FilePath $portable -ArgumentList '--portable', '--no-browser' -WorkingDirectory $folder -PassThru
    $http = @{ NoProxy = $true; MaximumRedirection = 0; TimeoutSec = 10 }
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    $baseUrl = ''
    while ([DateTime]::UtcNow -lt $deadline) {
        if ($app.HasExited) {
            throw "Portable startup failed with exit code $($app.ExitCode)."
        }
        if (Test-Path -LiteralPath $endpoint -PathType Leaf) {
            try {
                $candidate = [System.IO.File]::ReadAllText($endpoint).Trim().TrimEnd('/')
                if ($candidate -cmatch '^http://127\.0\.0\.1:[1-9][0-9]{0,4}$') {
                    if ($null -ne $listener -and ([uri]$candidate).Port -eq 8000) {
                        throw 'The application did not fall back from the occupied port.'
                    }
                    $page = Invoke-WebRequest @http -Uri "$candidate/"
                    if ($page.StatusCode -eq 200 -and $page.RawContentLength -gt 0) {
                        $baseUrl = $candidate
                        break
                    }
                }
            } catch [System.IO.IOException], [System.Net.Http.HttpRequestException] {
                # The server may still be writing its endpoint or starting its HTTP listener.
            }
        }
        Start-Sleep -Milliseconds 200
    }
    if (!$baseUrl) { throw 'Portable startup timed out waiting for data/endpoint.txt and the embedded page.' }
    if (!(Test-Path -LiteralPath (Join-Path $folder 'data/erin.sqlite3') -PathType Leaf)) {
        throw 'The portable database was not created next to the executable.'
    }
    Write-Host "Portable server ready at $baseUrl"
    $second = Start-Process -FilePath $portable -ArgumentList '--portable', '--no-browser' -WorkingDirectory $folder -PassThru
    try {
        if (!$second.WaitForExit(10000)) {
            Stop-Process -InputObject $second -Force -ErrorAction SilentlyContinue
            throw 'A second launch did not reuse the running server.'
        }
        if ($second.ExitCode -ne 0 -or [System.IO.File]::ReadAllText($endpoint).Trim() -ne $baseUrl) {
            throw 'A second launch changed the running server address or failed.'
        }
    } finally {
        $second.Dispose()
    }

    $post = @{
        Method = 'Post'
        ContentType = 'application/json; charset=utf-8'
        Headers = @{ Origin = $baseUrl }
    }
    $sync = Invoke-RestMethod @http @post -Uri "$baseUrl/api/sync" -Body $sample
    if ($sync.status -ne 'ok' -or $sync.character_id -lt 1 -or $sync.run_id -lt 1) {
        throw 'The sample inventory sync did not complete.'
    }
    $query = "character_id=$($sync.character_id)"
    $inventory = Invoke-RestMethod @http -Uri "$baseUrl/api/inventory?$query"
    $ore = @($inventory.rows | Where-Object -Property name -EQ '철광석')
    if ($inventory.rows.Count -ne 4 -or $ore.Count -ne 1 -or
        $ore[0].bag -ne 60 -or $ore[0].personal -ne 24 -or
        $ore[0].shared -ne 16 -or $ore[0].total -ne 100) {
        throw 'Unexpected inventory totals for examples/sync.json.'
    }

    Invoke-WebRequest @http -Uri "$baseUrl/api/inventory.csv?$query" -OutFile $csvFile
    $bytes = [System.IO.File]::ReadAllBytes($csvFile)
    if ($bytes.Length -lt 3 -or $bytes[0] -ne 0xef -or $bytes[1] -ne 0xbb -or $bytes[2] -ne 0xbf) {
        throw 'Missing UTF-8 BOM in the inventory CSV.'
    }
    $csv = [System.Text.UTF8Encoding]::new($false, $true).GetString($bytes, 3, $bytes.Length - 3)
    if (!$csv.EndsWith([System.Environment]::NewLine)) { throw 'Missing CSV line terminator.' }
    $csvOre = @(ConvertFrom-Csv -InputObject $csv | Where-Object -Property '아이템명' -EQ '철광석')
    if ($csvOre.Count -ne 1 -or $csvOre[0].'총합' -ne '100') { throw 'CSV totals differ from the inventory API.' }

    $retry = & (Join-Path $repo 'windows-rust/send-sync.ps1') -Path (Join-Path $repo 'examples/sync.json') -EndpointFile $endpoint
    if ($retry.status -ne 'ok' -or $retry.character_id -ne $sync.character_id -or $retry.run_id -le $sync.run_id) {
        throw 'The optional PowerShell helper failed to import a second snapshot.'
    }
    Invoke-RestMethod @http @post -Uri "$baseUrl/api/shutdown" -Body '{}' | Out-Null
    if (!$app.WaitForExit(10000)) { throw 'Shutdown did not finish in 10 seconds.' }
    if ($app.ExitCode -ne 0) { throw "Shutdown failed with exit code $($app.ExitCode)." }
    if (Test-Path -LiteralPath $endpoint) { throw 'Shutdown did not remove the endpoint file.' }
    Write-Host 'Portable application smoke test passed.'
} finally {
    if ($null -ne $listener) { $listener.Stop() }
    if ($null -ne $app) {
        if (!$app.HasExited) {
            Stop-Process -InputObject $app -Force -ErrorAction SilentlyContinue
            $null = $app.WaitForExit(5000)
        }
        $app.Dispose()
    }
    Remove-Item -LiteralPath $folder -Recurse -Force
}
