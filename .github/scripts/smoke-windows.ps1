#Requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '../..')).FullName
$exe = Join-Path $repo 'target/x86_64-pc-windows-msvc/release/erin-notebook.exe'
$sample = [System.IO.File]::ReadAllBytes((Join-Path $repo 'examples/sync.json'))
$root = Join-Path ([System.IO.Path]::GetTempPath()) ("에린 수첩 " + [guid]::NewGuid().ToString('N'))
$folder = Join-Path $root '휴대용 앱'
$cliBin = Join-Path $root '모의 도구'
$localData = Join-Path $root 'Local'
$portable = Join-Path $folder 'erin-notebook.exe'
$endpoint = Join-Path $folder 'data/endpoint.txt'
$csvFile = Join-Path $folder '재고.csv'
$http = @{ NoProxy = $true; MaximumRedirection = 0; TimeoutSec = 10 }
$app = $null
$listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 8000)

# Refuse to run the smoke script on a computer with the game CLI installed.
$cliName = 'MabinogiMobile_CLI.exe'
$defaultCli = Join-Path 'C:\Nexon\MabinogiMobile' $cliName
if (Get-Command -Name $cliName -CommandType Application -ErrorAction SilentlyContinue) {
    throw 'The game CLI is on PATH. Run this test on an isolated Windows runner.'
}

function Start-PortableServer([ValidateSet('legacy', 'windows')][string]$FixtureMode = 'legacy') {
    if (Test-Path -LiteralPath $defaultCli) {
        throw 'The game CLI is installed. Run this test on an isolated Windows runner.'
    }
    # Restrict discovery to the empty directory or the CI fixture. Never change
    # the invoking shell's environment or inherit other CLI search directories.
    $start = [System.Diagnostics.ProcessStartInfo]::new($portable)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $folder
    $start.ArgumentList.Add('--portable')
    $start.ArgumentList.Add('--no-browser')
    $start.Environment['PATH'] = $cliBin
    $start.Environment['LOCALAPPDATA'] = $localData
    $start.Environment['ERIN_CI_FIXTURE'] = $FixtureMode
    return [System.Diagnostics.Process]::Start($start)
}

function Wait-PortableServer($app) {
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
    return $baseUrl
}

function Stop-PortableServer($app, $baseUrl) {
    $post = @{ Method = 'Post'; ContentType = 'application/json'; Headers = @{ Origin = $baseUrl } }
    Invoke-RestMethod @http @post -Uri "$baseUrl/api/shutdown" -Body '{}' | Out-Null
    if (!$app.WaitForExit(10000)) { throw 'Shutdown did not finish in 10 seconds.' }
    if ($app.ExitCode -ne 0) { throw "Shutdown failed with exit code $($app.ExitCode)." }
    if (Test-Path -LiteralPath $endpoint) { throw 'Shutdown did not remove the endpoint file.' }
}

function Wait-Fixture($app, $baseUrl, $logFile) {
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while ([DateTime]::UtcNow -lt $deadline) {
        if ($app.HasExited) { throw 'The server exited during automatic CLI detection.' }
        # Confirm discovery before making any CLI API requests.
        if ((Test-Path -LiteralPath $logFile) -and
            (Get-Content -LiteralPath $logFile) -ccontains 'capabilities') {
            $state = Invoke-RestMethod @http -Uri "$baseUrl/api/cli/status"
            if ($state.state -ceq 'connected' -and $state.capabilities_ready -eq $true) {
                return $state
            }
        }
        Start-Sleep -Milliseconds 200
    }
    throw 'Timed out waiting for automatic CLI detection.'
}

