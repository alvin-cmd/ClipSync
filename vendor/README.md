ClipSync uses [Shortroom 0.1.2](https://github.com/peakoshi/shortroom/tree/163efa3e155859a7ec39873e8721d6930fd8ee46) under its [MIT license](shortroom/LICENSE-MIT).

Local changes in [room.rs](shortroom/src/room.rs) expose admitted connections and allow eight additional bidirectional streams for files. ClipSync validates current recipients, drops stale requests after slot reuse, locks admissions atomically with a kick, and cancels pending joins and replies. Requests and save notices have local deadlines. Lock and membership updates remain ordered. A slow peer cannot keep a stale roster by dropping control updates.

[control.rs](shortroom/src/control.rs) records the first local byte of a frame and bounds incomplete reads. The room validates incoming rosters. These changes keep the Shortroom wire format intact. Run the separate library tests with `cargo test --release --manifest-path vendor/shortroom/Cargo.toml`.
