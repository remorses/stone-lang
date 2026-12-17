# Install the Stone CLI (https://stonelang.org) on Windows:
#
#   irm https://stonelang.org/install.ps1 | iex
#
# $env:STONE_VERSION      release tag to install, like v0.2.0 (default: the latest release)
# $env:STONE_INSTALL_DIR  folder for stone.exe (default: ~\.local\bin, added to the user PATH)
#
# Errors throw instead of `exit`, so `iex` does not close the user's shell.
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  # Windows PowerShell 5.1 does not enable TLS 1.2 by default.
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $repo = 'remorses/stone-lang'
  $version = if ($env:STONE_VERSION) { $env:STONE_VERSION } else { 'latest' }
  $dir = if ($env:STONE_INSTALL_DIR) { $env:STONE_INSTALL_DIR } else { Join-Path $HOME '.local\bin' }
  $base = if ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" } else { "https://github.com/$repo/releases/download/$version" }

  # Windows on ARM runs the x86_64 binary through emulation.
  if (-not [Environment]::Is64BitOperatingSystem) { throw 'Stone needs 64-bit Windows' }
  $asset = 'stone-x86_64-pc-windows-msvc.zip'

  $tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
  New-Item -ItemType Directory -Path $tmp | Out-Null
  try {
    Write-Host "downloading $asset ($version)"
    Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile (Join-Path $tmp $asset)
    Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset.sha256" -OutFile (Join-Path $tmp "$asset.sha256")
    $expected = ((Get-Content -Raw (Join-Path $tmp "$asset.sha256")).Trim() -split '\s+')[0]
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $asset)).Hash
    if ($actual -ne $expected) { throw "checksum mismatch for ${asset}: expected $expected, got $actual" }

    Expand-Archive -Path (Join-Path $tmp $asset) -DestinationPath $tmp -Force
    $installed = & (Join-Path $tmp 'stone.exe') --version
    if ($LASTEXITCODE -ne 0) { throw 'The downloaded Stone binary cannot run on this system' }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Move-Item -Force (Join-Path $tmp 'stone.exe') (Join-Path $dir 'stone.exe')
  } finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
  }

  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  if (-not (($userPath -split ';') -contains $dir)) {
    [Environment]::SetEnvironmentVariable('Path', (@($dir, $userPath) | Where-Object { $_ }) -join ';', 'User')
    $env:Path = "$dir;$env:Path"
    Write-Host "added $dir to your user PATH; open a new terminal to use it everywhere"
  }
  Write-Host "installed $installed to $dir\stone.exe"
}