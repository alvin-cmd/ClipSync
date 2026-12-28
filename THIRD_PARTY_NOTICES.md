# Third-party notices

The [MIT license](LICENSE) covers the original ClipSync code. Third-party assets and dependencies retain their respective licenses. [Shortroom](vendor/README.md) includes local changes and is used under its [MIT license](vendor/shortroom/LICENSE-MIT).

## Interface

The recorder names and marks identify compatible apps. They belong to their respective owners. ClipSync is independent of those companies and projects.

- [NVIDIA](https://github.com/simple-icons/simple-icons/blob/develop/icons/nvidia.svg), [Discord](https://github.com/simple-icons/simple-icons/blob/develop/icons/discord.svg) and [SteelSeries](https://github.com/simple-icons/simple-icons/blob/develop/icons/steelseries.svg) marks come from [Simple Icons](https://github.com/simple-icons/simple-icons).
- The Medal mark comes from the [Medal brand kit](https://medal.tv/brand).
- The OBS Studio mark comes from [OBS Studio’s logo assets](https://github.com/obsproject/obs-studio/blob/master/frontend/cmake/linux/icons/obs-logo-scalable.svg).
- [Geist](https://github.com/vercel/geist-font) is copyright © 2023 Vercel, in collaboration with basement.studio. The [SIL Open Font License 1.1](assets/fonts/LICENSE.txt) covers the bundled font files.
- [Inter](https://github.com/rsms/inter/releases/tag/v4.1) is distributed under the [SIL Open Font License 1.1](assets/fonts/Inter-LICENSE.txt).
- The interface uses [Lucide](https://lucide.dev/license) symbols. The [license and credits](assets/icons/LICENSE) are included with the SVGs.

The ClipSync mark is defined in [mark.svg](assets/mark.svg).

The [egui default fonts](https://crates.io/crates/epaint_default_fonts/0.32.3) include Hack, Noto Emoji, Ubuntu Light and Emoji Icon Font. For the first Windows alpha, see the [additional license notices](https://github.com/alvin-cmd/ClipSync/releases/download/v0.1.0-alpha.5/ClipSync-Additional-Notices.txt).

## Replay preview

[Formation](assets/timeline/formation.png) and its [compact version](assets/timeline/formation-compact.png) contain stills from an original flight sequence staged in Godot. Three cameras follow the same formation at seven points in time. The app renders the edge fades and playhead. The [README banner](docs/cover.png), [mobile banner](docs/cover-mobile.png) and [sample clips in the library and editor](docs/verification.md#library-and-editor) use frames from the same sequence.

- The aircraft uses the [FlightGear F-16 model and textures](https://github.com/NikolaiVChr/f16/tree/01fbeda944e8630af447296100650b1bec729a9d/Models) © 2023 Erik Hofman and [contributors](https://github.com/NikolaiVChr/f16/blob/01fbeda944e8630af447296100650b1bec729a9d/authors.txt), [GPL 2.0 or later](https://github.com/NikolaiVChr/f16/blob/01fbeda944e8630af447296100650b1bec729a9d/copyright.txt). The scene uses the airframe and engine nozzle with custom lighting and materials.
- [Qwantani Sunset](https://polyhaven.com/a/qwantani_sunset) by Greg Zaal and Jarod Guest, Poly Haven, CC0.
- Elevation data from the U.S. Geological Survey 3D Elevation Program via [Mapzen terrain tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md), with custom shading and vertical exaggeration.

The dependency versions for this build are listed in [Cargo.lock](Cargo.lock). Run `cargo tree --locked --edges normal --format '{p} {l}'` on Windows for their declared licenses.
