param(
    [Parameter(Mandatory)]
    [string] $Tag
)

$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$previousFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
Push-Location -LiteralPath $root
try {
    $metadata = cargo metadata --locked --format-version 1 --filter-platform $target
    if ($LASTEXITCODE -ne 0) { throw 'Could not read Cargo metadata.' }
    $metadata = $metadata | ConvertFrom-Json
    $crate = $metadata.packages | Where-Object { $_.id -eq $metadata.resolve.root }
    if ($Tag -cne "v$($crate.version)") {
        throw "Tag $Tag must match Cargo version v$($crate.version)."
    }

    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --locked --release --target $target --bin autoclicker
    if ($LASTEXITCODE -ne 0) { throw 'Could not build the Windows executable.' }

    $output = Join-Path $metadata.target_directory 'dist'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    $noticesPath = Join-Path $output 'THIRD_PARTY_NOTICES.txt'
    $notices = [System.Text.StringBuilder]::new()
    foreach ($package in ($metadata.packages | Where-Object { $_.source } | Sort-Object name, version)) {
        $packageDir = Split-Path -Parent $package.manifest_path
        $licenseFiles = Get-ChildItem -LiteralPath $packageDir -File | Where-Object {
            $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT)([._-].+)?$'
        }
        if ($package.name -eq 'epaint_default_fonts') {
            $licenseFiles = @($licenseFiles) + @(Get-ChildItem -LiteralPath (Join-Path $packageDir 'fonts') -Filter '*.txt' -File)
        }
        [void] $notices.AppendLine("$($package.name) $($package.version) [$($package.license)]")
        foreach ($file in $licenseFiles) {
            [void] $notices.AppendLine("--- $($file.Name) ---")
            [void] $notices.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
        [void] $notices.AppendLine()
    }
    [IO.File]::WriteAllText($noticesPath, $notices.ToString())

    $exe = Join-Path $metadata.target_directory "$target/release/autoclicker.exe"
    $archiveName = "autoclicker-$Tag-windows-x64.zip"
    $archive = Join-Path $output $archiveName
    Compress-Archive -LiteralPath @($exe, (Join-Path $root 'README.md'), $noticesPath) -DestinationPath $archive -Force
    $digest = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    # sha256sum expects a portable line ending and the basename of its input.
    [IO.File]::WriteAllText("$archive.sha256", "$digest  $archiveName`n")
    Write-Output $archive
}
finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $previousFlags
    Pop-Location
}
