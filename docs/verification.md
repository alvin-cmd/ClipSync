# Screenshots and checks

[ClipSync](../README.md) · [Player guide](README.md) · [Lobbies](#in-a-lobby) · [Clip sharing](#clip-sharing) · [Development](#development)

These Windows captures use sample data. The invite codes, player names and clips are examples. Open any image at its original resolution. These images predate the final kick-and-lock wording and OBS-only automatic sharing rules. See the [engineering audit](engineering-audit.md) for what changed, test results and remaining release checks.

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

## Code signing policy

[@alvin-cmd](https://github.com/alvin-cmd) maintains the code, reviews contributions and approves releases. The [Windows build](../.github/workflows/windows.yml) compiles the locked dependencies and runs local tests on GitHub Actions. It attaches signed build records to the ZIP and executable.

This alpha has no Authenticode signature. Windows may show **Unknown publisher**. ClipSync is seeking free code signing from [SignPath.io](https://signpath.io/) with a certificate from the [SignPath Foundation](https://signpath.org/). SignPath has not signed this release.

Read the [privacy policy](README.md#privacy) before joining a lobby. For testing limits, see the [remaining release checks](engineering-audit.md#release-checks-still-required).

## Development

### Build from source

On Windows x64, install Rust 1.94 or newer, Visual C++ Build Tools and the Windows SDK. Run these commands in PowerShell from the repository root.

```powershell
cargo build --release --locked
.\target\release\clipsync.exe
```

For the portable ZIP, follow the [Windows installation instructions](../README.md#install-on-windows).

### Run the checks

From the same directory, run the following commands in PowerShell.

```powershell
cargo fmt --check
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
| Sharing | Three and eight local peers exchange synthetic files. Check approval, receiver counts, exact contents, overlapping saves, missing receipts, pause and roster changes. |
| Storage | Missing and corrupted files, atomic replacement and exclusion of OBS passwords from saved settings. |

### Additional local tests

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
