<p align="center">
  <strong>Press <kbd>F9</kbd> to request a replay on every player’s PC.</strong><br>
  ClipSync connects up to eight Windows players. You choose which clips to share.
</p>

<p align="center">
  <a href="#get-started"><picture><source media="(min-width: 424px) and (max-width: 580px)" srcset="docs/links/start.svg" width="184"><img src="docs/links/start.svg" alt="Get started"></picture></a>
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
  <a href="docs/verification.md#development">Checks</a> ·
  <a href="THIRD_PARTY_NOTICES.md">Credits</a> ·
  <a href="LICENSE">MIT license</a>
</p>

## Get started

**[Download the Windows x64 alpha](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Windows-x64.zip)** · [Release notes](https://github.com/alvin-cmd/ClipSync/releases/tag/v0.1.0-alpha.5) · [Code signing policy](docs/verification.md#code-signing-policy)

Extract the ZIP and open `ClipSync.exe`. This portable preview has no Windows publisher signature. [Verify the download](docs/verification.md#verify-the-download) or build it yourself.

<details>
<summary>Build from source</summary>

Build the Windows x64 alpha from the repository root. You’ll need Rust 1.94 or newer, Visual C++ Build Tools and the Windows SDK.

```powershell
cargo build --release --locked
.\target\release\clipsync.exe
```

</details>

Each player runs ClipSync with ShadowPlay, Discord Clips, Medal, OBS Studio, SteelSeries GG or [another recorder](docs/README.md#recorders).

1. **Enable instant replay.** Pick your recorder, run **Test clip** and check for a new file.
2. **Create a lobby.** Send the code privately. Friends paste it into ClipSync and press <kbd>Enter</kbd>.
3. **Save a play.** Anyone can press <kbd>F9</kbd>. In **Clips**, preview your replay and choose **Send to all** or **Keep local**.

> <img src="docs/labels/important.svg" height="22" alt="Important">
>
> **Sharing is manual by default.** Anyone in the lobby can request a save.\
> Direct connections may reveal your [public IP](docs/README.md#privacy).

## Lobby and clip sharing

<p align="center">
  <a href="docs/screens/lobby.png"><picture><source media="(max-width: 710px)" srcset="docs/screens/lobby.png" width="460"><img src="docs/screens/lobby.png" width="49%" alt="Four players in one lobby using Discord Clips, OBS, ShadowPlay and Medal"></picture></a>
  <a href="docs/screens/review.png"><picture><source media="(max-width: 710px)" srcset="docs/screens/review.png" width="460"><img src="docs/screens/review.png" width="49%" alt="Review a clip before sending it to the other three players"></picture></a>
</p>
