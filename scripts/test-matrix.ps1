<#
.SYNOPSIS
  PostgreSQL sürüm matrisinde pg-tools entegrasyon testlerini çalıştırır.
.PARAMETER Versions
  Test edilecek ana sürümler (varsayılan: 10–18 arası 9 sürüm: 10, 11, 12, 13, 14, 15, 16, 17, 18).
.PARAMETER KeepContainers
  Testten sonra kapsayıcıları silme (hata ayıklama için).
.PARAMETER SkipPerf
  5.000 tablolu performans testini (five_thousand_tables_stay_within_budget) atla; matris süresinin
  çoğunu bu test oluşturur. Varsayılan: çalıştırılır.
.PARAMETER NoFailFast
  İlk başarısız test ikilisinde durma (cargo test --no-fail-fast); tüm sonuçları görmek için.
.PARAMETER PortBase
  PG 10'un eşleneceği host portu; sürüm NN için port = PortBase + (NN - 10). Varsayılan 55410
  (PG 10–18 → 55410–55418). Bu portlar Windows'un ayrılmış port aralığına (Hyper-V/WSL) düşüyorsa
  ör. `-PortBase 55600` ile başka bir aralık seçin.
#>
param(
    [string[]]$Versions = @("10", "11", "12", "13", "14", "15", "16", "17", "18"),
    [switch]$KeepContainers,
    [switch]$SkipPerf,
    [switch]$NoFailFast,
    [int]$PortBase = 55410
)

$ErrorActionPreference = "Stop"
# `powershell -File ... -Versions 13,15` diziyi tek "13,15" dizesi olarak verir; virgüllerden böl.
$Versions = @($Versions | ForEach-Object { $_ -split "," } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
Set-Location (Split-Path -Parent $PSScriptRoot)

function Get-MatrixPort([int]$Base, [string]$Version) { $Base + ([int]$Version - 10) }

# Windows'un dinamik olarak ayırdığı TCP port aralıkları (Hyper-V/WSL/Docker); yalnızca okunur.
# netsh yoksa veya çıktı ayrıştırılamazsa boş liste döner (denetim TcpListener sınamasına kalır).
function Get-ExcludedPortRanges {
    $ranges = @()
    if (-not (Get-Command netsh -ErrorAction SilentlyContinue)) { return $ranges }
    try {
        $lines = netsh interface ipv4 show excludedportrange protocol=tcp 2>$null
    } catch { return $ranges }
    foreach ($line in $lines) {
        if ($line -match '^\s*(\d+)\s+(\d+)') {
            $ranges += [pscustomobject]@{ Start = [int]$Matches[1]; End = [int]$Matches[2] }
        }
    }
    return $ranges
}

# Port 127.0.0.1'de dinlenebiliyor mu (ayrılmış aralık veya başka bir süreç engel olur)?
function Test-PortBindable([int]$Port) {
    try {
        $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $Port)
        $listener.Start()
        $listener.Stop()
        return $true
    } catch { return $false }
}

# Verilen tabanla gereken portlardaki sorunları döndürür (boşsa hepsi uygun).
# `-SkipBind`: yalnızca aralık ve ayrılmış port denetimi (hiçbir kapsayıcı silinmeden önce yapılabilir).
function Get-PortProblems([int]$Base, [string[]]$Vers, $Excluded, [switch]$SkipBind) {
    $problems = @()
    foreach ($v in $Vers) {
        $p = Get-MatrixPort $Base $v
        if ($p -lt 1024 -or $p -gt 65535) {
            $problems += "PG ${v}: port $p geçerli aralığın (1024–65535) dışında"
            continue
        }
        $hit = $Excluded | Where-Object { $p -ge $_.Start -and $p -le $_.End } | Select-Object -First 1
        if ($hit) {
            $problems += "PG ${v}: port $p Windows'un ayrılmış aralığında ($($hit.Start)–$($hit.End))"
        } elseif (-not $SkipBind -and -not (Test-PortBindable $p)) {
            $problems += "PG ${v}: port $p kullanımda veya erişilemiyor"
        }
    }
    return $problems
}

docker info *> $null
if ($LASTEXITCODE -ne 0) {
    throw "Docker çalışmıyor. Docker Desktop'ı başlatıp tekrar deneyin."
}

function Assert-PortsUsable([string[]]$Problems) {
    if ($Problems.Count -eq 0) { return }
    # Öneri araması bağlanma sınaması yapar ama hiçbir kapsayıcıya dokunmaz.
    $suggestion = $null
    for ($b = 55600; $b -le 65000; $b += 100) {
        if (@(Get-PortProblems $b $Versions $excludedRanges).Count -eq 0) { $suggestion = $b; break }
    }
    $msg = "Test portları kullanılamıyor (-PortBase $PortBase):`n  " + ($Problems -join "`n  ")
    $msg += "`nAyrılmış aralıkları görmek için: netsh interface ipv4 show excludedportrange protocol=tcp"
    if ($suggestion) {
        $msg += "`nUygun görünen bir taban: -PortBase $suggestion (ör. ./scripts/test-matrix.ps1 -PortBase $suggestion)"
    } else {
        $msg += "`nUygun bir taban bulunamadı; -PortBase ile elle başka bir değer deneyin."
    }
    throw $msg
}

