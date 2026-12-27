# Screens and verification

[Back to ClipSync](../README.md) · [Recorder setup](../README.md#recorders) · [Lobby behavior](../README.md#lobbies)

These are Windows release-mode renders. The capture build starts each screen with sample names, invite codes and lobby membership. The numbers in the images are examples. No active invites, passwords or player recordings appear here.

## Recorder setup

[![Choose a recorder](recorder-picker.png)](recorder-picker.png)

[Compact window](screens/compact.png) · [No recorders detected](screens/no-recorders.png) · [Shortcut settings](screens/shortcuts.png) · [OBS setup](screens/obs.png)

[Sharing setup](screens/sharing-setup.png) · [Automatic sharing setup](screens/automatic.png) · [Settings](screens/settings.png)

## Settings

Open the gear or press `Ctrl+,` to edit your shortcuts. You can keep a lobby open while you make changes. If you have unsaved edits, the back arrow lets you keep editing or discard them.

[Settings in a lobby](screens/config.png) · [Discard changes](screens/discard.png) · [Conflicting shortcuts](screens/badkey.png) · [Conflict in a short window](screens/shortConflict.png)

## Create or join

[![The lobby code entry, with six filled segments](screens/play-together.png)](screens/play-together.png)

[Create a lobby](screens/create.png) · [Invalid invite](screens/invalid.png) · [Connecting](screens/loading.png)

## In a lobby

[![Four players in a lobby with host controls](screens/lobby.png)](screens/lobby.png)

| Players | Host | Guest |
| --- | --- | --- |
| 1 | [Waiting for friends](screens/waiting.png) | — |
| 2 | [Host view](screens/two.png) | [Guest view](screens/two-guest.png) |
| 4 | [Host view](screens/lobby.png) | [Guest view](screens/guest.png) |
| 8 | [Full lobby](screens/eight.png) | [Locked lobby](screens/eight-guest.png) |

[Copied code](screens/copied.png) · [Kick menu](screens/remove.png) · [Paused](screens/paused.png) · [Long names](screens/long-names.png) · [Narrow window](screens/narrow-lobby.png)

[Recorder status](screens/hover.png) · [OBS replay status](screens/remote.png) · [Multilingual names](screens/duplicated.png) · [Long name in the kick menu](screens/removeLong.png)

## Clip sharing

[![Review before sending](screens/review.png)](screens/review.png)

[Choose a clip or folder](screens/clips.png) · [Automatic sharing confirmation](screens/auto-share.png) · [Narrow window](screens/narrow-review.png)

[Sending a clip](screens/firstclip.png) · [Sending with more clips pending](screens/sending.png)

## What the tests cover

Run `cargo test --release --locked` on Windows. The default suite disables recorder output, real shortcut registration and public invite publishing.

| Area | Coverage |
| --- | --- |
| Recorder discovery | Windows process enumeration and fixtures for installed, running, closed and restarted apps. Failed scans preserve the previous result. |
| Save requests | Shortcut conflicts, partial key delivery, canceled requests and a local OBS protocol simulator. The simulator exercises disabled replay, rejected saves, bad replies and timeouts. |
| Lobbies | Real local peer traffic with in-memory discovery. Tests cover up to eight players, simultaneous requests, recorder status, pause, locking, kicking with a pending request, reused slots, reconnects and host shutdown. |
| UI | First-run sharing, unsaved edits, saving and canceling settings during a lobby, keyboard selection, invite paste, invalid characters, kick menu, rapid navigation and resizing at five render scales. |
| Sharing | Three loopback peers exchange synthetic files. Check approval, receiver counts, exact contents, folder matching, overlapping saves and cancellation when the roster changes. |
| Storage | Missing and corrupted files, atomic replacement and exclusion of OBS passwords from saved settings. |

## Checks that need a real game

1. Enable replay in your recorder and save a clip with its own shortcut. Check the file plays.
2. Run **Test clip** with the game in focus. Verify the recording folder again.
3. Join a trusted player on another network. Ask them to trigger a group clip, then compare the two files.
4. Pause, repeat the request and verify that no new local clip appears. Leave the lobby and repeat.
5. Click **×** during a lobby. Reopen ClipSync from the tray and verify the lobby remains active. Right-click the icon and check **Show menu** and **Exit**.
6. Check full-screen capture, sleep and resume, and hotkey conflicts with the overlays you actually use.

With Discord open and Clips disabled, check for amber **App running**, even after sending a shortcut. In OBS, toggle Replay Buffer and check for **Ready** and **Clipping disabled**. Disconnect the WebSocket server and check that green clears. The recorder controls file creation, clip length and game compatibility.

[Gameplay asset credits](../THIRD_PARTY_NOTICES.md#replay-preview)