function Assert-FixtureCapabilities($Manifest) {
    # Compare fields by name, independent of JSON key and command ordering.
    $expected = @('status', 'capabilities', 'get_inventory', 'get_shop', 'start_crafting', 'get_recipe')
    if ($Manifest.commands.Count -ne $expected.Count) { throw 'Unexpected CLI command count.' }
    foreach ($name in $expected) {
        $found = @($Manifest.commands | Where-Object { $_.name -ceq $name })
        if ($found.Count -ne 1) { throw "Missing or repeated CLI declaration for $name." }
        $command = $found[0]
        if ($name -in 'status', 'capabilities') { continue }
        if ($command.readOnly -isnot [bool] -or $command.readOnly -ne ($name -cne 'start_crafting')) {
            throw "The read-only declaration changed for $name."
        }
        if ($command.readOnly -and $command.inputSchema.type -cne 'object') {
            throw "The input schema changed for $name."
        }
        if ($name -ceq 'get_recipe' -and ($command.inputSchema.required -join ',') -cne 'id') {
            throw 'The required recipe argument is missing.'
        }
    }
}

function Get-FixtureIds($overview, [string[]]$expected) {
    $commands = @($overview.groups | ForEach-Object { $_.commands })
    $ids = @(foreach ($name in $expected) {
        $matchesByName = @($commands | Where-Object { $_.name -ceq $name })
        if ($matchesByName.Count -ne 1 -or !$matchesByName[0].id) {
            throw "Missing or ambiguous command ID for $name."
        }
        $matchesByName[0].id
    })
    if (!$overview.revision -or $commands.Count -ne $expected.Count -or
        @($ids | Sort-Object -Unique).Count -ne $expected.Count -or
        $overview.skipped_count -lt 2 -or @($overview.groups | Where-Object { !$_.label }).Count) {
        throw 'The CLI overview must identify eligible reads and report excluded commands.'
    }
    return $ids
}

function Test-CliBundle($baseUrl, $post, $logFile) {
    $overview = Invoke-RestMethod @http -Uri "$baseUrl/api/cli/overview"
    $ids = @(Get-FixtureIds $overview @('get_inventory', 'get_shop'))

    # Save the download under the isolated test root, outside the artifact directory.
    $before = @(Get-Content -LiteralPath $logFile)
    if (@($before | Where-Object { $_ -cnotin 'status', 'capabilities' }).Count) {
        throw 'Listing the commands must not execute them.'
    }
    $selection = @{ revision = $overview.revision; ids = $ids } | ConvertTo-Json -Compress
    $file = Join-Path $root '조회 원본.json'
    Invoke-WebRequest @http @post -Uri "$baseUrl/api/cli/bundle" -Body $selection -OutFile $file
    $bundle = ConvertFrom-Json -InputObject ([System.IO.File]::ReadAllText($file))
    Assert-FixtureCapabilities $bundle.capabilities
    $reads = @($bundle.results | Where-Object { $_.ok -eq $true })
    $inventoryRead = @($reads | Where-Object { $_.name -ceq 'get_inventory' })
    $shopRead = @($reads | Where-Object { $_.name -ceq 'get_shop' })
    if ($bundle.results.Count -ne 2 -or $inventoryRead.Count -ne 1 -or $shopRead.Count -ne 1) {
        throw 'The bundle must contain both selected reads exactly once.'
    }
    $bag = $inventoryRead[0].response
    $shop = $shopRead[0].response
    if ($bag.character -cne '가상 캐릭터' -or $bag.items.Count -ne 3 -or
        ($bag.items.name -join ',') -cne '철광석,양털,붉은 통나무' -or
        ($bag.items.qty -join ',') -cne '27,42,113' -or
        $bag.items[2].details.grade -cne '고급' -or $bag.items[2].details.bound -ne $false -or
        $shop.shop -cne '가상 잡화점' -or $shop.offers.Count -ne 1 -or
        $shop.offers[0].name -cne '도토리' -or $shop.offers[0].gold -ne 70) {
        throw 'Downloaded responses do not preserve the full Korean fixture data.'
    }
    foreach ($excluded in 'start_crafting', 'get_recipe') {
        $reasons = @($bundle.skipped | Where-Object { $_.name -ceq $excluded -and $_.reason })
        if (!$reasons.Count) { throw "No reason for skipping $excluded." }
    }
    $after = @(Get-Content -LiteralPath $logFile)
    $refreshes = @($after | Where-Object { $_ -ceq 'capabilities' }).Count -
                 @($before | Where-Object { $_ -ceq 'capabilities' }).Count
    if ($refreshes -ne 1) { throw 'A bundle request must refresh capabilities once.' }

    # Even a valid ID mixed with an untrusted name must fail before any read.
    foreach ($invalid in 'start_crafting', 'get_recipe', 'status', 'unknown_command') {
        $invalidSelection = @{ revision = $overview.revision; ids = @($ids[0], $invalid) } | ConvertTo-Json -Compress
        $denied = Invoke-WebRequest @http @post -Uri "$baseUrl/api/cli/bundle" -Body $invalidSelection -SkipHttpErrorCheck
        if ($denied.StatusCode -ne 422) { throw "The bundle accepted an invalid selection for $invalid." }
    }
    $calls = @(Get-Content -LiteralPath $logFile | Where-Object { $_ -cnotin 'status', 'capabilities' })
    if ($calls.Count -ne 2 -or $calls -cnotcontains 'get_inventory' -or $calls -cnotcontains 'get_shop') {
        throw 'A CLI read was repeated or an unauthorized command was attempted.'
    }
}

