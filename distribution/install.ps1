# Installs qc (Quoterm Core) on Windows, or updates it:
#
#   powershell -c "irm https://raw.githubusercontent.com/q0tik/quoterm-core/releases/core/install.ps1 | iex"
#
# Into %LOCALAPPDATA%\Programs\quoterm-core (qc.exe, Microsoft's ConPTY
# beside it), added to your PATH. Until the old names go (2026-12-31),
# herdr-core.exe and hc.exe (hc only if no other hc exists) are links to qc.
# A qc already there is swapped the planned way (qc update --from): running
# terminals keep running. An older install in Programs\herdr-core is updated
# where it is, and gets qc.exe beside it. No admin needed.
# QC_VERSION=0.2.0 picks a version; QC_RELEASES_URL points elsewhere
# (tests); QC_INSTALL_DIR installs elsewhere. Their older names (HC_*, and
# HERDR_RELEASES_URL for QC_RELEASES_URL) still work.
#
# `-File install.ps1 <release zip> [session]` installs from a zip already
# here, checked by whoever put it here, and removes both files after
# (`qc machine add` from another machine does that).

# Its own scope: under `irm | iex` it would otherwise set the caller's variables.
& {
$zip, $session = $args
if ($session) { $env:QC_SESSION = $session; $env:HC_SESSION = $session } # an older qc reads HC_
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

# throw, not exit: under `irm | iex`, exit would close the person's window.
function Fail($why) { throw "qc: $why" }

function Either($new, $old) { if ($new) { $new } else { $old } } # QC_, else its older name
$releases = Either $env:QC_RELEASES_URL $env:HERDR_RELEASES_URL
$releases = if ($releases) { $releases.TrimEnd("/") } else { "https://raw.githubusercontent.com/q0tik/quoterm-core/releases" }
$want = Either $env:QC_VERSION $env:HC_VERSION
$dir = Either $env:QC_INSTALL_DIR $env:HC_INSTALL_DIR
$older = Join-Path $env:LOCALAPPDATA "Programs\herdr-core" # before qc
if (-not $dir) {
    $dir = Join-Path $env:LOCALAPPDATA "Programs\quoterm-core"
    if ((Test-Path "$older\herdr-core.exe") -and -not (Test-Path "$dir\qc.exe")) { $dir = $older } # before qc
}
# The installed one: qc.exe, or herdr-core.exe from a release before qc.
$exe = @("qc.exe", "herdr-core.exe") | ForEach-Object { Join-Path $dir $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
$arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
if ($arch -ne "AMD64") { Fail "no build for $arch Windows yet (x64 only)" }
$target = "windows-x86_64"
# Windows' own tar opens zips; Git Bash's, often first on PATH, can't.
$tar = Join-Path $env:SystemRoot "System32\tar.exe"
if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue) -or -not (Test-Path $tar)) {
    Fail "needs curl.exe and tar.exe (Windows 10 1803 or newer)"
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) "hc-install-$PID"
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
  if ($zip) {
    Copy-Item $zip "$tmp\hc.zip"
  } else {
    $manifest = if ($want) { "$releases/core/$want/manifest.json" } else { "$releases/core/latest.json" }
    curl.exe -fsSL $manifest -o "$tmp\manifest.json"
    if ($LASTEXITCODE) { Fail "cannot reach $manifest" }
    $m = Get-Content -Raw "$tmp\manifest.json" | ConvertFrom-Json
    $t = $m.targets.$target
    if (-not $t.url -or -not $t.sha256) { Fail "no build for $target in $manifest" }

    # Tells the release server's download counter a new install from an
    # update; the file is the same either way. Only plain URLs on the release
    # server in use are marked: one with a query or fragment (a mirror's
    # signed URL) is fetched exactly as the manifest gives it.
    $src = if ($exe) { "update" } else { "install" }
    $plain = $t.url.StartsWith("$releases/", [StringComparison]::Ordinal) -and $t.url.IndexOfAny([char[]]"?#") -lt 0
    $download = if ($plain) { "$($t.url)?src=$src" } else { $t.url }
    curl.exe -fsSL $download -o "$tmp\hc.zip"
    if ($LASTEXITCODE) { Fail "download failed: $($t.url)" }
    # .NET, not Get-FileHash: that one fails when PowerShell 7 starts 5.1.
    $stream = [IO.File]::OpenRead("$tmp\hc.zip")
    try { $got = -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
    if ($got -ne $t.sha256) { Fail "the download is damaged (checksum mismatch); try again" }
  }
    New-Item -ItemType Directory -Force "$tmp\hc" | Out-Null
    & $tar -xf "$tmp\hc.zip" -C "$tmp\hc"
    # An older herdr-core.exe swaps in only a build that says hc, not qc: one run by its old name does.
    $name = if ($exe -and $exe.EndsWith("herdr-core.exe")) { "herdr-core.exe" } else { "qc.exe" }
    $new = @($name, "qc.exe", "herdr-core.exe") | ForEach-Object { "$tmp\hc\$_" } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($LASTEXITCODE -or -not $new -or -not (Test-Path "$tmp\hc\conpty\conpty.dll")) { Fail "the download holds no complete qc" }
    $version = (& $new --version) -replace "^[hq]c ", ""
    if ($LASTEXITCODE) { Fail "the downloaded qc does not run on this machine" }

    New-Item -ItemType Directory -Force $dir | Out-Null
    if ($exe) {
        # Swapped the planned way, so its terminals keep running.
        & $exe update --from $new | Out-Null
        if ($LASTEXITCODE) { Fail "updating $exe failed (see above)" }
        Write-Host "qc updated to $version."
    } else {
        $exe = Join-Path $dir "qc.exe"
        Copy-Item -Force $new $exe
        Copy-Item -Recurse -Force "$tmp\hc\conpty" $dir
        Write-Host "qc $version installed into $dir."
    }
    Copy-Item -Recurse -Force "$tmp\hc\THIRD-PARTY-NOTICES" $dir -ErrorAction SilentlyContinue
    # Until the old names go: qc.exe, herdr-core.exe and hc.exe are links to one file.
    foreach ($alias in "qc.exe", "herdr-core.exe", "hc.exe") {
        $at = Join-Path $dir $alias
        $taken = ($alias -eq "hc.exe") -and (Get-Command hc -ErrorAction SilentlyContinue) # another hc, not qc
        if (-not (Test-Path $at) -and -not $taken) { New-Item -ItemType HardLink -Path $at -Target $exe | Out-Null }
    }

    # The raw user PATH, so %VARIABLES% in it stay unexpanded and keep their type.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
    $raw = [string]$key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $listed = $raw -split ";" | Where-Object { $_.Trim().TrimEnd("\") -ieq $dir.TrimEnd("\") }
    if (-not $listed) {
        $kind = if ($key.GetValueNames() -contains "Path") { $key.GetValueKind("Path") } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
        $key.SetValue("Path", $(if ($raw) { "$($raw.TrimEnd(';'));$dir" } else { $dir }), $kind)
        # Setting any user variable tells running programs the environment changed.
        [Environment]::SetEnvironmentVariable("QC_INSTALLING", "1", "User")
        [Environment]::SetEnvironmentVariable("QC_INSTALLING", $null, "User")
        Write-Host "Added $dir to your PATH: new terminals have qc."
    }
    $key.Close()
    if (($env:Path -split ";") -notcontains $dir) { $env:Path += ";$dir" }
    Write-Host "Agents: qc --skill. People: qc --help."
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    if ($zip) { Remove-Item -Force $zip, $PSCommandPath -ErrorAction SilentlyContinue }
}
} @args
