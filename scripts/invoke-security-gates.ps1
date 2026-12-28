[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ExpectedCommit,
    [Parameter(Mandatory)][string]$ValidationRoot,
    [Parameter(Mandatory)][string]$ScannerRoot
)
$ErrorActionPreference = 'Stop'
function Invoke-Checked([string]$Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command exited $LASTEXITCODE" }
}
if ($ExpectedCommit -cnotmatch '^[0-9a-f]{64}$' -or (Invoke-Checked git @('rev-parse','HEAD')) -cne $ExpectedCommit) { throw 'Unexpected HEAD' }
if ((Invoke-Checked git @('rev-parse','--is-shallow-repository')) -ne 'false') { throw 'Full reachable history is required for secret scan' }
if (Invoke-Checked git @('status','--porcelain=v1','--untracked-files=all')) { throw 'Use an exact clean checkout' }
$root = [System.IO.Path]::GetFullPath($ValidationRoot)
if ([System.IO.Path]::GetFullPath($env:CARGO_HOME) -ne (Join-Path $root 'cargo-home')) { throw 'Use the dedicated validation Cargo cache' }
if ([System.IO.Path]::GetFullPath($ScannerRoot) -ne (Join-Path $root 'scanners')) { throw 'Use the dedicated scanner directory' }
$gitleaks = Join-Path $ScannerRoot 'gitleaks.exe'
$deny = Join-Path $ScannerRoot 'cargo-deny.exe'
if ((Get-FileHash -LiteralPath $gitleaks).Hash -ine '17157e2ee8b76fc8b1d8bee607a250e34b8a8023c8bc81822d4b5ee4d78fcb7c') { throw 'Unexpected Gitleaks executable' }
if ((Get-FileHash -LiteralPath $deny).Hash -ine '634edbb3b40146edad493c73167f40d39f83635488282b2ee16ce122119b2552') { throw 'Unexpected Cargo Deny executable' }
Invoke-Checked $gitleaks @('version')
Invoke-Checked $deny @('--version')
# Avoid repository-local suppressions and raw reports; only redacted scanner logs.
$config = Join-Path $ScannerRoot 'gitleaks-default.toml'
$ignore = Join-Path $ScannerRoot 'gitleaks-empty.ignore'
"[extend]`nuseDefault = true" | Set-Content -Encoding utf8 -LiteralPath $config
New-Item -ItemType File -Path $ignore -ErrorAction Stop | Out-Null
Write-Output "Reachable Git commits: $(Invoke-Checked git @('rev-list','--count',$ExpectedCommit)); scanner parsed-diff count is separate."
Invoke-Checked python @('scripts/test-gitleaks-merge-diffs.py',$gitleaks,(Join-Path $ScannerRoot 'merge-secret-fixture'),$config,$ignore)
Invoke-Checked $gitleaks @('git', '--config', $config, '--gitleaks-ignore-path', $ignore, '--ignore-gitleaks-allow', "--log-opts=--root --diff-merges=separate $ExpectedCommit", '--redact=100', '--no-banner', '--no-color', '--timeout=120', '.')

# Refresh public RustSec DB, then use offline checks with no advisory ignores.
Invoke-Checked $deny @('--config','deny.toml','--locked','--manifest-path','desktop/src-tauri/Cargo.toml','fetch','db')
$dbs = @(Get-ChildItem -LiteralPath (Join-Path $env:CARGO_HOME 'advisory-dbs') -Directory)
if ($dbs.Count -ne 1) { throw 'Expected one advisory database' }
$db = $dbs[0].FullName
$revision = Invoke-Checked git @('-C',$db,'rev-parse','HEAD')
$remote = Invoke-Checked git @('ls-remote','https://github.com/RustSec/advisory-db.git','HEAD')
if (($remote -split '\s+')[0] -cne $revision) { throw 'RustSec DB changed during fetch; repeat in fresh validation directory' }
if (Invoke-Checked git @('-C',$db,'status','--porcelain')) { throw 'Advisory database is dirty' }
Write-Output "RustSec DB: $revision; $(Invoke-Checked git @('-C',$db,'log','-1','--format=%cI'))"

$graphs = @(
    @{ name='core'; manifest='Cargo.toml'; features='' },
    @{ name='native'; manifest='desktop/src-tauri/Cargo.toml'; features='tauri/custom-protocol' },
    @{ name='mock'; manifest='desktop/src-tauri/Cargo.toml'; features='mock-ipc-tests,tauri/custom-protocol' },
    @{ name='sqlite'; manifest='platform/sqlite-profiles/Cargo.toml'; features='' },
    @{ name='wallpaper'; manifest='platform/wallpaper-engine/Cargo.toml'; features='' }
)
foreach ($graph in $graphs) {
    $args = @('metadata','--format-version','1','--locked','--offline','--filter-platform','x86_64-pc-windows-msvc','--manifest-path',$graph.manifest)
    if ($graph.features) { $args += @('--features',$graph.features) }
    $metadata = Join-Path $ScannerRoot "metadata-license-$($graph.name).json"
    Invoke-Checked cargo $args | Set-Content -Encoding utf8 -LiteralPath $metadata
    Write-Output "Dependency checks: $($graph.name)"
    Invoke-Checked $deny @('--config','deny.toml','--manifest-path',$graph.manifest,'--metadata-path',$metadata,'--target','x86_64-pc-windows-msvc','--offline','--locked','check','advisories','licenses','sources')
}

# Public exact lock audit with isolated package-manager configuration, no scripts.
$user = Join-Path $ScannerRoot 'npm-user.npmrc'
$global = Join-Path $ScannerRoot 'npm-global.npmrc'
New-Item -ItemType File -Path $user | Out-Null
New-Item -ItemType File -Path $global | Out-Null
Push-Location -LiteralPath 'desktop'
try {
    Invoke-Checked npm.cmd @('audit','--audit-level=low','--package-lock-only','--ignore-scripts','--registry=https://registry.npmjs.org',"--userconfig=$user","--globalconfig=$global","--cache=$root\npm-cache")
} finally { Pop-Location }

# Verify exact source archive obligations, including npm license declarations.
$actual = Join-Path $ScannerRoot 'source-license-inventory.json'
Invoke-Checked python @('scripts/windows-source-license-inventory.py','--cache',$root,'--metadata',$ScannerRoot) | Set-Content -Encoding utf8 -LiteralPath $actual
Invoke-Checked python @('scripts/check-source-license-inventory.py',$actual)
if (Invoke-Checked git @('status','--porcelain=v1','--untracked-files=all')) { throw 'Security checks changed tracked or unignored files' }
