# Third-party assets

The recorder names and marks identify compatible apps. They belong to their respective owners. ClipSync is independent of those companies and projects.

- [NVIDIA](https://github.com/simple-icons/simple-icons/blob/develop/icons/nvidia.svg), [Discord](https://github.com/simple-icons/simple-icons/blob/develop/icons/discord.svg) and [SteelSeries](https://github.com/simple-icons/simple-icons/blob/develop/icons/steelseries.svg) marks come from [Simple Icons](https://github.com/simple-icons/simple-icons).
- The Medal mark comes from the [Medal brand kit](https://medal.tv/brand).
- The OBS Studio mark comes from [OBS Studio’s logo assets](https://github.com/obsproject/obs-studio/blob/master/frontend/cmake/linux/icons/obs-logo-scalable.svg).
- [Geist](https://github.com/vercel/geist-font) is copyright © 2023 Vercel, in collaboration with basement.studio. The [SIL Open Font License 1.1](assets/fonts/LICENSE.txt) covers the bundled font files.
- [Inter](https://github.com/rsms/inter/releases/tag/v4.1) is distributed under the [SIL Open Font License 1.1](assets/fonts/Inter-LICENSE.txt).
- The interface uses [Lucide](https://lucide.dev/license) symbols. The [license and credits](assets/icons/LICENSE) are included with the SVGs.

The ClipSync mark is defined in [mark.svg](assets/mark.svg).

## Replay preview

[Hangar](assets/timeline/hangar.png) contains gameplay captures from the [Godot Third Person Shooter demo](https://github.com/godotengine/tps-demo/tree/a82f15448e9b015440d3bbdf5e10801b260c4e9f). Original art © 2018 Juan Linietsky and Fernando Miguel Calabró, licensed under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). See the [original credits](https://github.com/godotengine/tps-demo/blob/a82f15448e9b015440d3bbdf5e10801b260c4e9f/LICENSE.md) for material sources.

ClipSync staged a local encounter, changed the lighting and cameras, and combined seven frames from each of three viewpoints into a single texture. A [smaller version](assets/timeline/hangar-compact.png) ships for displays at 100–125% scale. The application draws fades and a moving playhead over it. Only the still frames ship in the app.

The dependency versions for this build are listed in [Cargo.lock](Cargo.lock). Run `cargo tree --locked --edges normal --format '{p} {l}'` on Windows for their declared licenses.