# 1) Ayrılmış aralık/geçersiz port: hiçbir kapsayıcı silinmeden önce denetlenir (süren bir çalıştırmayı bozmamak için).
$excludedRanges = Get-ExcludedPortRanges
Assert-PortsUsable @(Get-PortProblems $PortBase $Versions $excludedRanges -SkipBind)
# Silmelerde `-v` şart: postgres imajı veriyi adsız bir volume'de tutar; `-v` olmadan her koşu sürüm başına bir volume bırakır.
# 2) Önceki çalıştırmadan kalan kapsayıcılar kendi portlarını tutmasın diye silinir (başlatma döngüsü de yine siler),
#    ardından portların gerçekten dinlenebildiği sınanır.
foreach ($v in $Versions) { docker rm -f -v "pgt-matrix-$v" *> $null }
Assert-PortsUsable @(Get-PortProblems $PortBase $Versions $excludedRanges)

# Geçici, her çalıştırmada rastgele parola; hiçbir yere yazılmaz.
# `max_connections=300`: test ikilileri çok çekirdekte tüm testleri paralel koşar (her test birkaç bağlantı açar);
# varsayılan 100 sınırı aşılınca alakasız testler 53300 ile düşer.
# wal_level=logical + slot/wal sender sınırları: Plan 39b subscription slot varyantları (diğer testler etkilenmez).
$password = [guid]::NewGuid().ToString("N")
# Tablespace testleri için kapsayıcı içi dizin kökü (`PGT_TEST_TS_ROOT`; yalnızca test komutu süresince ayarlanır).
$tsRoot = "/var/lib/postgresql/pgt_ts"
$urls = @()
$names = @()

try {
    foreach ($v in $Versions) {
        $name = "pgt-matrix-$v"
        $port = Get-MatrixPort $PortBase $v
        docker rm -f -v $name *> $null
        docker run -d --name $name `
            -e POSTGRES_PASSWORD=$password `
            -e POSTGRES_INITDB_ARGS="--auth-host=scram-sha-256" `
            -e POSTGRES_HOST_AUTH_METHOD=scram-sha-256 `
            -p "127.0.0.1:${port}:5432" "postgres:$v" -c max_connections=300 -c wal_level=logical -c max_replication_slots=20 -c max_wal_senders=20 | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "postgres:$v başlatılamadı (host portu $port; port sorunuysa -PortBase ile başka bir taban deneyin)" }
        $names += $name
        $urls += "postgres://postgres:$password@127.0.0.1:$port/postgres"
    }

    foreach ($name in $names) {
        $ready = $false
        for ($i = 0; $i -lt 90; $i++) {
            docker exec $name pg_isready -U postgres -h 127.0.0.1 *> $null
            if ($LASTEXITCODE -eq 0) { $ready = $true; break }
            Start-Sleep -Seconds 1
        }
        if (-not $ready) { throw "$name hazır olmadı" }
    }
    # Tablespace testleri: her kapsayıcıda `postgres` kullanıcısına ait boş ts1…ts9 dizinleri (her test kendi dizinini kullanır; ts9: pgt-catalog deps).
    foreach ($name in $names) {
        docker exec $name sh -c "mkdir -p $tsRoot/ts1 $tsRoot/ts2 $tsRoot/ts3 $tsRoot/ts4 $tsRoot/ts5 $tsRoot/ts6 $tsRoot/ts7 $tsRoot/ts8 $tsRoot/ts9 && chown -R postgres:postgres $tsRoot" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "$name tablespace dizinleri hazırlanamadı" }
    }
    # Resmi imaj ilk başlatmada geçici bir sunucu açıp kapatır; kalıcı sunucunun ayağa kalkması için kısa bekleme.
    Start-Sleep -Seconds 3

    $env:PGT_TEST_URLS = ($urls -join ",")
    $env:PGT_TEST_TS_ROOT = $tsRoot
    $cargoArgs = @("test", "--workspace", "--all-features")
    if ($NoFailFast) { $cargoArgs += "--no-fail-fast" }
    if ($SkipPerf) {
        cargo @cargoArgs -- --skip five_thousand_tables_stay_within_budget
    } else {
        cargo @cargoArgs
    }
    if ($LASTEXITCODE -ne 0) { throw "testler başarısız" }
}
finally {
    Remove-Item Env:PGT_TEST_URLS -ErrorAction SilentlyContinue
    Remove-Item Env:PGT_TEST_TS_ROOT -ErrorAction SilentlyContinue
    if (-not $KeepContainers) {
        foreach ($name in $names) { docker rm -f -v $name *> $null }
    }
}
