#requires -Version 7.4
# 默认运行本地门禁。CI 已完成同一提交的门禁时可传入 -SkipTests。
param([switch]$SkipTests)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$callerKey = $env:TAURI_SIGNING_PRIVATE_KEY
$callerPassword = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
$buildLock = $null

Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    # 调用方可能已经注入 CI Secret。先摘除，再启动任何子进程。
    if ($null -ne $callerKey) { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY }
    if ($null -ne $callerPassword) { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD }
    . "$PSScriptRoot/release-checks.ps1"
    $release = Get-ReleaseInfo
    $version = $release.Version
    Write-Host "四处版本已核对，准备构建 EchoTrans v$version"

    if (-not $SkipTests) {
        pnpm.cmd typecheck
        pnpm.cmd test
        cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
        cargo test --manifest-path src-tauri/Cargo.toml --locked
        cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
    }

    $keyPath = Join-Path $env:USERPROFILE '.tauri/echotrans.key'
    if ([string]::IsNullOrWhiteSpace($callerKey) -and -not (Test-Path -LiteralPath $keyPath -PathType Leaf)) {
        throw "签名需要 TAURI_SIGNING_PRIVATE_KEY 或本机私钥文件 $keyPath"
    }
    # 同一输出目录的并发打包会相互覆盖安装包和签名。
    [void][IO.Directory]::CreateDirectory($release.BundleDir)
    $lockPath = Join-Path $release.BundleDir '.echotrans-release.lock'
    $buildLock = [IO.File]::Open($lockPath, 'OpenOrCreate', 'Write', 'None')
    # beforeBuildCommand 会执行 pnpm build，前端和 Rust 编译均在无密钥环境中完成。
    pnpm.cmd tauri build --ci --no-bundle -- --locked

    $setupName = "EchoTrans_${version}_x64-setup.exe"
    $msiName = "EchoTrans_${version}_x64_en-US.msi"
    $setupPath = Join-Path $release.BundleDir "nsis/$setupName"
    $msiPath = Join-Path $release.BundleDir "msi/$msiName"
    $key = $callerKey
    if ([string]::IsNullOrWhiteSpace($key)) {
        $key = ([string](Get-Content -LiteralPath $keyPath -Raw -Encoding utf8)).Trim()
        if ([string]::IsNullOrWhiteSpace($key)) { throw '本机签名私钥为空。' }
    }
    foreach ($sig in @("$setupPath.sig", "$msiPath.sig")) {
        if (Test-Path -LiteralPath $sig -PathType Leaf) { Remove-Item -LiteralPath $sig -Force }
    }
    $started = [DateTime]::UtcNow
    try {
        $env:TAURI_SIGNING_PRIVATE_KEY = $key
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [string]$callerPassword
        pnpm.cmd tauri bundle --ci --bundles 'nsis,msi'
    }
    finally {
        Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
    }

    foreach ($file in (Get-Item -LiteralPath $setupPath, "$setupPath.sig", $msiPath, "$msiPath.sig")) {
        if ($file.PSIsContainer -or $file.Length -eq 0 -or $file.LastWriteTimeUtc -lt $started) {
            throw "产物为空或并非本次打包生成：$($file.FullName)"
        }
    }
    $nsisSig = (Get-Content -LiteralPath "$setupPath.sig" -Raw -Encoding utf8).Trim()
    $msiSig = (Get-Content -LiteralPath "$msiPath.sig" -Raw -Encoding utf8).Trim()
    if (-not $nsisSig -or -not $msiSig) { throw '安装包签名为空。' }
    $baseUrl = "https://github.com/wanwan-doudou/EchoTrans/releases/download/v$version"
    $nsis = [ordered]@{ signature = $nsisSig; url = "$baseUrl/$setupName" }
    $msi = [ordered]@{ signature = $msiSig; url = "$baseUrl/$msiName" }
    $manifest = [ordered]@{
        version = $version
        notes = '详见 GitHub Release 页面'
        pub_date = $started.ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = [ordered]@{
            'windows-x86_64-nsis' = $nsis
            'windows-x86_64-msi'  = $msi
            'windows-x86_64'      = $nsis
        }
    }
    $latestPath = Join-Path $release.BundleDir 'latest.json'
    $tempPath = "$latestPath.tmp"
    [IO.File]::WriteAllText($tempPath, ($manifest | ConvertTo-Json -Depth 4), [Text.UTF8Encoding]::new($false))
    [IO.File]::Move($tempPath, $latestPath, $true)
    $files = Get-VerifiedReleaseFiles -Version $version -BundleDir $release.BundleDir
    Write-Host "v$version 产物校验通过。向草稿上传两个安装包后，最后上传 latest.json。"
    $files.FullName | ForEach-Object { Write-Host $_ }
}
finally {
    if ($null -ne $buildLock) { $buildLock.Dispose() }
    if ($null -ne $callerKey) { $env:TAURI_SIGNING_PRIVATE_KEY = $callerKey }
    if ($null -ne $callerPassword) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $callerPassword }
    Pop-Location
}
