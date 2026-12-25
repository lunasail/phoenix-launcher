# Builds everything and leaves one file to share: installer\Phoenix Setup <version>.exe
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
# an override meant for another build would end up in the installer
'CARGO_TARGET_DIR', 'TAURI_CONFIG', 'PHOENIX_EXE', 'PHOENIX_UNINSTALL', 'PHOENIX_UPDATE_KEY' | ForEach-Object { Remove-Item "env:$_" -ErrorAction SilentlyContinue }

function Invoke-Step($name, $dir, $command) {
    Write-Host $name
    Push-Location $dir
    try {
        cmd /c "$command 2>&1" | Out-String -OutVariable text | Out-Null
        if ($LASTEXITCODE) { throw "$name failed:`n$text" }
    } finally { Pop-Location }
}

# a Phoenix that is open keeps its file, so that file steps aside and the build can go on
foreach ($f in 'phoenix-launcher.exe', 'deps\phoenix_launcher.exe') {
    $exe = Join-Path "$root\target\release" $f
    if (Test-Path $exe) {
        try { [IO.File]::Open($exe, 'Open', 'ReadWrite', 'None').Close() }
        catch { Rename-Item $exe ('{0}-old-{1:yyyyMMddHHmmss}.exe' -f [IO.Path]::GetFileNameWithoutExtension($exe), (Get-Date)) }
    }
}
Invoke-Step 'Building the window' "$root\ui" 'trunk build --release'
Invoke-Step 'Building Phoenix' $root 'cargo build --release -p phoenix-launcher'
Invoke-Step 'Building the uninstaller' $root 'cargo build --release -p setup --bin phoenix-uninstall'
Invoke-Step 'Building the installer' $root 'cargo build --release -p setup --bin phoenix-setup --features payload'

$version = [regex]::Match((Get-Content "$root\setup\Cargo.toml" -Raw), 'version = "([^"]+)"').Groups[1].Value
New-Item -ItemType Directory -Force "$root\installer" | Out-Null
$out = "$root\installer\Phoenix Setup $version.exe"
Copy-Item "$root\target\release\phoenix-setup.exe" $out -Force
Write-Host "$out, $([math]::Round((Get-Item $out).Length / 1MB, 1)) MB"
