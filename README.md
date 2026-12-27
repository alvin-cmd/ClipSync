<h1 align="center">
  <img src="assets/mark.svg" width="40" height="40" align="top" alt=""> ClipSync
</h1>

<p align="center">
  <strong>Save the same play from every player’s point of view.</strong><br>
  One shared hotkey for up to eight Windows players. Everyone keeps their own recorder and their own clips.
</p>

<p align="center">
  <a href="#get-started"><img src="docs/links/start.svg" height="36" alt="Get started"></a>
  <a href="#recorders"><img src="docs/links/recorders.svg" height="36" alt="Recorders"></a>
  <a href="#lobbies"><img src="docs/links/lobby.svg" height="36" alt="Lobbies"></a>
  <a href="#build-for-windows"><img src="docs/links/build.svg" height="36" alt="Build for Windows"></a>
</p>

<p align="center">
  <a href="docs/recorder-picker.png"><picture>
    <source media="(max-width: 640px)" srcset="docs/screens/compact.png">
    <img src="docs/recorder-picker.png" width="960" alt="ClipSync showing NVIDIA ShadowPlay and Discord Clips running, with Discord selected. Three synchronized gameplay timelines show the same encounter.">
  </picture></a>
</p>

> <img src="docs/labels/tip.svg" height="22" alt="Tip">
>
> **Try it with a friend.** You’re using ShadowPlay and they’re using Medal. After a close round, hit **F9** once. Each recorder gets a request to save the last few seconds. You can compare both angles without anyone remembering to call out “clip that.”

## Get started

Each player needs [ClipSync on Windows](#build-for-windows) and a recorder with instant replay enabled. Open `clipsync.exe` on each PC.

1. **Choose your recorder.** ClipSync checks running apps and common install folders. You can also pick one manually.
2. **Check your shortcuts.** Match the save shortcut to your recorder. Pick a different key for **Clip for everyone**. Choose **Test clip**, switch to your game within four seconds, then check your recording folder.
3. **Start a lobby.** Enter your nickname, choose **Create lobby** and share the code privately. Friends can paste a six-character code or a full invite and press **Enter**.
4. **Play.** Anyone can press **F9** or their chosen group shortcut. Hide ClipSync in the system tray to keep the shortcut active in the background.

<p align="center">
  <a href="docs/screens/play-together.png"><img src="docs/screens/play-together.png" width="49%" alt="Entering a lobby code"></a>
  <a href="docs/screens/lobby.png"><img src="docs/screens/lobby.png" width="49%" alt="The host and three friends in a ClipSync lobby"></a>
</p>

## Recorders

| App | How to set it up |
| --- | --- |
| [NVIDIA ShadowPlay](https://www.nvidia.com/en-eu/geforce/news/nvidia-app-download-and-features/) | Enable Instant Replay. Check the **save** shortcut in the overlay. ClipSync suggests `Alt+Shift+F10`. Some setups use `Alt+F10`. |
| [Discord Clips](https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ) | Enable manual clips in the Windows app if available on your account. Match the manual clip key, typically `Alt+C`. |
| [Medal](https://medal.tv/learn/how-to-clip-on-pc) | Use Clips mode and check the capture key, typically `F8`. Full Session mode adds a bookmark. |
| [OBS Studio](https://obsproject.com/kb/remote-control-guide) | Start Replay Buffer. Enable the local WebSocket server under **Tools**. Use OBS 30.2 or newer with obs-websocket 5.5 or a later 5.x release. Confirm the port and enter the password each session. |
| SteelSeries GG | Enable Moments, then enter its capture shortcut. |
| Other recorders | Choose **Custom hotkey** for apps that accept a global keyboard shortcut. Type a shortcut such as `Ctrl+F8` into the editor. |

**App running** means ClipSync found the process. Use **Test clip** in recorder setup and check for a new file. A successful shortcut alone can’t confirm that clipping is enabled. Some games ignore simulated input, and more than one app may listen for the same shortcut.

Only OBS can currently report **Ready** (Replay Buffer active) or **Clipping disabled** (buffer stopped). A lost connection returns the indicator to **App running**. **Installed** means the recorder is closed. **Not detected** means the scan found no installation or process.

## Lobbies

> <img src="docs/labels/important.svg" height="22" alt="Important">
>
> **Keep invites private.** Every lobby member can trigger your local save action. Lock the lobby after everyone joins. Use **Pause** to stop sending and receiving clip requests, or leave from the tray.

The host accepts one request every three seconds, including when two players hit their keys together. Each player’s recorder saves its own replay buffer. Network latency affects the timing, and buffer lengths can differ. ClipSync doesn’t edit, align or transfer video.

If a short code fails, ask the host to **Copy full invite**. It skips short-code lookup. The host can remove a player or end the lobby. If the host closes ClipSync, everyone needs a new invite.

[Shortroom](https://github.com/peakoshi/shortroom) and iroh handle connections, discovery and relays. Peers exchange nicknames, connection details, lobby state and save requests. Recorder shortcuts and OBS passwords stay on your PC. ClipSync stores your nickname, recorder, shortcuts and OBS port in `%LOCALAPPDATA%\ClipSync\settings.json`. The OBS password stays in memory for the session.

## Build for Windows

Use stable Rust 1.94 or later on Windows x64 with the Visual C++ build tools and Windows SDK. Run these commands from the repository root.

```powershell
cargo build --release --locked
.\target\release\clipsync.exe
```

The executable is portable. To update it, quit from the tray and replace the executable with a new build. To uninstall, delete the executable and optionally remove its settings file. Your recordings stay in your recorder’s folder.

<details>
<summary>Run the checks</summary>

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
```

The default tests use local peers and a simulated OBS server. Keyboard output is disabled. The ignored `public_invite_round_trip` test publishes a temporary invite and requires internet access.

</details>

[Screen gallery and verification](docs/verification.md) · [Asset credits and licenses](THIRD_PARTY_NOTICES.md)
