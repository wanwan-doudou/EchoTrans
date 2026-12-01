# 发布脚本、Actions 和维护者手册共用这两项只读校验。
function Get-ReleaseInfo {
    $ErrorActionPreference = 'Stop'
    $root = Split-Path -Parent $PSScriptRoot
    $package = Get-Content -LiteralPath "$root/package.json" -Raw -Encoding utf8 | ConvertFrom-Json
    $tauri = Get-Content -LiteralPath "$root/src-tauri/tauri.conf.json" -Raw -Encoding utf8 | ConvertFrom-Json
    $lock = Get-Content -LiteralPath "$root/src-tauri/Cargo.lock" -Raw -Encoding utf8
    $lockPackages = @($lock -split '(?m)^\[\[package\]\]' | Where-Object {
        $_ -cmatch '(?m)^name = "echotrans"\r?$' -and $_ -cnotmatch '(?m)^source = '
    })
    if ($lockPackages.Count -ne 1 -or $lockPackages[0] -cnotmatch '(?m)^version = "([^"\r\n]+)"\r?$') {
        throw 'Cargo.lock 必须包含唯一的 echotrans 本地根包及版本。'
    }
    $lockVersion = $Matches[1]

    # 从与 Tauri 相同的目录解析 Cargo 配置，包括自定义的 target-dir。
    Push-Location -LiteralPath "$root/src-tauri"
    try {
        $json = cargo metadata --manifest-path Cargo.toml --locked --no-deps --format-version 1
        if ($LASTEXITCODE -ne 0) { throw 'cargo metadata 失败。' }
        $metadata = $json | ConvertFrom-Json
        $manifestPath = (Get-Item -LiteralPath Cargo.toml).FullName
        $crate = @($metadata.packages | Where-Object { $_.name -ceq 'echotrans' -and $_.manifest_path -eq $manifestPath })
        if ($crate.Count -ne 1 -or -not $metadata.target_directory) { throw '无法定位 echotrans 根包或 Cargo 目标目录。' }
    }
    finally {
        Pop-Location
    }

    $version = $crate[0].version
    $versions = [ordered]@{
        'package.json'              = $package.version
        'src-tauri/tauri.conf.json' = $tauri.version
        'src-tauri/Cargo.toml'      = $version
        'src-tauri/Cargo.lock'      = $lockVersion
    }
    foreach ($entry in $versions.GetEnumerator()) {
        if ($entry.Value -isnot [string] -or $entry.Value -cne $version) {
            throw "$($entry.Key) 的版本 '$($entry.Value)' 与 Cargo.toml 的 '$version' 不一致。"
        }
    }
    [pscustomobject]@{ Version = $version; Versions = $versions; BundleDir = Join-Path $metadata.target_directory 'release/bundle' }
}

function Get-VerifiedReleaseFiles {
    param(
        [Parameter(Mandatory)][string]$Version,
        [Parameter(Mandatory)][string]$BundleDir
    )
    $ErrorActionPreference = 'Stop'
    $BundleDir = (Get-Item -LiteralPath $BundleDir).FullName
    $setup = "EchoTrans_${Version}_x64-setup.exe"
    $msi = "EchoTrans_${Version}_x64_en-US.msi"
    $setupPath = Join-Path $BundleDir "nsis/$setup"
    $msiPath = Join-Path $BundleDir "msi/$msi"
    $manifestPath = Join-Path $BundleDir 'latest.json'
    $files = Get-Item -LiteralPath $setupPath, "$setupPath.sig", $msiPath, "$msiPath.sig", $manifestPath
    foreach ($file in $files) {
        if ($file.PSIsContainer -or $file.Length -eq 0) { throw "发布文件为空或类型不正确：$($file.FullName)" }
    }

    $json = [Text.UTF8Encoding]::new($false, $true).GetString([IO.File]::ReadAllBytes($manifestPath))
    if ($json.StartsWith([char]0xFEFF)) { throw 'latest.json 含有 BOM。' }
    $manifest = $json | ConvertFrom-Json -AsHashtable
    $expected = [ordered]@{
        'windows-x86_64-nsis' = $setupPath
        'windows-x86_64-msi'  = $msiPath
        'windows-x86_64'      = $setupPath
    }
    if ($manifest.version -isnot [string] -or $manifest.version -cne $Version -or
        $manifest.platforms -isnot [Collections.IDictionary] -or $manifest.platforms.Count -ne $expected.Count) {
        throw 'latest.json 的版本或平台数量不正确。'
    }
    foreach ($platform in $expected.Keys) {
        $path = $expected[$platform]
        $signature = (Get-Content -LiteralPath "$path.sig" -Raw -Encoding utf8).Trim()
        $url = "https://github.com/wanwan-doudou/EchoTrans/releases/download/v$Version/$([IO.Path]::GetFileName($path))"
        $entry = $manifest.platforms[$platform]
        if ($entry.url -isnot [string] -or $entry.url -cne $url -or $entry.signature -isnot [string] -or
            [string]::IsNullOrWhiteSpace($signature) -or $entry.signature -cne $signature) {
            throw "latest.json 的 $platform 下载地址或签名不匹配。"
        }
    }
    $files
}
