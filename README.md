<p align="center">
  <picture>
    <source media="(max-width: 600px)" srcset="docs/cover-mobile.png">
    <img src="docs/cover.png" width="960" alt="ClipSync — One hotkey for every angle. Three views of the same flight share a single playhead.">
  </picture>
</p>

<p align="center">
  <strong>Press <kbd>F9</kbd> to request a replay from the whole lobby.</strong><br>
  Up to eight Windows players can use different recorders. Everyone chooses what to share.
</p>

<p align="center">
  <!-- store-badge:start -->
  <img src="docs/links/store-pending.svg" alt="Microsoft Store listing pending">
  <!-- store-badge:end -->
  <a href="https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Windows-x64.zip" title="Download unsigned portable ZIP for Windows x64"><img src="docs/links/download.svg" alt="Download unsigned portable ZIP"></a>
  <a href="docs/README.md#recorders"><picture><source media="(min-width: 424px) and (max-width: 580px)" srcset="docs/links/recorders.svg" width="184"><img src="docs/links/recorders.svg" alt="Recorders"></picture></a>
  <a href="docs/README.md#lobbies"><picture><source media="(min-width: 424px) and (max-width: 580px)" srcset="docs/links/lobby.svg" width="184"><img src="docs/links/lobby.svg" alt="Lobbies"></picture></a>
  <a href="docs/README.md#sharing"><picture><source media="(min-width: 424px) and (max-width: 580px)" srcset="docs/links/sharing.svg" width="184"><img src="docs/links/sharing.svg" alt="Sharing"></picture></a>
</p>

<p align="center">
  <a href="#install-on-windows">Install</a> ·
  <a href="#edit-before-you-share">Timeline editor</a> ·
  <a href="#my-clips">My clips</a> ·
  <a href="docs/README.md">Player guide</a> ·
  <a href="docs/verification.md">Screenshots &amp; checks</a>
</p>

## Edit before you share

> **Development preview** · The timeline, My clips and [clip banner](docs/README.md#clip-banner) are available [from source](docs/verification.md#build-from-source). The portable alpha.5 release predates these features.

Mute a private conversation while the winning play keeps rolling. Open **Review clip → Edit**, right-click the filmstrip and choose **Separate audio**.

<p align="center">
  <a href="docs/screens/audio-editor.png"><picture>
    <source media="(max-width: 600px)" srcset="docs/screens/audio-compact.png">
    <img src="docs/screens/audio-editor.png" width="960" alt="ClipSync editor with the playhead inside a muted section of the waveform, from 2.50 to 4.20 seconds. The video above stays intact.">
  </picture></a>
  <br>
  <sub>The gray section is silent. The teal sections keep their sound.</sub>
</p>

- **Cut at the orange line.** Select a track and press <kbd>S</kbd>.
- **Cut where you click.** Click the scissors or press <kbd>C</kbd>, then click both ends of a section. Press <kbd>M</kbd> to mute the selected audio or <kbd>Delete</kbd> to remove selected footage.
- **Trim either end.** Select a segment and drag its edge handles. Hold <kbd>Ctrl</kbd> and scroll to zoom in.
- **Mute one piece** with the speaker on its waveform. Right-click and choose **Mute track** to silence everything.

**Save copy** keeps the original and opens the edited MP4 for review. Check it before you send it. [Editing guide →](docs/README.md#cut-a-clip)

## My clips

Open **My clips** in the sidebar, even outside a lobby. Browse recordings, received clips and edits by thumbnail. Add a folder, search for a game or open a clip directly in the player.

<p align="center">
  <a href="docs/screens/library.png"><picture><source media="(max-width: 710px)" srcset="docs/screens/library.png" width="460"><img src="docs/screens/library.png" width="49%" alt="My clips with six local replays, frame previews and duration badges"></picture></a>
  <a href="docs/screens/preview.png"><picture><source media="(max-width: 710px)" srcset="docs/screens/preview.png" width="460"><img src="docs/screens/preview.png" width="49%" alt="A replay open in the built-in player with Edit in the top right"></picture></a>
</p>

## Install on Windows

<!-- store-install:start -->
The Microsoft Store listing is pending. You can use the portable release while Microsoft reviews ClipSync.
<!-- store-install:end -->

1. **[Download ClipSync for Windows x64](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Windows-x64.zip)** and [verify the ZIP](docs/verification.md#verify-the-download).
2. Right-click the ZIP, select **Extract All…** and choose where to keep ClipSync.
3. Open the extracted folder and run **ClipSync.exe**. This [alpha release](https://github.com/alvin-cmd/ClipSync/releases/tag/v0.1.0-alpha.5) is unsigned, so Windows may show **Unknown publisher**.

You’ll need Windows 10 version 2004 or later on x64, internet access for online lobbies and a [replay recorder](docs/README.md#recorders) such as ShadowPlay, Discord Clips, Medal, OBS Studio or SteelSeries GG.

## Save your first clip

1. **Test your recorder.** Enable instant replay, run **Test clip** in ClipSync and check for a playable file.
2. **Create a lobby.** Share the code privately. Friends paste it into ClipSync and press <kbd>Enter</kbd>.
3. **Request a replay.** Press <kbd>F9</kbd>. Review your clip, then choose **Send to all** or **Keep local**.

<p align="center">
  <a href="store/listing/images/01-lobby.png"><picture><source media="(max-width: 710px)" srcset="store/listing/images/01-lobby.png" width="460"><img src="store/listing/images/01-lobby.png" width="49%" alt="Four players in one lobby using Discord Clips, OBS, ShadowPlay and Medal"></picture></a>
  <a href="store/listing/images/02-sharing.png"><picture><source media="(max-width: 710px)" srcset="store/listing/images/02-sharing.png" width="460"><img src="store/listing/images/02-sharing.png" width="49%" alt="Review a clip before sending it to the other three players"></picture></a>
</p>

**Sharing is manual by default.** Anyone in the lobby can request a save. [Automatic OBS sharing](docs/README.md#share-automatically) sends full recordings without review if you opt in. Direct connections may reveal your [public IP](PRIVACY.md).

---

<p align="center">
  <a href="docs/README.md#troubleshooting">Help</a> ·
  <a href="mailto:clipsync.support@gmail.com">Support</a> ·
  <a href="PRIVACY.md">Privacy</a> ·
  <a href="docs/verification.md#build-from-source">Build</a> ·
  <a href="docs/verification.md#verify-the-store-executable">Verify</a> ·
  <a href="THIRD_PARTY_NOTICES.md">Credits</a> ·
  <a href="LICENSE">MIT license</a>
</p>
