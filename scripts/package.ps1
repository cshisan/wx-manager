param([switch]$TitlebarOnly, [switch]$PolishOnly, [switch]$RefinementOnly, [switch]$MenusOnly, [string]$ValidationReport)

$ErrorActionPreference = 'Stop'
$rootPath = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$distPath = Join-Path $rootPath 'dist'
$stagePath = Join-Path $distPath ('.package-' + [guid]::NewGuid().ToString('N'))
$temporaryZip = $stagePath + '.zip'
if ($ValidationReport -and -not ($PolishOnly -or $RefinementOnly -or $MenusOnly)) { throw 'A prior validation report requires -PolishOnly, -RefinementOnly or -MenusOnly.' }

Push-Location -LiteralPath $rootPath
try {
    & cargo build --release --locked --target-dir (Join-Path $rootPath 'target')
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    $metadataText = & cargo metadata --no-deps --locked --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Could not read Cargo metadata.' }
    $metadata = $metadataText | ConvertFrom-Json
    $package = $metadata.packages | Where-Object { $_.name -eq 'wx-manager' } | Select-Object -First 1
    if (-not $package) { throw 'wx-manager package was not found.' }
    $deliverySuffix = if ($MenusOnly) { 'menus-toolbar' } elseif ($RefinementOnly) { 'ui-refinement' } else { 'ui-polish' }
    $deliveryPath = Join-Path $distPath "wx-manager-$($package.version)-$deliverySuffix"
    if (($PolishOnly -or $RefinementOnly -or $MenusOnly) -and (Test-Path -LiteralPath $deliveryPath) -and @(Get-ChildItem -LiteralPath $deliveryPath -Force).Count -gt 0) {
        throw "Refusing to overwrite existing delivery: $deliveryPath"
    }
    $profilePath = Join-Path $rootPath 'target/release'
    New-Item -ItemType Directory -Path $stagePath -Force | Out-Null

    # Preserve the helper's runtime layout, excluding Cargo's intermediate build files.
    foreach ($item in Get-ChildItem -LiteralPath $profilePath -Force) {
        if ($item.Name.StartsWith('.')) { continue }
        if ($item.Name -eq 'bubbles.ico') { continue } # Old build directories may still contain the retired icon.
        if ($item.Name -like 'config*.toml' -or $item.Name -eq 'setting.ini' -or $item.Name -like 'wx-manager.log*') { continue }
        if ($item.PSIsContainer) {
            if ($item.Name -in @('build', 'deps', 'examples', 'incremental')) { continue }
        } elseif ($item.Extension -in @('.d', '.pdb', '.rlib', '.rmeta', '.lib', '.exp')) {
            continue
        } elseif ($item.Extension -eq '.exe' -and $item.Name -ne 'wx-manager.exe') {
            continue
        }
        Copy-Item -LiteralPath $item.FullName -Destination $stagePath -Recurse -Force
    }
    # Reactor stages Windows App Runtime, but the MSVC CRT must also be available on a clean machine.
    $vswherePath = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswherePath)) { throw 'vswhere.exe is required to locate the MSVC runtime.' }
    $vsPath = & $vswherePath -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or -not $vsPath) { throw 'MSVC C++ tools were not found.' }
    $crtPath = Get-ChildItem -Path (Join-Path $vsPath 'VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT') -Directory |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $crtPath) { throw 'Install the x64 MSVC redistributable files with the C++ desktop workload.' }
    Get-ChildItem -LiteralPath $crtPath.FullName -Filter '*.dll' -File |
        Copy-Item -Destination $stagePath -Force
    foreach ($required in @('wx-manager.exe', 'wx_manager_geometry.dll', 'tray-message.ico', 'tray-message.white.ico', 'tray-message.png', 'Microsoft.WindowsAppRuntime.dll', 'Microsoft.UI.Xaml.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll')) {
        if (-not (Test-Path -LiteralPath (Join-Path $stagePath $required))) { throw "Required runtime file is missing: $required" }
    }
    Copy-Item -LiteralPath (Join-Path $rootPath 'readme.md') -Destination $stagePath
    $reactorNotices = Join-Path $stagePath 'vendor/windows-reactor'
    New-Item -ItemType Directory -Path $reactorNotices -Force | Out-Null
    foreach ($document in @('PATCH.md', 'license-mit', 'license-apache-2.0')) {
        Copy-Item -LiteralPath (Join-Path $rootPath "vendor/windows-reactor/$document") -Destination $reactorNotices
    }
    foreach ($document in @('docs/VALIDATION.md', 'docs/images', 'docs/wechat_manager_redesign')) {
        $documentPath = Join-Path $rootPath $document
        if (Test-Path -LiteralPath $documentPath) {
            New-Item -ItemType Directory -Path (Join-Path $stagePath 'docs') -Force | Out-Null
            Copy-Item -LiteralPath $documentPath -Destination (Join-Path $stagePath 'docs') -Recurse
        }
    }
    $rustVersion = & rustc --version
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the Rust toolchain version.' }
    $runtimeVersion = (Get-Item -LiteralPath (Join-Path $stagePath 'Microsoft.WindowsAppRuntime.dll')).VersionInfo.ProductVersion
    @(
        "wx-manager $($package.version)",
        "Rust: $rustVersion",
        'Target: x86_64-pc-windows-msvc',
        "Windows App Runtime: $runtimeVersion",
        "MSVC CRT: $($crtPath.Parent.Parent.Name)",
        "Cargo.lock SHA256: $((Get-FileHash -LiteralPath (Join-Path $rootPath 'Cargo.lock') -Algorithm SHA256).Hash)",
        "Validation: $(if ($MenusOnly) { 'menus-only UI regression; broad self-test skipped' } elseif ($RefinementOnly) { 'refinement-only UI regression; broad self-test skipped' } elseif ($PolishOnly) { 'polish-only UI regression; broad self-test skipped' } elseif ($TitlebarOnly) { 'titlebar-only UI regression; broad self-test skipped' } else { 'native self-test' })"
    ) | Set-Content -LiteralPath (Join-Path $stagePath 'BUILD-INFO.txt') -Encoding UTF8

    if ($PolishOnly -or $RefinementOnly -or $MenusOnly) {
        if ($ValidationReport) {
            $reportPath = (Resolve-Path -LiteralPath $ValidationReport).Path
            $report = Get-Content -LiteralPath $reportPath -Raw -Encoding UTF8 | ConvertFrom-Json
            $expectedScope = if ($MenusOnly) { 'menus-only' } elseif ($RefinementOnly) { 'refinement-only' } else { 'polish-only' }
            if ($report.passed -ne $true -or $report.scope -ne $expectedScope) { throw 'The prior report did not pass the requested scope.' }
            $validatedPath = Join-Path (Split-Path -Parent $reportPath) 'application'
            if (-not (Test-Path -LiteralPath (Join-Path $validatedPath 'wx-manager.exe'))) { throw 'The validated executable is missing.' }
            foreach ($file in Get-ChildItem -LiteralPath $validatedPath -Recurse -File) {
                if ($file.Name -like 'config*.toml' -or $file.Name -like 'wx-manager.log*' -or $file.Name -eq 'setting.ini') { continue }
                $relativePath = $file.FullName.Substring($validatedPath.Length + 1)
                $stagedFile = Join-Path $stagePath $relativePath
                if (-not (Test-Path -LiteralPath $stagedFile) -or
                    (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $stagedFile -Algorithm SHA256).Hash) {
                    throw "Package differs from the validated application: $relativePath"
                }
            }
            $reportLabel = $reportPath.Substring($rootPath.Length + 1)
            "Validation report: $reportLabel (validated application files match SHA256)" |
                Add-Content -LiteralPath (Join-Path $stagePath 'BUILD-INFO.txt') -Encoding UTF8
            Write-Output "PASS: package matches the application from $reportPath"
        } else {
            $scope = if ($MenusOnly) { '-MenusOnly' } elseif ($RefinementOnly) { '-RefinementOnly' } else { '-PolishOnly' }
            & powershell -NoProfile -STA -File (Join-Path $PSScriptRoot 'test-ui.ps1') -Executable (Join-Path $stagePath 'wx-manager.exe') $scope
            if ($LASTEXITCODE -ne 0) { throw 'Packaged targeted UI regression failed.' }
        }
    } elseif ($TitlebarOnly) {
        & powershell -NoProfile -STA -File (Join-Path $PSScriptRoot 'test-ui.ps1') -Executable (Join-Path $stagePath 'wx-manager.exe') -TitlebarOnly
        if ($LASTEXITCODE -ne 0) { throw 'Packaged titlebar regression failed.' }
    } else {
        # Run from the staged directory, so success cannot depend on the development working directory.
        $startInfo = New-Object System.Diagnostics.ProcessStartInfo
        $startInfo.FileName = Join-Path $stagePath 'wx-manager.exe'
        $startInfo.Arguments = '--self-test'
        $startInfo.WorkingDirectory = $stagePath
        $startInfo.UseShellExecute = $false
        $startInfo.CreateNoWindow = $true
        $startInfo.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
        $startInfo.RedirectStandardOutput = $true
        $startInfo.RedirectStandardError = $true
        $process = New-Object System.Diagnostics.Process
        $process.StartInfo = $startInfo
        try {
            if (-not $process.Start()) { throw 'Could not start the packaged application.' }
            $outTask = $process.StandardOutput.ReadToEndAsync()
            $errTask = $process.StandardError.ReadToEndAsync()
            if (-not $process.WaitForExit(25000)) {
                $process.Kill()
                $process.WaitForExit()
                throw 'Packaged self-test exceeded 25 seconds.'
            }
            $nativeOutput = $outTask.GetAwaiter().GetResult()
            $nativeError = $errTask.GetAwaiter().GetResult()
            if ($process.ExitCode -ne 0 -or -not $nativeOutput.StartsWith('PASS:')) {
                throw "Packaged self-test failed with exit code $($process.ExitCode): $nativeOutput $nativeError"
            }
            Write-Output $nativeOutput.Trim()
        } finally {
            $process.Dispose()
        }
    }

    if ($PolishOnly -or $RefinementOnly -or $MenusOnly) {
        New-Item -ItemType Directory -Path $deliveryPath -Force | Out-Null
        Get-ChildItem -LiteralPath $stagePath -Force | Copy-Item -Destination $deliveryPath -Recurse -Force
        foreach ($file in Get-ChildItem -LiteralPath $stagePath -Recurse -File) {
            $relativePath = $file.FullName.Substring($stagePath.Length + 1)
            if ((Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne
                (Get-FileHash -LiteralPath (Join-Path $deliveryPath $relativePath) -Algorithm SHA256).Hash) {
                throw "Delivery directory differs from staged package: $relativePath"
            }
        }
    }

    $archivePath = Join-Path $distPath ("wx-manager-$($package.version)-windows-x64.zip")
    Compress-Archive -Path (Join-Path $stagePath '*') -DestinationPath $temporaryZip -CompressionLevel Optimal
    Move-Item -LiteralPath $temporaryZip -Destination $archivePath -Force
    $archiveHash = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        foreach ($entry in $archive.Entries) {
            if ($entry.FullName -match '(^|/)(config[^/]*\.toml|setting\.ini|wx-manager\.log[^/]*)$') {
                throw "User data was included in the archive: $($entry.FullName)"
            }
            if ($entry.Length -gt 0) {
                $relativePath = $entry.FullName.Replace('/', '\\')
                $stagedFile = Join-Path $(if($PolishOnly -or $RefinementOnly -or $MenusOnly){$deliveryPath}else{$stagePath}) $relativePath
                if (-not (Test-Path -LiteralPath $stagedFile) -or $entry.Length -ne (Get-Item -LiteralPath $stagedFile).Length) {
                    throw "Archive contents differ from the staged package: $($entry.FullName)"
                }
            }
        }
    } finally { $archive.Dispose() }
    "$archiveHash  $([System.IO.Path]::GetFileName($archivePath))" |
        Set-Content -LiteralPath ($archivePath + '.sha256') -Encoding ASCII
    Write-Output "Package: $archivePath"
    Write-Output "SHA256: $archiveHash"
    if ($PolishOnly -or $RefinementOnly -or $MenusOnly) { Write-Output "Directory: $deliveryPath" }
} finally {
    # Only remove the unique staging directory created beneath this project's dist directory.
    if (Test-Path -LiteralPath $stagePath) {
        $resolvedStage = (Resolve-Path -LiteralPath $stagePath).Path
        $resolvedDist = (Resolve-Path -LiteralPath $distPath).Path.TrimEnd('\') + '\'
        if (-not $resolvedStage.StartsWith($resolvedDist, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'Refusing to remove a staging directory outside dist.'
        }
        Remove-Item -LiteralPath $resolvedStage -Recurse -Force
    }
    if (Test-Path -LiteralPath $temporaryZip) { Remove-Item -LiteralPath $temporaryZip -Force }
    Pop-Location
}
