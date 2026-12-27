# Screens and verification

[Back to ClipSync](../README.md) · [Recorder setup](../README.md#recorders) · [Lobby behavior](../README.md#lobbies)

These are Windows release-mode renders. The capture build starts each screen with sample names, invite codes and lobby membership. The numbers in the images are examples. No active invites, passwords or player recordings appear here.

## Recorder setup

[![Choose a recorder](recorder-picker.png)](recorder-picker.png)

[Compact window](screens/compact.png) · [No recorders detected](screens/no-recorders.png) · [Shortcut settings](screens/shortcuts.png) · [OBS setup](screens/obs.png)

## Create or join

[![The lobby code entry, with six filled segments](screens/play-together.png)](screens/play-together.png)

[Create a lobby](screens/create.png) · [Invalid invite](screens/invalid.png) · [Connecting](screens/loading.png)

## In a lobby

[![Four players in a lobby with host controls](screens/lobby.png)](screens/lobby.png)

[Waiting for players](screens/waiting.png) · [Paused in a full lobby](screens/paused.png) · [Confirm removal](screens/remove.png)

## What the tests cover

Run `cargo test --release --locked` on Windows. The default suite disables recorder output, real shortcut registration and public invite publishing.

| Area | Coverage |
| --- | --- |
| Recorder discovery | Windows process enumeration and fixtures for installed, running, closed and restarted apps. Failed scans preserve the previous result. |
| Save requests | Shortcut conflicts, partial key delivery, canceled requests and a local OBS protocol simulator. The simulator exercises disabled replay, rejected saves, bad replies and timeouts. |
| Lobbies | Real local peer traffic with in-memory discovery. Tests cover three players, simultaneous requests, replay suppression, pause, lock, removal, leave, rejoin and host shutdown. |
| UI | Clicks, keyboard selection, invite paste, invalid characters, editing, rapid page changes and resizing at five render scales. |
| Storage | Missing and corrupted files, atomic replacement and exclusion of OBS passwords from saved settings. |

## Checks that need a real game

1. Enable replay in your recorder and save a clip with its own shortcut. Check the file plays.
2. Run **Test clip** with the game in focus. Verify the recording folder again.
3. Join a trusted player on another network. Ask them to trigger a group clip, then compare the two files.
4. Pause, repeat the request and verify that no new local clip appears. Leave the lobby and repeat.
5. Check full-screen capture, sleep and resume, and hotkey conflicts with the overlays you actually use.

With Discord open and Clips disabled, check for amber **App running**, even after sending a shortcut. In OBS, toggle Replay Buffer and check for **Ready** and **Clipping disabled**. Disconnect the WebSocket server and check that green clears. The recorder controls file creation, clip length and game compatibility.

[Gameplay asset credits](../THIRD_PARTY_NOTICES.md#replay-preview)
