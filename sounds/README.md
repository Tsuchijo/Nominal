# Recordings

The easy way to add one is `cargo run --release --locked -- --sounds`, which opens a page to drop files on.

By hand, name a file after a sound in [sounds.toml](../sounds.toml) and give it a number, such as `door_open.1.wav`. Files with other numbers are more takes of the same sound. WAV, AIFF, CAF, FLAC, MP3, M4A and OGG Vorbis work. `levels.toml` has the volumes set on the page.

What the page removes goes to `removed/`, which is not part of the game or of git. Delete it whenever you like.
