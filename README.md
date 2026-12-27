<p align="center">
  <strong>Press <kbd>F9</kbd> to request a replay on every player’s PC.</strong><br>
  ClipSync connects up to eight Windows players. You choose which clips to share.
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
  <picture>
    <source media="(max-width: 600px)" srcset="docs/cover-mobile.png">
    <img src="docs/cover.png" width="960" alt="ClipSync — One hotkey for every angle. Three views of the same flight share a single playhead.">
  </picture>
</p>

<p align="center">
  <a href="docs/verification.md">All screenshots</a> ·
  <a href="docs/README.md#troubleshooting">Help</a> ·
  <a href="docs/verification.md#run-the-checks">Checks</a> ·
  <a href="THIRD_PARTY_NOTICES.md">Credits</a>
</p>

## Install on Windows

<!-- store-install:start -->
The Microsoft Store is the planned primary download. The listing is not available yet. Use the unsigned portable download while the Store release is prepared.
<!-- store-install:end -->

### Portable GitHub download

1. **[Download ClipSync for Windows x64](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Windows-x64.zip)**.
2. Right-click `ClipSync-Windows-x64.zip`, select **Extract All…** and choose where to keep ClipSync.
3. Open the extracted folder and double-click `ClipSync.exe`. The app runs directly from that folder.

This [alpha release](https://github.com/alvin-cmd/ClipSync/releases/tag/v0.1.0-alpha.5) is unsigned. Windows may show **Unknown publisher**. [Verify the download](docs/verification.md#verify-the-download).

ClipSync requires Windows 10 version 2004 or later on x64. Each player also needs a supported replay recorder, such as OBS Studio, ShadowPlay, Discord Clips or Medal. Internet access is required for online lobbies.

## Save your first clip

Each player runs ClipSync with ShadowPlay, Discord Clips, Medal, OBS Studio, SteelSeries GG or [another recorder](docs/README.md#recorders).

1. **Test your recorder.** Enable instant replay, run **Test clip** in ClipSync and check for a new file.
2. **Create a lobby.** Share the code privately. Friends paste it into ClipSync and press <kbd>Enter</kbd>.
3. **Save a replay.** Press <kbd>F9</kbd>. In **Clips**, preview your recording and choose **Send to all** or **Keep local**.

> <img src="docs/labels/important.svg" height="22" alt="Important">
>
> **Sharing is manual by default.** Anyone in the lobby can request a save.\
> Direct connections may reveal your [public IP](PRIVACY.md). Review the [privacy policy](PRIVACY.md) before joining a lobby.

<p align="center">
  <a href="store/listing/images/01-lobby.png"><picture><source media="(max-width: 710px)" srcset="store/listing/images/01-lobby.png" width="460"><img src="store/listing/images/01-lobby.png" width="49%" alt="Four players in one lobby using Discord Clips, OBS, ShadowPlay and Medal"></picture></a>
  <a href="store/listing/images/02-sharing.png"><picture><source media="(max-width: 710px)" srcset="store/listing/images/02-sharing.png" width="460"><img src="store/listing/images/02-sharing.png" width="49%" alt="Review a clip before sending it to the other three players"></picture></a>
</p>

<p align="center">
  <a href="docs/verification.md#build-from-source">Build</a> ·
  <a href="docs/verification.md#verify-the-store-executable">Build verification</a> ·
  <a href="PRIVACY.md">Privacy</a> ·
  <a href="mailto:clipsync.support@gmail.com">Support</a> ·
  <a href="LICENSE">MIT license</a>
</p>