function Assert-WindowsReads($logFile, [string[]]$expected) {
    # Ignore periodic status checks, but reject any extra, missing, or repeated reads.
    $actual = @(Get-Content -LiteralPath $logFile | Where-Object { $_ -cnotin 'status', 'capabilities' })
    if ((($actual | Sort-Object) -join ',') -cne (($expected | Sort-Object) -join ',')) {
        throw "Unexpected Windows fixture calls: $($actual -join ', ')."
    }
}

function Test-RecipePlan($baseUrl, $post, $characterId) {
    $book = Invoke-RestMethod @http -Uri "$baseUrl/api/recipes"
    $craft = @($book.recipes | Where-Object { $_.kind -ceq 'craft' })
    $alter = @($book.recipes | Where-Object { $_.kind -ceq 'alter' })
    if ($book.recipes.Count -ne 2 -or $craft.Count -ne 1 -or $alter.Count -ne 1 -or
        !$craft[0].id -or $craft[0].name -cne '가상 탁자' -or $craft[0].yield_qty -ne 1 -or
        $craft[0].inputs.Count -ne 1 -or $craft[0].inputs[0].name -cne '가상 목재' -or
        $craft[0].inputs[0].qty -ne 2 -or $alter[0].name -cne '가상 목재' -or
        $alter[0].inputs.Count -ne 0) {
        throw 'Unexpected recipes from the official crafting and altering lists.'
    }

    # The crafting response reports Owned=3, but this character has logs only.
    # The altering entry cannot supply a full recipe, so all ten boards are missing.
    $body = @{ recipe_id = $craft[0].id; character_id = $characterId; qty = 5 } | ConvertTo-Json -Compress
    $plan = Invoke-RestMethod @http @post -Uri "$baseUrl/api/plan" -Body $body
    if ($plan.steps.Count -ne 1 -or $plan.steps[0].name -cne '가상 탁자' -or
        $plan.steps[0].batches -ne 5 -or $plan.steps[0].produced -ne 5 -or
        $plan.steps[0].extra -ne 0 -or $plan.steps[0].success_rate -ne 90 -or
        $plan.raw.Count -ne 1 -or $plan.raw[0].name -cne '가상 목재' -or
        $plan.raw[0].needed -ne 10 -or $plan.raw[0].used -ne 0 -or $plan.raw[0].missing -ne 10) {
        throw 'The plan must use saved stock and expand only official crafting recipes.'
    }
}

function Test-EmbeddedAssetsAndRoutes($baseUrl, $post) {
    foreach ($asset in 'chart.js', 'chart.css', 'market-page.js', 'market.css', 'recipes.js', 'planner.js') {
        $response = Invoke-WebRequest @http -Uri "$baseUrl/static/$asset"
        if (!$response.RawContentLength) { throw "Missing embedded file $asset." }
    }
    foreach ($asset in 'merchant.js', 'stats.js', 'stats-forms.js', 'stats.css', 'supply.js', 'supply.css') {
        $response = Invoke-WebRequest @http -Uri "$baseUrl/static/$asset" -SkipHttpErrorCheck
        if ($response.StatusCode -ne 404) { throw "Retired asset $asset is still available." }
    }
    foreach ($route in 'stats/read', 'merchant/read', 'recipes/save', 'recipes/remove', 'recipes/import') {
        $response = Invoke-WebRequest @http @post -Uri "$baseUrl/api/$route" -Body '{}' -SkipHttpErrorCheck
        if ($response.StatusCode -ne 404) { throw "Expected HTTP 404 for POST /api/$route." }
    }
}

