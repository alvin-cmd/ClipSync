ClipSync uses [Shortroom 0.1.2](https://github.com/peakoshi/shortroom/tree/163efa3e155859a7ec39873e8721d6930fd8ee46) under its [MIT license](shortroom/LICENSE-MIT).

The published crate exposes a control stream and small datagrams. The local change in `src/room.rs` exposes the already authenticated connection for an admitted player and allows eight additional bidirectional streams. This keeps file transfers off the room control stream and avoids opening a second listener. Everything else is the upstream source distribution with its original Cargo manifest.
