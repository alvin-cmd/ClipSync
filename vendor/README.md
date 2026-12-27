ClipSync uses [Shortroom 0.1.2](https://github.com/peakoshi/shortroom/tree/163efa3e155859a7ec39873e8721d6930fd8ee46) under its [MIT license](shortroom/LICENSE-MIT).

The local changes in `src/room.rs` expose the authenticated connection for an admitted player and allow eight additional bidirectional streams. This keeps file transfers off the room control stream and avoids opening a second listener. The host can also use `kick_peer` to check the selected player's identity and remove them under one lock, even if a slot has since changed hands.