function Test-WindowsFixture($baseUrl, $post, $logFile) {
    $primary = @('get_items', 'get_currencies', 'get_alterable_items', 'get_craftable_items')
    $names = $primary + @('get_altering_works', 'get_my_info', 'get_inventory')
    $overview = Invoke-RestMethod @http -Uri "$baseUrl/api/cli/overview"
    $ids = @(Get-FixtureIds $overview $names)
    $startup = @(Get-Content -LiteralPath $logFile)
    if ($startup.Count -lt 2 -or $startup[0] -cne 'status' -or $startup[1] -cne 'capabilities') {
        throw 'Expected automatic status and capabilities checks.'
    }
    $bad = @{ revision = $overview.revision; ids = @($ids[0], 'execute_crafting') } | ConvertTo-Json -Compress
    $denied = Invoke-WebRequest @http @post -Uri "$baseUrl/api/cli/bundle" -Body $bad -SkipHttpErrorCheck
    if ($denied.StatusCode -ne 422) { throw 'An action was accepted in a bundle selection.' }
    Assert-WindowsReads $logFile @()

    $selection = @{ revision = $overview.revision; ids = $ids } | ConvertTo-Json -Compress
    $bundle = Invoke-RestMethod @http @post -Uri "$baseUrl/api/cli/bundle" -Body $selection
    if ($bundle.capabilities.commands.Count -ne 14 -or $bundle.results.Count -ne $names.Count) {
        throw 'The Windows bundle must preserve the manifest and include only the seven selected reads.'
    }
    foreach ($name in $names) {
        $read = @($bundle.results | Where-Object { $_.name -ceq $name -and $_.ok -eq $true })
        if ($read.Count -ne 1) { throw "Missing or repeated Windows bundle response for $name." }
        if ($name -ceq 'get_items' -and $read[0].response.Count -ne 4) {
            throw 'The raw inventory must include all four stacks.'
        }
    }
    foreach ($excluded in 'execute_crafting', 'complete_altering_work', 'get_unknown_items') {
        $reasons = @($bundle.skipped | Where-Object { $_.name -ceq $excluded -and $_.reason })
        if (!$reasons.Count) { throw "No reason for skipping $excluded." }
    }
    Assert-WindowsReads $logFile $names

    $identity = @{ account = '가상 계정'; server = '가상 서버'; character = '가상 모험가' } | ConvertTo-Json -Compress
    $sync = Invoke-RestMethod @http @post -Uri "$baseUrl/api/sync/cli" -Body $identity
    if ($sync.status -cne 'ok' -or $sync.character_id -lt 1) { throw 'Windows inventory sync failed.' }
    $stock = Invoke-RestMethod @http -Uri "$baseUrl/api/inventory?character_id=$($sync.character_id)"
    if ($stock.rows.Count -ne 1 -or $stock.rows[0].name -cne '가상 원목' -or
        $stock.rows[0].bag -ne 16 -or $stock.rows[0].shared -ne 17 -or
        $stock.rows[0].personal -ne 23 -or $stock.rows[0].total -ne 56 -or
        $stock.gold -ne 76543 -or !$stock.gold_at) {
        throw 'The stored inventory, merged stacks, or gold balance differs from the Windows fixture.'
    }
    Assert-WindowsReads $logFile ($names + @('get_items', 'get_currencies'))

    $saved = Invoke-RestMethod @http @post -Uri "$baseUrl/api/master/sync" -Body '{}'
    $master = Invoke-RestMethod @http -Uri "$baseUrl/api/master"
    if ($saved.craft.count -ne 1 -or $saved.alter.count -ne 1 -or
        $master.craft.count -ne 1 -or $master.alter.count -ne 1 -or
        $master.craft.items[0].DisplayName -cne '가상 탁자' -or
        $master.craft.items[0].Ingredients[0].Required -ne 2 -or
        $master.alter.items[0].DisplayName -cne '가상 목재' -or $master.alter.items[0].ProducedPerWork -ne 2) {
        throw 'The crafting or processing list does not match the Windows fixture.'
    }
    Test-RecipePlan $baseUrl $post $sync.character_id
    $query = "character_id=$($sync.character_id)&item_id=$($stock.rows[0].item_id)&days=30"
    $trends = Invoke-RestMethod @http -Uri "$baseUrl/api/trends?$query"
    if ($trends.item.count -ne 1 -or $trends.item.latest -ne 56 -or
        $trends.item.points[0].run_id -ne $sync.run_id -or $trends.item.points[0].total -ne 56 -or
        $trends.gold.count -ne 1 -or $trends.gold.latest -ne 76543 -or
        $trends.gold.points[0].run_id -ne $sync.run_id) {
        throw 'The inventory and gold series must retain the original CLI snapshot after planning.'
    }
    Assert-WindowsReads $logFile ($names + $primary)

    $jobs = Invoke-RestMethod @http @post -Uri "$baseUrl/api/cli/works" -Body '{}'
    if ($jobs.works.Count -ne 2 -or $jobs.completed_count -ne 1 -or
        $jobs.works[0].facility -cne '가상 작업대' -or $jobs.works[0].name -cne '가상 목재' -or
        $jobs.works[0].state -cne 'InProgress' -or $jobs.works[0].remaining_sec -ne 83 -or
        $jobs.works[0].completed -ne $false -or $jobs.works[1].completed -ne $true) {
        throw 'Incorrect processing work status.'
    }
    $realm = Invoke-RestMethod @http @post -Uri "$baseUrl/api/cli/realm" -Body '{}'
    if ($realm.server -cne '가상 서버' -or @($realm.PSObject.Properties).Count -ne 1) {
        throw 'Realm lookup should return only the server name.'
    }
    $weight = Invoke-RestMethod @http @post -Uri "$baseUrl/api/cli/weight" -Body '{}'
    if ($weight.current -ne 3.25 -or $weight.max -ne 60) {
        throw 'The bag weight should use the decimal values.'
    }
    Assert-WindowsReads $logFile ($names + $names)

    $payload = @{ names = @('가상 원목'); exact = $true } | ConvertTo-Json -Compress
    $market = Invoke-RestMethod @http @post -Uri "$baseUrl/api/market/prices" -Body $payload
    $row = $market.entries[0].rows[0]
    if (!$row.in_stock -or $row.unit_price -ne 12 -or !$market.entries[0].checked_at) {
        throw 'Unexpected price, stock or cache timestamp.'
    }
    $payload = @{ id = $row.id } | ConvertTo-Json -Compress
    $detail = Invoke-RestMethod @http @post -Uri "$baseUrl/api/market/detail" -Body $payload
    $tiers = $detail.entries[0].rows[0].tiers
    if ($tiers.Count -ne 2 -or $tiers[0].qty -ne 2 -or $tiers[1].unit_price -ne 15) {
        throw 'Unexpected Deka quote tiers.'
    }
    $cache = Invoke-RestMethod @http -Uri "$baseUrl/api/market"
    if (!$cache.entries[0].rows[0].detail_at -or $cache.entries[0].rows[0].tiers[1].qty -ne 4) {
        throw 'Market snapshot was not persisted.'
    }
    Assert-WindowsReads $logFile ($names + $names + @('get_market_prices', 'get_market_price_detail'))

    # Version checks can fail silently offline. Non-release inputs must never install.
    $update = Invoke-RestMethod -NoProxy -Uri "$baseUrl/api/update" -TimeoutSec 30
    if (!$update.supported -or !$update.current) { throw 'Missing Windows update capability.' }
    $bad = Invoke-WebRequest @http @post -Uri "$baseUrl/api/update/install" -Body '{"version":"not-a-version"}' -SkipHttpErrorCheck
    if ($bad.StatusCode -ne 422) { throw 'Unapproved update accepted.' }
    Write-Host 'Deka quotes, cache and updater guard smoke tests passed.'
}

