# Packaging

The installer is an NSIS setup program built from `native.nsi`. It installs for all users into Program
Files and asks for administrator rights once. `installer-hooks.nsh` then:

- runs PawnIO's official setup silently (`PawnIO_setup.exe -install -silent`) and keeps it in the
  install folder, so the app can remove or reinstall PawnIO when its modules are switched
- registers and starts `foxden-service.exe` as a Windows service
- stops the service before an update and removes it on uninstall
- on uninstall, removes VB-CABLE only if FoxDen installed it

## VB-CABLE

FoxDen ships VB-Audio's VB-CABLE (donationware, redistributed with permission) for the virtual
microphone. The pack goes unchanged into `vbcable` in the install folder, under the same locked
permissions as the rest; `foxden-service.exe vcable` refuses a setup anyone else could change.

The optional "Virtual microphone (VB-CABLE by VB-Audio)" component, checked by default, runs
`foxden-service.exe vcable install` elevated in the user's session. The app's Install button runs
the same command with a UAC prompt, never through the service, so VB-Audio's setup and the saving
and restoring of the default devices happen in the user's session. It skips VB-Audio's setup when
VB-CABLE is already present (hardware id `VBAudioVACWDM`) and only renames its endpoints;
otherwise it runs `VBCABLE_Setup_x64.exe -i -h` and records `VirtualMicInstalled` under
`HKLM\SOFTWARE\FoxDen`. A failure only shows in the install log, and FoxDen's install still
succeeds. Updates (`/UPDATE`) never install it; the app's Install button does it later.
Uninstalling runs `vcable remove`, which removes VB-CABLE (`-u -h`) only when that value says
FoxDen installed it.

## Releases

Releases are built on GitHub only. A setup program built on your own machine is for testing.

- `.github/workflows/build.yml` runs the tests and clippy, downloads PawnIO's setup (checked
  against its SHA-256) and VB-Audio's `VBCABLE_Driver_Pack46.zip` (checked against its SHA-256,
  and `VBCABLE_Setup_x64.exe` against its Authenticode signer), and builds the installer with its
  update signature. Start it by hand to test.
- `.github/workflows/release.yml` runs on a tag such as `v0.2.0`. It checks the tag is on `main`
  and matches the workspace version in `Cargo.toml`, builds with
  `build.yml` and drafts a release with the installer, its signature, `latest.json` and
  `SHA256SUMS.txt`. Publish the draft by hand.

To retry a release after a fix:

```powershell
git push origin :refs/tags/v0.2.0
git tag -d v0.2.0
```

## Updates

The app checks `releases/latest/download/latest.json` a minute after start and every hour,
and installs signed updates by itself. The signing key is the `TAURI_SIGNING_PRIVATE_KEY`
secret; the public key is `PUBKEY` in `native/src/updater.rs`. Losing the private key means no
further update can reach installed copies.

Updates run the installer with `/P /UPDATE`: it skips its pages and starts the app again when done.

## Local test build

```powershell
Invoke-WebRequest https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe -OutFile packaging/PawnIO_setup.exe
Invoke-WebRequest https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip -OutFile "$env:TEMP\VBCABLE_Driver_Pack46.zip"
if ((Get-FileHash "$env:TEMP\VBCABLE_Driver_Pack46.zip").Hash -ne 'BC44E8974191A5A2427D6C979E2DAB08DBB09925F3F435DFA2F0BA3E45B6EB90') { throw 'hash mismatch' }
Expand-Archive "$env:TEMP\VBCABLE_Driver_Pack46.zip" -DestinationPath packaging/vbcable -Force
cargo build --release -p foxden -p foxden-service -p foxden-mcp
makensis /DVERSION=0.18.0 /DAPP=target\release\foxden.exe /DSERVICE=target\release\foxden-service.exe /DMCP=target\release\foxden-mcp.exe /DPAWNIO=packaging\PawnIO_setup.exe /DOUT=FoxDen-setup.exe packaging\native.nsi
```

## Icons

`native/icons/icon.svg` is the icon. `native/icons/make-icons.ps1` renders every icon file
from it.
