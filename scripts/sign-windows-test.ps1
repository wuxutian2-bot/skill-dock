# Sign local test copies. Never add the signer to Root or TrustedPublisher.
[CmdletBinding()]
param([Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint)

$ErrorActionPreference = 'Stop'
$cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$Thumbprint"
if ($cert.Subject -ne 'CN=SkillIsland Test Only' -or $cert.Issuer -ne $cert.Subject -or
    !$cert.HasPrivateKey -or $cert.NotAfter -le (Get-Date) -or $cert.NotBefore -gt (Get-Date) -or
    $cert.EnhancedKeyUsageList.ObjectId -notcontains '1.3.6.1.5.5.7.3.3') {
    throw 'Expected a current SkillIsland test code signing certificate with a private key.'
}
$signTool = Get-Item 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe' |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$signTool) { throw 'Windows SDK SignTool is required.' }
$root = Split-Path -Parent $PSScriptRoot
$previousTarget = $env:CARGO_TARGET_DIR
Push-Location -LiteralPath $root
try {
    $version = (Get-Content -Raw -Encoding UTF8 src-tauri\tauri.conf.json | ConvertFrom-Json).version
    $baseName = "SkillIsland-$version-Windows-x64-Test"
    $output = Join-Path $root "release\$version\self-signed-test"
    $work = Join-Path $root 'work\sign-windows-test'
    $env:CARGO_TARGET_DIR = Join-Path $work 'target'
    $target = Join-Path $env:CARGO_TARGET_DIR 'release'
    $config = Join-Path $work 'signing.json'
    New-Item -ItemType Directory -Force -Path $target, $output | Out-Null
    $settings = @{ bundle = @{ windows = @{
        certificateThumbprint = $cert.Thumbprint
        digestAlgorithm = 'sha256'
    }}}
    [IO.File]::WriteAllText($config, ($settings | ConvertTo-Json -Depth 5))
    $app = Join-Path $target 'skill-island.exe'
    Copy-Item -LiteralPath 'src-tauri\target\release\skill-island.exe' -Destination $app -Force
    & .\node_modules\.bin\tauri.cmd bundle --bundles nsis --config $config --ci
    if ($LASTEXITCODE -ne 0) { throw 'Test installer build failed.' }
    $setup = Join-Path $target "bundle\nsis\SkillIsland_$($version)_x64-setup.exe"
    $portable = Join-Path $work "$baseName-Portable.exe"
    Copy-Item -LiteralPath 'src-tauri\target\release\skill-island.exe' -Destination $portable -Force
    & $signTool.FullName sign /s My /sha1 $cert.Thumbprint /fd SHA256 /d 'SkillIsland Test Only' $portable
    if ($LASTEXITCODE -ne 0) { throw 'Portable signing failed.' }
    $artifacts = [ordered]@{
        "$baseName-Setup.exe" = $setup
        "$baseName-Portable.exe" = $portable
    }
    $hashes = foreach ($name in $artifacts.Keys) {
        $source = $artifacts[$name]
        $signature = Get-AuthenticodeSignature -LiteralPath $source
        if ($signature.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or
            $signature.Status -in @('NotSigned', 'HashMismatch')) {
            throw "Missing or unexpected signature on $name"
        }
        $dest = Join-Path $output $name
        Copy-Item -LiteralPath $source -Destination $dest -Force
        (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant() + "  $name"
    }
    $hashes | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding Ascii
    & node scripts/sign-updates.mjs --if-key --windows-test
    if ($LASTEXITCODE -ne 0) { throw 'Update signing failed.' }
    Write-Output $output
} finally {
    $env:CARGO_TARGET_DIR = $previousTarget
    Pop-Location
}
