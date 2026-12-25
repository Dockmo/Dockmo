# Installs Dockmo for this user on a Windows computer. No admin rights.
#
#   irm https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.ps1 | iex
#
# Downloads the newest release from GitHub, compares it with the checksum list
# of that release, and runs "dockmo --install". $env:DOCKMO_VERSION = "0.2.0"
# picks a version. To remove Dockmo: Settings > Apps > Installed apps.
& {
  $ErrorActionPreference = "Stop"
  $ProgressPreference = "SilentlyContinue"
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
  $repo = "https://github.com/Dockmo/Dockmo"

  # The registry tells the real processor, also from an emulated PowerShell.
  $arch = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment").PROCESSOR_ARCHITECTURE
  $cpu = switch ($arch) { "AMD64" { "x64" } "ARM64" { "arm64" } default { throw "There is no ready-made Dockmo for this processor ($arch)." } }

  $version = $env:DOCKMO_VERSION
  if (-not $version) {
    $version = (Invoke-RestMethod "https://api.github.com/repos/Dockmo/Dockmo/releases/latest" -UseBasicParsing).tag_name -replace "^v", ""
  }
  if ($version -notmatch "^[0-9.]+$") { throw "Can't find the newest version of Dockmo." }

  $name = "dockmo-$version-windows-$cpu"
  $from = if ($env:DOCKMO_DOWNLOAD) { $env:DOCKMO_DOWNLOAD } else { "$repo/releases/download/v$version" }
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ("dockmo-" + [Guid]::NewGuid())
  New-Item -ItemType Directory $tmp | Out-Null
  try {
    Write-Host "Downloading Dockmo $version..."
    Invoke-WebRequest "$from/$name.zip" -OutFile "$tmp\$name.zip" -UseBasicParsing
    Invoke-WebRequest "$from/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
    $line = Get-Content "$tmp\SHA256SUMS" | Where-Object { ($_ -split "\s+")[1] -eq "$name.zip" }
    $got = (Get-FileHash "$tmp\$name.zip" -Algorithm SHA256).Hash
    if (-not $line -or ($line -split "\s+")[0] -ne $got) { throw "The download is damaged. Please try again." }
    Expand-Archive "$tmp\$name.zip" $tmp
    $opts = @("--install") + @($env:DOCKMO_ARGS -split " " | Where-Object { $_ })
    $p = Start-Process "$tmp\$name\dockmo.exe" -ArgumentList $opts -PassThru
    # Not -Wait: that would also wait for the Dockmo it starts. Reading the
    # handle first is what makes ExitCode available later.
    $null = $p.Handle
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { throw "Dockmo could not be installed. If it is running, quit it from its tray icon and try again." }
    Write-Host "Dockmo is installed. Its settings page opens in your browser."
    Write-Host "If Windows asks about the network, allow private networks so your phone can connect."
  } finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
  }
}
