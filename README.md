# ClipSync

**Save a game moment from every player’s point of view with one shortcut.**

You overtake a friend on the last corner. Hit **F9** and your replay app saves the pass from your seat. Your friend’s app saves it from theirs. Each player keeps their own recording.

![The ClipSync recorder picker showing NVIDIA and Discord running side by side](docs/recorder-picker.png)

## First game

1. **Start your recorder.** Each player runs ClipSync on Windows and enables instant replay in their usual app. Players can use different recorders.
2. **Choose the app that saves your clips.** ClipSync checks process names and common install folders. With several matches, you choose one. You can also pick an app manually.
3. **Check both shortcuts.** Match *Save clip* to your recorder. Pick a different key for *Clip for everyone*. Click **Test clip**, switch to the game within four seconds, then check your recording folder. The test only runs on your PC.
4. **Create or join a lobby.** Pick a nickname and share the six-character code privately. If the code fails, use **Copy full invite**. Once everyone is in, the host can lock the lobby.
5. **Press F9** or your chosen group shortcut. Any player can request a save. Use **Pause** to ignore requests, or the tray menu to leave. Closing the host ends the lobby.

> [!IMPORTANT]
> Only join people you trust. A lobby member can trigger your configured save action. ClipSync sends no video, audio, files, passwords or key combinations to the other players.

## Recorders

| App | How to set it up |
| --- | --- |
| [NVIDIA ShadowPlay](https://www.nvidia.com/en-eu/geforce/news/nvidia-app-download-and-features/) | Enable Instant Replay. Check the **save** shortcut in the overlay. ClipSync suggests `Alt+Shift+F10`. Some setups use `Alt+F10`. |
| [Discord Clips](https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ) | Enable manual clips in the Windows app if available on your account. Match the manual clip key, typically `Alt+C`. |
| [Medal](https://medal.tv/learn/how-to-clip-on-pc) | Use Clips mode and check the capture key, typically `F8`. Full Session mode adds a bookmark. |
| [OBS Studio](https://obsproject.com/kb/remote-control-guide) | Start Replay Buffer. Enable the local WebSocket server under **Tools**. Use OBS 30.2 or newer with obs-websocket 5.5 or a later 5.x release. Confirm the port and enter the password each session. |
| SteelSeries GG | Enable Moments, then enter its capture shortcut. |
| Other recorders | Choose **Custom** for apps that accept a global keyboard shortcut. Type the shortcut into the editor, e.g. `Ctrl+F8`. |

A running process doesn’t guarantee that replay is enabled. Windows sends shortcuts to the active desktop, so other programs using the same combination may respond. Some games and overlays ignore synthetic input. With hotkeys, ClipSync can report that it sent a shortcut. Only the recorder can confirm the file exists.

## What syncs

A lobby holds up to eight people. The host relays one save request per three seconds to avoid duplicate clips. Each client triggers its own configured shortcut or asks the local OBS WebSocket server to save its replay buffer. Network delay and each recorder’s buffer length affect the result. ClipSync does not align video frames or upload clips.

[Shortroom](https://github.com/peakoshi/shortroom) and iroh handle connections, public invite discovery and relays. Peers exchange nicknames, connection details, lobby state and save requests. Treat an invite like a key. The host can lock the lobby or remove a player.

Your nickname, recorder, shortcuts and OBS port are saved in `%LOCALAPPDATA%\ClipSync\settings.json`. The OBS password stays in memory. ClipSync registers the group shortcut only while connected.

## Development

Use a current stable Rust toolchain on Windows with the C++ build tools and Windows SDK.

```powershell
cargo build --release --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Open `target\release\clipsync.exe`. The default tests use local peers and a simulated OBS server. They never send a real save shortcut. The separate `public_invite_round_trip` test publishes a temporary invite and requires internet access.

[Third-party assets and notices](THIRD_PARTY_NOTICES.md)
