# ClipSync player guide

[ClipSync](../README.md) · [Recorders](#recorders) · [Lobbies](#lobbies) · [Sharing](#sharing) · [Privacy](#privacy) · [Help](#troubleshooting)

## Recorders

<a href="recorder-picker.png"><picture>
  <source media="(max-width: 640px)" srcset="screens/compact.png">
  <img src="recorder-picker.png" width="960" alt="Choose a recorder in ClipSync">
</picture></a>

Players can use different recorders in the same lobby. Enable replay in your app first. ClipSync checks running apps and common install folders. You can also select your recorder manually.

| Recorder | Setup |
| --- | --- |
| [ShadowPlay](https://www.nvidia.com/en-eu/geforce/news/nvidia-app-download-and-features/) | Enable Instant Replay. Open the NVIDIA overlay and copy the shortcut for **Save**. The toggle shortcut can turn replay off. |
| [Discord Clips](https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ) | Enable manual clips in Discord for Windows if available on your account. Check the shortcut, usually `Alt+C`. |
| [Medal](https://medal.tv/learn/how-to-clip-on-pc) | Use Clips mode and check the capture key, usually `F8`. Full Session mode adds a bookmark. |
| [OBS Studio](https://obsproject.com/kb/remote-control-guide) | Start Replay Buffer. Under **Tools → WebSocket Server Settings**, enable the server and authentication. Enter the port and password in [OBS setup](screens/obs.png). Use OBS 30.2 or newer with obs-websocket 5.5 or a later 5.x release. |
| SteelSeries GG | Enable Moments and enter its capture shortcut. |
| Other recorder | Enter the app’s global save shortcut, such as `Ctrl+F8`. ClipSync cannot detect custom apps. |

### Test a replay

1. Set **Save clip** to match your recorder’s shortcut. OBS uses its local WebSocket connection instead.
2. Pick a separate **Group clip** key. It defaults to <kbd>F9</kbd> and works while you’re in a lobby.
3. Choose **Test clip**, switch to your game within four seconds and check for a playable file.

> <img src="labels/tip.svg" height="22" alt="Tip">
>
> **App running** means ClipSync found the process. A successful keypress alone cannot confirm a recording. Only OBS reports **Ready** or **Clipping disabled** through its replay buffer.

Choose shortcuts that won’t trigger other actions in the foreground app. Pause ClipSync before switching to a sensitive window.

**Installed** means the app is closed. **Not detected** means ClipSync found neither the app nor a running process. If the OBS connection drops, the status returns to **App running** while OBS stays open.

## Lobbies

[![A four-player lobby with the host’s controls](screens/lobby.png)](screens/lobby.png)

**Hosting.** Enter your nickname, choose **Create lobby** and click the orange code to copy it. Send it privately. Once everyone joins, **Lock lobby** blocks new connections. Unlock it to let someone reconnect.

**Joining.** Paste the six-character code or full invite into the [code boxes](screens/play-together.png) and press <kbd>Enter</kbd>. Everyone needs a compatible lobby version.

**Playing.** Anyone can press <kbd>F9</kbd> or their own group shortcut. The host accepts one request every three seconds, including simultaneous presses. Each recorder keeps its own replay duration and audio. Network latency can shift the timing slightly.

- The crown marks the host. A green dot means the player is connected. Hover over a [recorder logo](screens/hover.png) for that player’s reported status.
- **Pause** skips requests on your PC and suspends transfers. Resume when you’re ready.
- Hosts can open a guest’s three-dot menu and check the name on the [kick button](screens/remove.png). Kicking closes that connection and rejects further requests from it. Someone with a new identity and the invite can join an unlocked lobby.
- **Leave lobby** disconnects a guest. **End lobby** disconnects everyone. Each new lobby gets a fresh invite.

## Sharing

[![Review a local replay and see the recipients before sending](screens/review.png)](screens/review.png)

### Review each clip

**Manual** is the default. Open **Clips** or select the **Sharing** row in your lobby. Use **Choose clip** to pick a video, or **Choose folder** to watch the recorder’s output folder. Export clips from in-app libraries first.

**Preview** opens the video in your usual player. **Send to all** sends it to the listed recipients. **Keep local** removes the item from the queue and leaves the original on your PC.

### Share automatically

1. Select **Switch to automatic…** and choose a folder reserved for game clips.
2. [Check the recipients](screens/auto-share.png) and select **Enable for this lobby**. Matching new clips include their audio.
3. Select **Switch to manual** to stop. ClipSync also stops sending automatically when you pause, leave, switch folders or the player list changes. Your saved preference stays in Settings.

After a save request, ClipSync looks for one finished video in the selected folder for up to 12 seconds. It skips nested folders and ambiguous matches. ClipSync cannot tell which app created a file, so keep unrelated recordings out of that folder.

### Receive clips

**Open inbox** shows received files in `%LOCALAPPDATA%\ClipSync\Inbox`. They never open automatically. Supported formats are MP4, MOV, WebM and MKV up to 512 MiB each. Incoming transfers share a 2 GiB lobby budget and a 4 GiB inbox budget. Each file counts for at least 8 MiB.

## Privacy

**Only join people you trust.** Every lobby member can trigger a local save. Guests connect to the host, and a direct connection can reveal each side’s public IP. Members see names, peer IDs, recorder choices and reported statuses.

The host receives an approved clip and forwards it to the other players. ClipSync uses [Shortroom](../vendor/README.md) and [iroh](https://docs.rs/iroh/1.7.0/iroh/) for lobby discovery, encrypted connections and control messages. It checks for a direct path before sending each chunk. A path change can reroute data already in flight.

ClipSync stores your nickname, recorder, shortcuts, sharing preference, optional folder and OBS port in `%LOCALAPPDATA%\ClipSync\settings.json`. Your shortcuts and folder path stay on your PC. The OBS password stays in memory for the session. A video can contain identifying metadata, and Windows clipboard history may retain an invite.

## Troubleshooting

<details>
<summary>The code won’t connect</summary>

Ask the host to unlock the lobby and send you the full invite using **Copy full invite**. Paste the entire invite into the code boxes. This skips short-code lookup. If the host ended the lobby, ask for a new invite.

</details>

<details>
<summary>The recorder is running but there’s no clip</summary>

Try the recorder’s own shortcut with the game in focus. If a clip appears, check **Save clip** and try **Test clip** again. Some games ignore simulated keys. Make sure another app hasn’t claimed the same shortcut.

</details>

<details>
<summary>The clip saved but the queue is empty</summary>

Check the output folder. Use a local folder outside the inbox. Avoid shortcuts and linked directories. If several files appeared together or the recording took longer than 12 seconds, select **Choose clip** and pick the finished video.

</details>

<details>
<summary>Requests work but a video didn’t arrive</summary>

Lobby requests can travel through a relay. Sending a video needs a direct connection. Check the delivery count and the recipients’ inboxes before retrying. A missing receipt can lead to duplicate copies.

</details>

## Settings and system tray

Open [Settings](screens/config.png) with the gear beside Minimize or press `Ctrl+,`. Click a shortcut to edit it. Save without leaving the lobby. The back arrow prompts you to keep editing or discard unsaved changes.

Click **×** to keep ClipSync running in the tray. Click the tray icon to reopen it, or right-click for **Show menu** and **Exit**. Choose **Don’t show again** to hide the tray reminder.

## Updates and removal

ClipSync is portable. Exit from the tray and replace `clipsync.exe` with a newer build to update. To uninstall, delete the executable. Check your inbox before removing `%LOCALAPPDATA%\ClipSync`. Your recorder keeps the original files in its own folder.

[Back to ClipSync](../README.md) · [Screenshots and checks](verification.md)
