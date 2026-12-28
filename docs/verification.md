# Screenshots and checks

[ClipSync](../README.md) · [Player guide](README.md) · [Editor](#library-and-editor) · [Lobbies](#in-a-lobby) · [Clip sharing](#clip-sharing) · [Development](#development)

These Windows captures use sample data. Open any image at its original resolution. The library and editor reflect the development build. Some earlier lobby screens predate the final kick-and-lock wording and OBS-only automatic sharing rules. See the [engineering audit](engineering-audit.md) for release checks.

## Library and editor

<p align="center">
  <a href="screens/library.png"><img src="screens/library.png" width="49%" alt="Local thumbnails and clip lengths in My clips"></a>
  <a href="screens/preview.png"><img src="screens/preview.png" width="49%" alt="Playing a local replay without joining a lobby"></a>
</p>

<p align="center">
  <a href="screens/editor.png"><img src="screens/editor.png" width="49%" alt="A video segment selected between two cuts"></a>
  <a href="screens/editor-menu.png"><img src="screens/editor-menu.png" width="49%" alt="Right-click a segment to split, separate audio or delete"></a>
</p>

[![A muted section of a replay in the audio timeline](screens/audio-editor.png)](screens/audio-editor.png)

[Zoomed timeline](screens/audio-zoom.png) · [Compact editor](screens/audio-compact.png) · [Editing controls](README.md#cut-a-clip)

## Recorder setup

<p align="center">
  <a href="recorder-picker.png"><img src="recorder-picker.png" width="49%" alt="Choose a recorder"></a>
  <a href="screens/shortcuts.png"><img src="screens/shortcuts.png" width="49%" alt="Match your recorder shortcut and run a test clip"></a>
</p>

[Compact picker](screens/compact.png) · [No recorders](screens/no-recorders.png) · [OBS setup](screens/obs.png) · [Manual sharing](screens/sharing-setup.png) · [Automatic sharing](screens/automatic.png)

## Create or join

<p align="center">
  <a href="screens/create.png"><img src="screens/create.png" width="49%" alt="Create a lobby"></a>
  <a href="screens/play-together.png"><img src="screens/play-together.png" width="49%" alt="Join with a six-character code"></a>
</p>

[Invalid invite](screens/invalid.png) · [Connecting](screens/loading.png)

## Settings

<p align="center">
  <a href="screens/settings.png"><img src="screens/settings.png" width="49%" alt="Settings with editable shortcuts"></a>
  <a href="screens/discard.png"><img src="screens/discard.png" width="49%" alt="Discard unsaved changes"></a>
</p>

[In a lobby](screens/config.png) · [Shortcut conflict](screens/badkey.png) · [Short window](screens/shortConflict.png)

## In a lobby

<p align="center">
  <a href="screens/lobby.png"><img src="screens/lobby.png" width="49%" alt="Four players from the host’s perspective"></a>
  <a href="screens/guest.png"><img src="screens/guest.png" width="49%" alt="Four players from a guest’s perspective"></a>
</p>

| Players | Host | Guest |
| --- | --- | --- |
| 1 | [Waiting](screens/waiting.png) | — |
| 2 | [Host](screens/two.png) | [Guest](screens/two-guest.png) |
| 4 | [Host](screens/lobby.png) | [Guest](screens/guest.png) |
| 8 | [Full lobby](screens/eight.png) | [Locked lobby](screens/eight-guest.png) |

<details>
<summary>Player controls, recorder status and layout checks</summary>

- [Code copied](screens/copied.png) · [Kick menu](screens/remove.png) · [Paused](screens/paused.png)
- [Discord running](screens/hover.png) · [OBS ready](screens/remote.png)
- [Long names](screens/long-names.png) · [Multilingual names](screens/duplicated.png) · [Long kick target](screens/removeLong.png) · [Narrow window](screens/narrow-lobby.png)

</details>

## Clip sharing

<p align="center">
  <a href="screens/review.png"><img src="screens/review.png" width="49%" alt="Review the clip before sending"></a>
  <a href="screens/auto-share.png"><img src="screens/auto-share.png" width="49%" alt="Confirm recipients for automatic sharing"></a>
</p>

[Choose a clip or folder](screens/clips.png) · [Sending](screens/firstclip.png) · [Queue](screens/sending.png) · [Narrow window](screens/narrow-review.png)

## Verify the download

Download the [Windows x64 ZIP](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Windows-x64.zip) and [SHA256SUMS.txt](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/SHA256SUMS.txt) from the same release. In the download folder, run the following command and compare the hash with the ZIP entry.

```powershell
Get-FileHash .\ClipSync-Windows-x64.zip -Algorithm SHA256
```

With the [GitHub CLI](https://cli.github.com/) installed, verify that the archive came from ClipSync’s Windows build on `main`.

```powershell
gh attestation verify .\ClipSync-Windows-x64.zip `
  --repo alvin-cmd/ClipSync `
  --signer-workflow alvin-cmd/ClipSync/.github/workflows/windows.yml `
  --source-ref refs/heads/main
```

You can run the same checks on `ClipSync.exe` after extraction. If a check fails, stop and compare your download with the [release files](https://github.com/alvin-cmd/ClipSync/releases/tag/v0.1.0-alpha.5) before opening the app.


## Verify the Store executable

For version **1.0.0.0**, use the [archived signed build evidence and exact commands](releases/1.0.0.0/README.md). Those files also let you verify a local rebuild before the Store version is available.

The Store product is **ClipSync - Shared Replays**. Microsoft assigns the package identity and signs the distributed package. A GitHub attestation binds the unsigned executable to a particular workflow, source commit and ref. A separate clean build checks whether that source produces the same bytes. This procedure is ready for a Store installation. No Store-delivered executable has been verified yet.

1. Find the full 40-character commit and source ref on the public [Windows workflow run](https://github.com/alvin-cmd/ClipSync/actions/workflows/windows.yml) for your version. Cross-check the maintainer's release notes and inspect the source and build scripts at that commit. Do not take the commit solely from an unverified download.
2. Save `build.json` and `SHA256SUMS.txt` from that run or matching release in a separate directory. If present, the portable ZIP and original pre-Store MSIX are also checked. Use a trusted Windows x64 PC, PowerShell 7.4+, Git and a current authenticated GitHub CLI. A fresh checkout avoids stale compiler outputs or local build overrides.
3. Replace the sample path and commit below. Use the actual source ref, e.g. `refs/tags/v0.1.0-alpha.6` only if that tag was built. Leave the installed files in place. Never take ownership of WindowsApps or disable signature checks.

```powershell
$commit = '<full public commit>'
$ref = 'refs/heads/main'
$proof = 'C:\Downloads\ClipSync-evidence'
git clone https://github.com/alvin-cmd/ClipSync.git ClipSync-verify
Set-Location ClipSync-verify
git checkout --detach $commit
./scripts/Verify-ClipSync.ps1 -Commit $commit -SourceRef $ref -Evidence $proof -Installed
```

For the matching new portable release or a pre-publication rehearsal, replace `-Installed` with `-Executable "$proof\ClipSync.exe"` after extracting the executable. Use the recorded ref, including `refs/heads/release/microsoft-store` for a preparation build. The older alpha.5 uses the separate procedure above.

To reproduce the entire unsigned upload on a second clean checkout of the same commit, run `./.github/build.ps1 -Store` and compare the SHA-256 of `dist/SHA256SUMS.txt` to the verified original checksum list. This covers the full executable, portable archive, unsigned MSIX and build record. Starting after the [initial rehearsal](https://github.com/alvin-cmd/ClipSync/actions/runs/52130047284), the build also sets the unsigned MakeAppx ZIP64 header dates to 2000-01-01. It validates the SDK archive layout and rejects signed packages before setting those dates. Never apply this step to a downloaded package or to an installed executable.

The [verifier](../scripts/Verify-ClipSync.ps1) checks the attestations on the checksum list and build record against this repository, workflow, full commit and ref, then checks the locked dependency digest. Installed mode requires the assigned package name, publisher, family, x64, healthy Store signature kind and exact three-part version. Microsoft reserves the fourth component. The manifest must launch the expected executable. It hashes that file, checks its own GitHub attestation and compares it to a new locked release build. A copied, modified or re-signed executable with different bytes fails. An inaccessible installation, missing evidence or unavailable GitHub API also stops verification.

The comparison covers every byte of ClipSync.exe. It does not certify the operating system, compiler, services, other package resources or the entire re-signed Store container. Keep the two MSIX hashes separate. No signature bytes or PE fields are stripped during verification. The [build scripts](../.github/build.ps1) pin Rust, WinLibs and SDK tooling, fix the build epoch, remove the PE timestamp, remap paths, and use stable portable archive order and timestamps. The [workflow](../.github/workflows/windows.yml) compares two isolated builds before attesting. See the [Store audit](store-audit.md), [GitHub attestation documentation](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) and [Microsoft version rules](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/package-version-numbering).

## Development

### Build from source

On Windows x64 with PowerShell 7.4 or newer and Git, use the [pinned build tools](../.github/toolchain.ps1). Run these commands in PowerShell from the repository root.

```powershell
./.github/build.ps1 -ExeOnly
.\target\release\clipsync.exe
```

For the portable ZIP, follow the [Windows installation instructions](../README.md#install-on-windows).

### Run the checks

From the same directory, run the following commands in PowerShell.

```powershell
. ./.github/toolchain.ps1
cargo fmt --all -- --check
cargo clippy --locked --all-targets `
  -- -D warnings
cargo test --release --locked
```

The default suite uses local peers and a simulated OBS server. It disables recorder output, global shortcut registration and public invite publishing. The ignored `public_invite_round_trip` test publishes a temporary invite and requires internet access.

### What the tests cover

| Area | Coverage |
| --- | --- |
| Recorder discovery | Windows process enumeration and fixtures for installed, running, closed and restarted apps. Failed scans preserve the previous result. |
| Save requests | Shortcut conflicts, partial key delivery, canceled requests and a local OBS protocol simulator. The simulator exercises disabled replay, rejected saves, bad replies and timeouts. |
| Lobbies | Real local peer traffic with in-memory discovery. Tests cover up to eight players, simultaneous requests, recorder status, pause, locking, kicking with a pending request, reused slots, reconnects and host shutdown. |
| UI | First-run sharing, unsaved edits, saving and canceling settings during a lobby, keyboard selection, invite paste, invalid characters, kick menu, rapid navigation and resizing at five render scales. |
| Editor | Source timing across cuts and deletions, audio splits, per-segment mute, peak levels in a stereo waveform, zoom and undo. |
| Sharing | Three and eight local peers exchange synthetic files. Check approval, receiver counts, exact contents, overlapping saves, missing receipts, pause and roster changes. |
| Storage | Missing and corrupted files, atomic replacement and exclusion of OBS passwords from saved settings. |

### Additional local tests

On an interactive Windows PC with FFmpeg and ffprobe on PATH, run `./tests/clip-editor.Tests.ps1`. The app uses Windows codecs. FFmpeg generates synthetic replays and independently decodes the exported files at 30 and 60 fps.

- **Video** tests remove a red scene and its tone, keep the scenes on either side and check the file sent after approval in a local lobby.
- **Audio** tests separate the track, zoom, split at the playhead and at the cursor, and check the individual speaker buttons. They check that the muted interval is silent, surrounding audio is audible and the video stays intact. A full-track mute must leave no audio stream.
- **Trimming** tests drag both handles, undo the drag, restore trimmed material and check that extending stops at the original bounds. The exported video and audio are checked independently.

To preview the desktop banner and test Windows capture exclusion, run `cargo test --release --locked --bin clipsync native_banner -- --ignored`.

The eight-process test starts seven additional local test clients. The large transfer test writes roughly 1.5 GiB across three temporary directories. The conflict test briefly registers Ctrl+Alt+Shift+F24. The crash test force-closes its own test child and waits for the connection timeout. None of these commands publishes an invite. Running **all** ignored tests would also run a public discovery test.

```powershell
cargo test --release --locked --bin clipsync eight_processes_agree -- --ignored --nocapture
cargo test --release --locked --bin clipsync maximum_size_forwarding -- --ignored --nocapture
cargo test --release --locked --bin clipsync hotkey_conflict_and_release -- --ignored
cargo test --release --locked --test availability force_closed_host_times_out -- --ignored --nocapture
```

### Checks that need a real game

1. Enable replay in your recorder and save a clip with its own shortcut. Check the file plays.
2. Run **Test clip** with the game in focus. Verify the recording folder again.
3. Join a trusted player on another network. Ask them to trigger a group clip, then compare the two files.
4. Pause, repeat the request and verify that no new local clip appears. Leave the lobby and repeat.
5. Click **×** during a lobby. Reopen ClipSync from the tray and verify the lobby remains active. Right-click the icon and check **Show menu** and **Exit**.
6. Check full-screen capture, sleep and resume, and hotkey conflicts with the overlays you actually use.

With Discord open and Clips disabled, check for amber **App running**, even after sending a shortcut. In OBS, toggle Replay Buffer and check for **Ready** and **Clipping disabled**. Disconnect the WebSocket server and check that green clears. The recorder controls file creation, clip length and game compatibility.

[Back to ClipSync](../README.md) · [Gameplay asset credits](../THIRD_PARTY_NOTICES.md#replay-preview)