# The test directory contains only the executable when the application starts.
New-Item -ItemType Directory -Path $root | Out-Null
try {
    New-Item -ItemType Directory -Path $folder, $cliBin, $localData | Out-Null
    Copy-Item -LiteralPath $exe -Destination $portable
    try {
        $listener.ExclusiveAddressUse = $true
        $listener.Start()
    } catch [System.Net.Sockets.SocketException] {
        Write-Warning "Could not reserve port 8000. Continuing with the application's chosen port."
        $listener.Stop()
        $listener = $null
    }

    $app = Start-PortableServer
    $baseUrl = Wait-PortableServer $app
    $second = Start-PortableServer
    try {
        if (!$second.WaitForExit(10000)) {
            Stop-Process -InputObject $second -Force -ErrorAction SilentlyContinue
            $null = $second.WaitForExit(5000)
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
    $ore = @($inventory.rows | Where-Object -Property name -EQ '가상 철광석')
    if ($inventory.rows.Count -ne 4 -or $ore.Count -ne 1 -or
        $ore[0].bag -ne 60 -or $ore[0].personal -ne 24 -or
        $ore[0].shared -ne 16 -or $ore[0].total -ne 100) {
        throw 'Unexpected inventory totals for examples/sync.json.'
    }

    Test-EmbeddedAssetsAndRoutes $baseUrl $post
    $trends = Invoke-RestMethod @http -Uri "$baseUrl/api/trends?$query&item_id=$($ore[0].item_id)&days=7"
    if ($trends.item.latest -ne 100 -or $trends.item.count -ne 1 -or $trends.gold.count -ne 0) {
        throw 'Incorrect inventory series after the first manual snapshot.'
    }
    Invoke-WebRequest @http -Uri "$baseUrl/api/inventory.csv?$query" -OutFile $csvFile
    $bytes = [System.IO.File]::ReadAllBytes($csvFile)
    if ($bytes.Length -lt 3 -or $bytes[0] -ne 0xef -or $bytes[1] -ne 0xbb -or $bytes[2] -ne 0xbf) {
        throw 'Missing UTF-8 BOM in the inventory CSV.'
    }
    $csv = [System.Text.UTF8Encoding]::new($false, $true).GetString($bytes, 3, $bytes.Length - 3)
    if (!$csv.EndsWith([System.Environment]::NewLine)) { throw 'Missing CSV line terminator.' }
    $csvOre = @(ConvertFrom-Csv -InputObject $csv | Where-Object -Property '아이템명' -EQ '가상 철광석')
    if ($csvOre.Count -ne 1 -or $csvOre[0].'총합' -ne '100') { throw 'CSV totals differ from the inventory API.' }

    $retry = & (Join-Path $repo 'windows-rust/send-sync.ps1') -Path (Join-Path $repo 'examples/sync.json') -EndpointFile $endpoint
    if ($retry.status -ne 'ok' -or $retry.character_id -ne $sync.character_id -or $retry.run_id -le $sync.run_id) {
        throw 'The optional PowerShell helper failed to import a second snapshot.'
    }
    Stop-PortableServer $app $baseUrl
    $app.Dispose()
    $app = $null
    Write-Host 'Portable application smoke test passed.'

    # Start again with a CI-only fixture in a separate, non-artifact folder.
    if ($env:GITHUB_ACTIONS -eq 'true') {
        $fixture = Join-Path $cliBin $cliName
        $logFile = Join-Path $cliBin 'calls.log'
        $source = Join-Path $PSScriptRoot 'fixture-cli.rs'
        rustc --crate-name fixture_cli --edition=2021 --target x86_64-pc-windows-msvc -C target-feature=+crt-static -o $fixture $source
        if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $fixture -PathType Leaf)) {
            throw 'Failed to build the CLI fixture.'
        }

        $app = Start-PortableServer
        $baseUrl = Wait-PortableServer $app
        $post.Headers.Origin = $baseUrl
        $state = Wait-Fixture $app $baseUrl $logFile
        if ($state.inventory_ready -ne $false) {
            throw 'Expected automatic CLI connection with capabilities and no inventory schema.'
        }

        $caps = Invoke-RestMethod @http -Uri "$baseUrl/api/cli/capabilities"
        Assert-FixtureCapabilities $caps
        $before = @(Get-Content -LiteralPath $logFile | Where-Object { $_ -ceq 'status' }).Count
        $checked = Invoke-RestMethod @http @post -Uri "$baseUrl/api/cli/check" -Body '{}'
        $after = @(Get-Content -LiteralPath $logFile | Where-Object { $_ -ceq 'status' }).Count
        if ($before -lt 1 -or $after -le $before -or $checked.state -cne 'connected' -or
            !$checked.capabilities_ready -or $checked.inventory_ready) {
            throw 'Unexpected status after a forced CLI check.'
        }
        $cached = Invoke-RestMethod @http -Uri "$baseUrl/api/cli/capabilities"
        Assert-FixtureCapabilities $cached

        $blocked = Invoke-WebRequest @http @post -Uri "$baseUrl/api/sync/cli" -Body '{}' -SkipHttpErrorCheck
        if ($blocked.StatusCode -ne 422) { throw 'Inventory sync without a CLI schema must return HTTP 422.' }
        $session = Invoke-RestMethod @http -Uri "$baseUrl/api/session"
        if ($session.characters.Count -ne 1 -or $session.latest.id -ne $retry.run_id -or
            $session.latest.character_id -ne $retry.character_id) {
            throw 'An unsupported CLI sync changed the latest inventory snapshot.'
        }
        $calls = @(Get-Content -LiteralPath $logFile)
        if (@($calls | Where-Object { $_ -ceq 'capabilities' }).Count -ne 1 -or
            $calls -ccontains 'unexpected') {
            throw 'Expected refreshed status, one cached capabilities call and no other CLI commands.'
        }
        # Check the exported contents as well as the latest snapshot ID.
        $inventoryUrl = "$baseUrl/api/inventory.csv?$query"
        Invoke-WebRequest @http -Uri $inventoryUrl -OutFile $csvFile
        $stockHash = (Get-FileHash -LiteralPath $csvFile -Algorithm SHA256).Hash
        Test-CliBundle $baseUrl $post $logFile
        Invoke-WebRequest @http -Uri $inventoryUrl -OutFile $csvFile
        $afterBundle = Invoke-RestMethod @http -Uri "$baseUrl/api/session"
        if ($afterBundle.characters.Count -ne 1 -or $afterBundle.latest.id -ne $retry.run_id -or
            $afterBundle.latest.character_id -ne $retry.character_id -or
            (Get-FileHash -LiteralPath $csvFile -Algorithm SHA256).Hash -cne $stockHash) {
            throw 'The read-only bundle changed stored inventory.'
        }
        Stop-PortableServer $app $baseUrl
        $app.Dispose()
        $app = $null
        Write-Host 'Automatic CLI discovery, read-only bundle and inventory guard smoke tests passed.'

        # A new process avoids reusing the earlier manifest cache.
        $app = Start-PortableServer -FixtureMode 'windows'
        $baseUrl = Wait-PortableServer $app
        $post.Headers.Origin = $baseUrl
        $logFile = Join-Path $cliBin 'windows-calls.log'
        $state = Wait-Fixture $app $baseUrl $logFile
        if (!$state.inventory_ready -or !$state.profile_required -or !$state.master_ready -or
            !$state.works_ready -or !$state.realm_ready -or !$state.weight_ready -or
            !$state.market_ready -or !$state.market_detail_ready) {
            throw 'The Windows read-only command schemas were not recognized.'
        }
        Test-WindowsFixture $baseUrl $post $logFile
        Stop-PortableServer $app $baseUrl
        Write-Host 'Windows CLI bundle, stock, gold, crafting plan, trends and live status tests passed.'
    }
} finally {
    if ($null -ne $listener) { $listener.Stop() }
    if ($null -ne $app) {
        if (!$app.HasExited) {
            Stop-Process -InputObject $app -Force -ErrorAction SilentlyContinue
            $null = $app.WaitForExit(5000)
        }
        $app.Dispose()
    }
    Remove-Item -LiteralPath $root -Recurse -Force
}
