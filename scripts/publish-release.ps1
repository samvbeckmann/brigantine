# Publishes the installer in the dist folder as a GitHub release, which is
# where the app looks for updates. Run build-installer.ps1 first.
#
#   powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1 -Notes "What changed"
#
# It signs the installer with the update key and asks for the key's password.
# To make the key, once per project:
#
#   npx.cmd tauri signer generate -w "$env:USERPROFILE\.tauri\brigantine.key"
#
# and put the contents of brigantine.key.pub in "pubkey" in tauri.conf.json.
# Keep the key and its password safe and private: copies of the app only
# accept updates signed with it.
param(
  [Parameter(Mandatory)][string]$Notes,
  [string]$Key = "$env:USERPROFILE\.tauri\brigantine.key",
  # Signs and writes latest.json, but publishes nothing.
  [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$dist = Join-Path (Split-Path $repo) 'dist'
function Assert-Ok($what) { if ($LASTEXITCODE) { throw "$what failed (exit code $LASTEXITCODE). Nothing was published." } }

Push-Location $repo
try {
  $config = Get-Content src-tauri\tauri.conf.json -Raw -Encoding UTF8 | ConvertFrom-Json
  $version = $config.version
  $tag = "v$version"
  $setup = Join-Path $dist "Brigantine_${version}_x64-setup.exe"

  if (-not (Test-Path $Key)) { throw "There is no update key at $Key. The top of this script says how to make one." }
  if ((Get-Content "$Key.pub" -Raw).Trim() -ne $config.plugins.updater.pubkey) { throw 'The "pubkey" in tauri.conf.json is not the public half of the update key.' }
  if (-not (Test-Path $setup)) { throw "There is no installer for $version in $dist. Run build-installer.ps1 first." }
  $origin = git remote get-url origin
  if ($origin -notmatch 'github\.com[:/](.+?)(\.git)?$') { throw 'The repository has no GitHub remote.' }
  $github = $Matches[1]

  if (-not $DryRun) {
    # A release is a point in the public history, built from just that.
    if (git status --porcelain) { throw 'There are uncommitted changes. Commit and push them, then build the installer again.' }
    git fetch --quiet origin main
    Assert-Ok 'Reading GitHub'
    $head = git rev-parse HEAD
    if ($head -ne (git rev-parse origin/main)) { throw 'This is not the commit on GitHub. Push first.' }
    $when = [DateTimeOffset]::FromUnixTimeSeconds([long](git log -1 --format=%ct)).LocalDateTime
    if ((Get-Item $setup).LastWriteTime -lt $when) { throw 'The installer is older than the last commit. Run build-installer.ps1 again.' }
    if (git ls-remote --tags origin $tag) { throw "$version is already released. Raise the version first." }
  }

  # The version goes in the signature, so an old installer can't pass as new.
  npx tauri signer sign --private-key-path $Key --app-version $version $setup
  Assert-Ok 'Signing'
  $name = Split-Path $setup -Leaf
  $latest = Join-Path $dist 'latest.json'
  $json = [ordered]@{
    version = $version
    notes = $Notes
    pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = @{ 'windows-x86_64' = [ordered]@{
        signature = (Get-Content "$setup.sig" -Raw).Trim()
        url = "https://github.com/$github/releases/download/$tag/$name"
      } }
  } | ConvertTo-Json -Depth 5
  # Without a byte order mark, which the updater can't read.
  [IO.File]::WriteAllText($latest, $json)

  if ($DryRun) { Write-Host "Signed $name and wrote $latest. Nothing was published."; return }
  $body = Join-Path ([IO.Path]::GetTempPath()) "brigantine-$tag.md"
  [IO.File]::WriteAllText($body, $Notes)
  gh release create $tag $setup $latest --repo $github --target $head --title "Brigantine $version" --notes-file $body
  Assert-Ok 'Publishing'
  Remove-Item $body
}
finally { Pop-Location }
