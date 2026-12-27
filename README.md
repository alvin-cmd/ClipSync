<h1 align="center">
  <img src="assets/mark.svg" width="40" height="40" align="top" alt=""> ClipSync
</h1>

<p align="center">
  <strong>Save the same play from every player’s point of view.</strong><br>
  One hotkey for up to eight Windows players. Use your own recorder and choose which clips to share.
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
    <img src="docs/recorder-picker.png" width="960" alt="ClipSync showing NVIDIA ShadowPlay and Discord Clips running, with Discord selected. Three synchronized flight timelines show the same moment.">
  </picture></a>
</p>

> <img src="docs/labels/tip.svg" height="22" alt="Tip">
>
> **Try it with a friend.** You’re using ShadowPlay and they’re using Medal. After a close round, hit **F9** once. Each recorder gets a request to save the last few seconds. Open **Clips** to review and share your angle.

## Get started

Each player needs [ClipSync on Windows](#build-for-windows) and a recorder with instant replay enabled. Open `clipsync.exe` on each PC.

1. **Choose your recorder.** ClipSync checks running apps and common install folders. You can also pick one manually.
2. **Check your shortcuts.** Match the save shortcut to your recorder. Pick a different key for **Clip for everyone**. Choose **Test clip**, switch to your game within four seconds, then check your recording folder.
3. **Choose how to share.** [Manual](docs/screens/sharing-setup.png) is selected by default. To send new clips automatically, select **Automatic** and choose your recorder’s output folder. You can change this later in [Settings](docs/screens/settings.png).
4. **Start a lobby.** Enter your nickname, select **Create lobby** and click the code to copy it. Send it privately. Friends can paste a six-character code or a full invite and press **Enter**.
5. **Save a play.** Anyone can press **F9** or their chosen group shortcut. In **Clips**, preview your recording and select **Send to all** or **Keep local**.

Open [**Settings**](docs/screens/config.png) with the gear beside Minimize or press `Ctrl+,`. Select a shortcut to edit it. You can save changes without leaving your lobby.

Click **×** to keep ClipSync running in the system tray. Click the tray icon to reopen it, or right-click for **Show menu** and **Exit**. Select **Don’t show again** to turn off the tray reminder.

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
| Other recorders | Choose **Other recorder** for apps that accept a global keyboard shortcut. Type a shortcut such as `Ctrl+F8` into the editor. |

**App running** means ClipSync found the process. Use **Test clip** in recorder setup and check for a new file. A successful shortcut alone can’t confirm that clipping is enabled. Some games ignore simulated input, and more than one app may listen for the same shortcut.

Only OBS can currently report **Ready** (Replay Buffer active) or **Clipping disabled** (buffer stopped). A lost connection returns the indicator to **App running**. **Installed** means the recorder is closed. **Not detected** means the scan found no installation or process.

## Lobbies

> <img src="docs/labels/important.svg" height="22" alt="Important">
>
> **Keep invites private.** Every lobby member can trigger your local save action. Lock the lobby after everyone joins. Use **Pause** to skip requests on this PC and suspend clip sharing.

The host accepts one request every three seconds, including when two players hit their keys together. Each player’s recorder saves its own replay buffer. Network latency affects the timing, and buffer lengths can differ. The shortcut synchronizes the request. Each video keeps its original timing and audio.

The crown marks the host. A green dot beside a name means the player is connected. Hover over a [recorder logo](docs/screens/hover.png) on the right to see the status reported by that player’s PC. **Ready** means their OBS replay buffer is active. It cannot guarantee that a particular save succeeded.

- **Invite** a friend by clicking the orange code. **Copy full invite** also works when short-code lookup is unavailable.
- **Lock lobby** blocks new joins. **Unlock lobby** lets friends join or reconnect.
- To **kick a guest**, open their three-dot menu and check the name on the [kick button](docs/screens/remove.png) before selecting it. This closes their connection and rejects further requests from it. A new identity can still join an unlocked lobby with the invite.
- **Leave lobby** disconnects a guest. **End lobby** disconnects everyone. The next lobby gets a new invite.

### Clip sharing

**Manual** keeps clips on your PC until you choose **Send to all**. In the lobby, open **Clips** or click the **Sharing** row. Pick a file with **Choose clip** or choose a dedicated recorder output folder. ClipSync looks for one new, finished file there for up to 12 seconds after a successful save request. It skips nested folders and ambiguous matches. For in-app libraries, export the clip first.

- **Preview** opens the selected local clip in your player. **Keep local** removes it from the review queue and leaves the original alone.
- Choose **Switch to automatic…** to review the recipients. Select **Enable for this lobby** to send matching new videos and their audio to everyone listed. ClipSync cannot prove which app created the file. Use a folder reserved for game clips.
- **Switch to manual** stops automatic sends. Changing the player list or folder, pausing, or leaving also turns them off. The preference in Settings stays saved.
- **Open inbox** shows received files in `%LOCALAPPDATA%\ClipSync\Inbox`. They never open automatically. Supported formats are MP4, MOV, WebM and MKV up to 512 MiB each. Incoming transfers share a 2 GiB lobby budget and a 4 GiB inbox budget, with at least 8 MiB charged per file.

[![Reviewing a clip and its recipients](docs/screens/review.png)](docs/verification.md#clip-sharing)

### Connections and privacy

ClipSync uses [Shortroom](vendor/README.md) and [iroh](https://docs.rs/iroh/1.7.0/iroh/) for lobby discovery, encrypted connections and control messages. Guests connect to the host. A direct connection can reveal each side’s public IP. Lobby members see names, peer IDs, selected recorders and their reported status. Only join people you trust.

The host receives an approved file and forwards copies to the other players. ClipSync checks for a direct path before sending each chunk. If only a relay is available, lobby requests may still work while video delivery fails. A path change can reroute data already in flight. Check the delivery count before retrying. Everyone needs the same lobby protocol version.

ClipSync saves your nickname, recorder, shortcuts, sharing preference, optional folder and OBS port in `%LOCALAPPDATA%\ClipSync\settings.json`. Your shortcuts, folder path and OBS password stay on your PC. The password stays in memory for the session.

## Build for Windows

Use stable Rust 1.94 or later on Windows x64 with the Visual C++ build tools and Windows SDK. Run these commands from the repository root.

```powershell
cargo build --release --locked
.\target\release\clipsync.exe
```

The executable is portable. To update it, quit from the tray and replace the executable with a new build. To uninstall, delete the executable. Check your inbox before removing the ClipSync data folder. Your original recordings stay in your recorder’s folder.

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
