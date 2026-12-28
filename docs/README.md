# ClipSync player guide

[ClipSync](../README.md) · [Install](../README.md#install-on-windows) · [Recorders](#recorders) · [Lobbies](#lobbies) · [My clips](#my-clips) · [Editing](#cut-a-clip) · [Sharing](#sharing) · [Privacy](#privacy) · [Help](#troubleshooting)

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

Windows can also deliver the recorder shortcut to the foreground app. Avoid bindings used by your game or editor. Pause ClipSync before switching to sensitive windows. Held keys, changing focus or running the game with different privileges can prevent a save. Choose a group shortcut other than F12, which Windows reserves for debugging.

**Installed** means the app is closed. **Not detected** means ClipSync found neither the app nor a running process. If the OBS connection drops, the status returns to **App running** while OBS stays open.

## Lobbies

[![A four-player lobby with the host’s controls](screens/lobby.png)](screens/lobby.png)

**Hosting.** Enter your nickname, choose **Create lobby** and click the orange code to copy it. Send it privately. Once everyone joins, **Lock lobby** blocks new admissions and reconnects through both the short code and full invite. Existing players stay connected.

**Joining.** Paste the six-character code or full invite into the [code boxes](screens/play-together.png) and press <kbd>Enter</kbd>. Everyone needs a compatible lobby version.

**Playing.** Anyone can press <kbd>F9</kbd> or their own group shortcut. The host accepts one request every three seconds, including simultaneous presses. Each eligible PC attempts one local save. Network latency, busy recorders, permissions and replay settings affect timing and success. If a reply times out, check your recorder before retrying. An in-flight request may still arrive.

- The crown marks the host. A green dot means the player is connected. Hover over a [recorder logo](screens/hover.png) for that player’s reported status.
- **Pause** skips local clip requests and stops transfers. A paused host still coordinates the other players. After resuming, approve automatic sharing again if you want it.
- **Kick and lock** is in the host’s three-dot menu beside a guest. Check the name on the [kick button](screens/remove.png). This removes the selected guest, bans that peer identity for the lobby and locks both invite formats. ClipSync uses temporary identities. **Unlock lobby** allows anyone with the invite and a fresh identity to join, including a removed player. End the lobby to replace a leaked invite.
- **Leave lobby** disconnects a guest. **End lobby** disconnects everyone. Each new lobby gets a fresh invite.
- **Connection lost** can take about 30 seconds to appear after a crash. Sleep or resume ends the local session. Rejoin manually if the host is still there. If the host left or went to sleep, create a new lobby.

## My clips

<p>
  <a href="screens/library.png"><img src="screens/library.png" width="49%" alt="Search recordings, received clips and edited copies in My clips"></a>
  <a href="screens/editor.png"><img src="screens/editor.png" width="49%" alt="ClipSync scissors tool and a selected segment outlined in orange"></a>
</p>

The development build adds **My clips** to the left sidebar. After setup you can browse recordings, received clips and edits without joining a lobby. Choose **Add folder** to include a local folder and its game subfolders, or **Add clip** for one video. The recorder folder in Settings also appears here. Library links never enable automatic sharing. Open **…** to unlink a file or folder without deleting it.

**My clips** shows a video thumbnail, duration and name for each local clip. Hover over the thumbnail for the file path and size. Click a thumbnail to open the player or the pencil to edit. For incoming clips, select **Load thumbnail** or open the clip yourself. Only open videos from people you trust. Playback depends on your installed Windows codecs.

Drag the timeline to scrub, press **Space** to play or pause and use the left or right arrow to step by 0.1 seconds. **Ctrl + scroll** zooms around the cursor. Drag the bar below the tracks to pan. Click the zoom value to [fit the whole replay](screens/audio-editor.png).

### Cut a clip

1. **Split at the playhead.** Click the track you want to edit. Drag the ruler to place the orange line, then press **S**.
2. **Split where you click.** Choose the **scissors** or press **C**. Click once at the start of a section and again at the end. ClipSync switches back to the pointer and selects the middle segment. Press **V** to switch back after just one cut.
3. **Trim either edge.** Select a segment with the pointer and drag its left or right handle. Drag back out to recover trimmed material up to the original clip or split boundary. **Esc** cancels a drag. Each drag counts as one undo step.
4. **Delete footage.** Select a video segment and press **Delete**, click the trash icon or [right-click and choose Delete](screens/editor-menu.png). The gap closes on both tracks. **Ctrl+Z** undoes a change and **Ctrl+Y** redoes it.

The ruler leaves space for trimmed footage so you can extend the segment again. Playback and the saved copy skip those gaps. Trimming audio alone leaves silence and keeps the video in sync.

Splits keep all your footage. Trimming or deleting video skips an extra 0.15 seconds at each new edge in playback and export to help keep adjacent frames private.

### Mute part of a replay

<a href="screens/audio-editor.png"><picture>
  <source media="(max-width: 600px)" srcset="screens/audio-compact.png">
  <img src="screens/audio-editor.png" width="960" alt="The waveform shows two audible sections in teal and a muted section in gray">
</picture></a>

1. Right-click the filmstrip and choose **Separate audio**. The waveform shows the first embedded audio stream. Game and microphone sounds recorded together stay together.
2. [Zoom in](screens/audio-zoom.png) and use the scissors on the waveform to cut around the sound. Select the piece and press **M** or right-click and choose **Mute**. Muted pieces turn gray. Press **M** again to restore sound.
3. Each speaker inside the waveform toggles its own segment. The **speaker to the left** and **M** toggle the selected audio segment, or the whole track when no audio segment is selected. Right-click an audio segment and choose **Mute track** to silence everything. The speaker beside playback only affects the preview.

Muting keeps the picture and timing intact. ClipSync adds up to 60 milliseconds of silence on either side of a muted section to account for audio encoding.

### Save and review

Choose **Save copy** to make an MP4 in **My clips → Edits** at up to 1920 × 1080. The original stays on your PC. Play the new copy and check the picture and sound around each cut. If you edited a clip waiting for manual approval, the new copy takes its place in the queue. Copies over 512 MiB stay local and the original leaves the queue. Choose **Send to all** only when you’re ready.

### Clip banner

Open **Settings → Clip banner** to try a corner, adjust the space from the edge or switch alerts off. Select **Done**, then **Save settings**. The banner starts below the top-left corner to leave space for other recorders. ClipSync asks Windows to [exclude the banner from capture](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity). Some recording paths may still capture it, and exclusive fullscreen games may hide it. Check a test recording with your usual game and recorder.

**Clip saved** means OBS reported a save or ClipSync found a new finished file. **Clip requested** means ClipSync could only confirm the request. Configure your recorder’s output folder in Settings to help match new recordings.

## Sharing

[![Review a local replay and see the recipients before sending](screens/review.png)](screens/review.png)

### Review each clip

**Manual** is the default. Open **Review** in your lobby (**Clips** in the portable alpha.5 release) or select the **Sharing** row. Use **Choose clip** to pick a video, or **Choose folder** to watch the recorder’s output folder. Export clips from in-app libraries first.

In the development build, **Review clip** opens the in-app player. Use **Edit** to [cut a clip](#cut-a-clip) first. Check the recipients, then select **Send to all** or **Keep local**. You can also use **Queue for review** from your library during a lobby. Choosing a file manually takes priority over an unfinished folder lookup. The queue holds up to eight clips, including an active transfer. Larger files can be trimmed in **My clips** before adding them to the queue.

### Share automatically

**Automatic sharing requires OBS and sends full recordings without preview.** Leave sharing on Manual if you want to make cuts before anyone receives a replay. The preference in Settings only controls whether you’re prompted for approval.

1. Select **Switch to automatic…** and choose a folder reserved for game clips.
2. [Check the recipients](screens/auto-share.png) and select **Enable for this lobby**. Matching new clips include their audio.
3. Select **Switch to manual** to stop. Selecting **Manual** in Settings and saving also revokes active approval. A player joining or leaving, pausing, leaving the lobby or changing the recorder, OBS endpoint or folder turns automatic sharing off.

After a save request, ClipSync looks for one new, finished video in the selected folder for up to 12 seconds. It skips nested folders and ambiguous matches. Automatic sends also require an acknowledged OBS save and a matching OBS file notification. OBS notifications lack a request ID. Use a dedicated folder and avoid concurrent saves from other tools.

### Receive clips

**Open inbox** shows received files. The portable version uses `%LOCALAPPDATA%\ClipSync\Inbox`. The Store version uses `%LOCALAPPDATA%\Packages\<package-family>\LocalState\ClipSync\Inbox`. Files never open automatically. Supported formats are MP4, MOV, WebM and MKV up to 512 MiB each. Incoming transfers share a 2 GiB lobby budget and a 4 GiB inbox budget. Each file counts for at least 8 MiB.

## Privacy

**Only join people you trust.** Every lobby member can trigger a local save. Guests connect to the host, and a direct connection can reveal each side’s public IP. Members see names, peer IDs, recorder choices and reported statuses. Review the disclosure before creating or joining a lobby. See the [privacy policy](../PRIVACY.md) for the full details and support options.

Creating or joining a lobby uses [iroh’s public lookup and relay services](https://docs.rs/iroh/1.7.0/iroh/). Hosting publishes a temporary lookup record for the short invite. Connections to these services expose network metadata such as your IP address. Keep invites private and end the lobby when you finish playing.

The host receives an approved clip and forwards it to the other players. ClipSync uses [Shortroom](../vendor/README.md) and [iroh](https://docs.rs/iroh/1.7.0/iroh/) for lobby discovery, encrypted connections and control messages. It checks for a direct path before sending each chunk. A path change can reroute data already in flight.

Trust the host with your videos and delivery counts. Upload progress counts locally queued bytes. Delivery counts reflect receipts. Pausing, leaving or changing the roster can stop a transfer, but copies already delivered cannot be recalled. Files never open automatically. Only play files from people you trust.

ClipSync stores your nickname, recorder, shortcuts, sharing preference, optional folder and OBS port in `settings.json` in the same ClipSync folder as the inbox. Your shortcuts and folder path stay on your PC. The OBS password stays in memory for the session. A video can contain identifying metadata, and Windows clipboard history may retain an invite.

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

Click **×** to keep ClipSync running in the tray. Click the tray icon to reopen it, or right-click for **Show menu** and **Exit**. Choose **Don’t show again** to hide the tray reminder. Run one copy per Windows profile and session.

## Updates and removal

The Microsoft Store manages updates and removal for the Store version. Move any received clips you want to keep out of the inbox before uninstalling. Windows can remove the package's local data during uninstall.

For the unsigned portable version, exit from the tray and replace the executable with a newer build to update. To uninstall it, delete the extracted app folder after moving out any files you want to keep. Check your inbox before removing `%LOCALAPPDATA%\ClipSync`. Your recorder keeps the original files in its own folder.

The Store and portable versions use separate profiles. Copy any clips you want to keep to a folder outside the package before switching versions. Run one version at a time. Windows may retain the portable version's notification registration under `HKCU\Software\Classes\AppUserModelId\ClipSync.Desktop`.

[Back to ClipSync](../README.md) · [Screenshots and checks](verification.md) · [Privacy policy](../PRIVACY.md) · [Support](mailto:clipsync.support@gmail.com)
