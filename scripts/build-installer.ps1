# Builds the Windows installer from the files as they are now, committed or
# not, and puts it in the dist folder beside the repository.
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
#
# It builds in a copy, so a running dev server is not disturbed. The copy and
# its build cache stay in the temp folder to make the next build faster; they
# can be deleted at any time.
param([string]$Out)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
if (-not $Out) { $Out = Join-Path (Split-Path $repo) 'dist' }
$work = Join-Path $env:LOCALAPPDATA 'Temp\brigantine-installer'
$copy = Join-Path $work 'src'
$target = Join-Path $work 'target'
$began = Get-Date

function Write-Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }
function Assert-Ok($what) { if ($LASTEXITCODE) { throw "$what failed (exit code $LASTEXITCODE). The installer was not updated." } }

# One at a time: two builds would mix their files in the copy.
New-Item -ItemType Directory -Force $copy, $Out | Out-Null
try { $lock = [IO.File]::Open((Join-Path $work 'lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
catch { throw 'Another installer build is already running.' }

$old = @{}
foreach ($n in 'CARGO_TARGET_DIR', 'CARGO_ENCODED_RUSTFLAGS', 'PATH') { $old[$n] = [Environment]::GetEnvironmentVariable($n) }
Push-Location $repo
try {
  Write-Step 'Copying the source'
  $commit = git log -1 --format='%h %s'
  Assert-Ok 'Reading the repository'
  $changed = @(git status --short)
  Write-Host "Commit: $commit"
  if ($changed) { Write-Host 'With these uncommitted changes:'; $changed | ForEach-Object { Write-Host "  $_" } }

  # Tracked and new files, without ignored ones. Copied byte for byte, as a
  # fresh checkout could change line endings in the bridge.
  $files = @(git -c core.quotepath=off ls-files -co --exclude-standard | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
  $keep = @{}
  foreach ($f in $files) {
    $to = Join-Path $copy $f
    $keep[[IO.Path]::GetFullPath($to)] = $true
    if ((Test-Path -LiteralPath $to) -and (Get-FileHash -LiteralPath $to).Hash -eq (Get-FileHash -LiteralPath $f).Hash) { continue }
    New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
    Copy-Item -LiteralPath $f $to -Force
    # Newer than the last build, so cargo sees it changed.
    (Get-Item -LiteralPath $to).LastWriteTime = Get-Date
  }
  # Files since deleted or renamed; not what the build itself made.
  Get-ChildItem $copy -Force | Where-Object { $_.Name -notin 'node_modules', '.svelte-kit', 'build' } |
    ForEach-Object { if ($_.PSIsContainer) { Get-ChildItem $_.FullName -Recurse -File -Force } else { $_ } } |
    Where-Object { -not $keep[$_.FullName] -and $_.FullName -notlike "$copy\src-tauri\gen\*" } |
    Remove-Item -Force

  Set-Location $copy
  $stamp = Join-Path $work 'packages'
  $packages = (Get-FileHash package-lock.json).Hash
  if (-not (Test-Path node_modules) -or -not (Test-Path $stamp) -or (Get-Content $stamp) -ne $packages) {
    Write-Step 'Installing packages'
    npm ci --prefer-offline --no-audit --no-fund
    Assert-Ok 'Installing packages'
    Set-Content $stamp $packages
  }

  Write-Step 'Checking types'
  npm run check -- --threshold warning
  Assert-Ok 'The type check'

  Write-Step 'Building (several minutes the first time)'
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
  $env:CARGO_TARGET_DIR = $target
  # Keeps this PC's folder names, and so the user name, out of the program.
  $env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=C:\Users\user"
    "--remap-path-prefix=$env:USERPROFILE\.cargo\registry\src=crates"
    "--remap-path-prefix=$env:USERPROFILE\.cargo\git\checkouts=git"
    "--remap-path-prefix=$copy=brigantine"
    '-Clink-arg=/PDBALTPATH:%_PDB%'
  ) -join [char]0x1f
  $bundle = Join-Path $target 'release\bundle\nsis'
  if (Test-Path $bundle) { Remove-Item "$bundle\*.exe" -Force }
  npx tauri build --bundles nsis
  Assert-Ok 'The build'
  $setup = @(Get-ChildItem "$bundle\*-setup.exe")
  if ($setup.Count -ne 1) { throw "Expected one installer in $bundle, found $($setup.Count)." }

  Write-Step 'Looking for personal paths'
  # The interface is compressed inside the program, so its files are read too.
  $latin = [Text.Encoding]::GetEncoding(28591)
  $words = $env:USERNAME, ($env:USERNAME.ToCharArray() -join "`0")
  # The public address updates come from may well have the name in it.
  $config = Get-Content src-tauri\tauri.conf.json -Raw -Encoding UTF8 | ConvertFrom-Json
  $public = @($config.plugins.updater.endpoints)
  $look = @(Get-Item "$target\release\brigantine.exe") + $setup + @(Get-ChildItem build -Recurse -File)
  $found = @($look | Where-Object {
      $text = $latin.GetString([IO.File]::ReadAllBytes($_.FullName))
      foreach ($address in $public) { $text = $text.Replace($address, '') }
      $words | Where-Object { $text.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0 }
    })
  if ($found) { throw "Your user name is in: $($found.Name -join ', '). The installer was not updated." }
  Write-Host "None in $($look.Count) files."

  Copy-Item $setup[0].FullName $Out -Force
  $done = Get-Item (Join-Path $Out $setup[0].Name)
  Write-Step 'Done'
  Write-Host ('{0}  ({1:n1} MB, took {2:n0} min {3} s)' -f $done.FullName, ($done.Length / 1MB), [Math]::Floor(((Get-Date) - $began).TotalMinutes), ((Get-Date) - $began).Seconds)
}
finally {
  Pop-Location
  foreach ($n in $old.Keys) { [Environment]::SetEnvironmentVariable($n, $old[$n]) }
  $lock.Dispose()
}
