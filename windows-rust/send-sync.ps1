#Requires -Version 5.1
# Start erin-notebook.exe first. Run this script on the same Windows machine.
# .\windows-rust\send-sync.ps1 -Path .\examples\sync.json
# .\windows-rust\send-sync.ps1 -Path .\inventory.json -EndpointFile .\data\endpoint.txt
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateNotNullOrEmpty()]
    [string] $Path,

    [ValidateNotNullOrEmpty()]
    [string] $EndpointFile
)

$ErrorActionPreference = 'Stop'
$utf8 = [System.Text.UTF8Encoding]::new($false, $true)

if (-not $PSBoundParameters.ContainsKey('EndpointFile')) {
    if (-not $env:LOCALAPPDATA) {
        throw 'LOCALAPPDATA를 찾을 수 없습니다. -EndpointFile로 앱의 endpoint.txt를 지정하세요.'
    }
    $EndpointFile = Join-Path $env:LOCALAPPDATA 'ErinNotebook\endpoint.txt'
}

if (-not (Test-Path -LiteralPath $EndpointFile -PathType Leaf)) {
    throw "먼저 에린 수첩을 실행하세요. 휴대 모드는 -EndpointFile로 실행 파일 옆 data\endpoint.txt를 지정하세요. ($EndpointFile)"
}
$endpoint = Get-Item -LiteralPath $EndpointFile
if ($endpoint -isnot [System.IO.FileInfo] -or $endpoint.Length -gt 256) {
    throw '앱의 endpoint.txt 파일을 확인하세요.'
}

# Use only the detected port. Never use file content as a destination URL.
$address = $utf8.GetString([System.IO.File]::ReadAllBytes($endpoint.FullName)).TrimStart([char]0xFEFF).Trim()
$matchPort = [regex]::Match($address, '\Ahttp://127\.0\.0\.1:([1-9][0-9]{0,4})\z')
if (-not $matchPort.Success -or [int]$matchPort.Groups[1].Value -gt 65535) {
    throw 'endpoint.txt에는 http://127.0.0.1 및 유효한 포트 번호만 허용됩니다.'
}
$port = [int]$matchPort.Groups[1].Value
$destination = [Uri]::new("http://127.0.0.1:$port/api/sync")

if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
    throw "재고 JSON 파일을 찾을 수 없습니다. ($Path)"
}
$file = Get-Item -LiteralPath $Path
if ($file -isnot [System.IO.FileInfo] -or $file.Length -gt (32MB + 3)) {
    throw '최대 32 MiB의 재고 JSON 파일을 지정하세요.'
}
try {
    $json = $utf8.GetString([System.IO.File]::ReadAllBytes($file.FullName)).TrimStart([char]0xFEFF)
    if (-not $json.TrimStart().StartsWith('{')) { throw 'Expected a JSON object.' }
    $payload = ConvertFrom-Json -InputObject $json
} catch {
    throw '재고 파일은 UTF-8로 저장한 JSON 객체 한 개여야 합니다.'
}
if (-not ($payload.account -and $payload.server -and $payload.character -and $payload.locations)) {
    throw '재고 JSON에서 account, server, character, locations 항목을 확인하세요.'
}

Add-Type -AssemblyName System.Net.Http
$handler = [System.Net.Http.HttpClientHandler]::new()
$handler.AllowAutoRedirect = $false
$handler.UseProxy = $false
$handler.UseCookies = $false
$client = [System.Net.Http.HttpClient]::new($handler)
$client.Timeout = [TimeSpan]::FromSeconds(30)
# Keep IDs and timestamps intact without a PowerShell JSON serialization round trip.
$body = [System.Net.Http.StringContent]::new($json, $utf8, 'application/json')
$response = $null
try {
    try {
        $response = $client.PostAsync($destination, $body).GetAwaiter().GetResult()
        $text = $response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    } catch {
        throw "로컬 앱에 전송하지 못했습니다. 에린 수첩 실행 상태와 포트 $port 정보를 확인하세요."
    }
    $statusCode = [int]$response.StatusCode
    if ($statusCode -ge 300 -and $statusCode -lt 400) {
        throw "리디렉션을 차단했습니다. HTTP $statusCode"
    }
    try {
        $result = ConvertFrom-Json -InputObject $text
    } catch {
        throw "로컬 앱의 JSON 응답을 확인할 수 없습니다. HTTP $statusCode"
    }
    if (-not $response.IsSuccessStatusCode) {
        throw "동기화 요청 오류 (HTTP $statusCode) $($result.detail)"
    }
    if (-not ($result.run_id -and $result.character_id) -or $result.status -notin 'ok', 'partial', 'failed') {
        throw '로컬 앱의 동기화 응답 형식을 확인하세요.'
    }
    if ($result.status -eq 'failed') {
        throw "모든 위치의 조회가 실패했습니다. 동기화 기록 $($result.run_id)을 확인하세요."
    }
    if ($result.status -eq 'partial') {
        Write-Warning "일부 위치만 저장했습니다. 동기화 기록 $($result.run_id)을 확인하세요."
    }
    $result
} finally {
    if ($null -ne $response) { $response.Dispose() }
    $body.Dispose()
    $client.Dispose()
}
