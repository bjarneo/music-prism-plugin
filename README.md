# Prism

Prism is a WebAssembly visualizer for Listening mode in Music.
A hanging crystal splits a beam of light into a fan of rays.
Each ray follows 1 part of the spectrum, from the bass at the bottom to the treble at the top.
Each beat sends a pulse of light along the beam, through the crystal and out along the rays.
The bass swings the crystal on its thread, and each track gets its own cut of the crystal and angle of the fan.

[![A hanging crystal splits a beam of light into a fan of rays](preview.png)](preview.mp4)

[Watch the 6-second preview](preview.mp4)

The plugin uses the colors of your Omarchy theme. The preview uses the Poimandres theme.

## Install

1. From the root of this repository, install the plugin.

   ```sh
   install -Dm644 prism.wasm ~/.config/music/visualizers/prism.wasm
   ```

2. In Music, open **Settings → Visualizer**.
3. In the **Plugins** row, select **Reload**.
4. Select **Prism**.

In a window smaller than 360 by 576 points, Music keeps its standard layout, and the cover hides the crystal.

## Build from source

The build needs Rust, the `wasm32-unknown-unknown` target, and the Music SDK at `../Music/plugins/sdk`.
The prebuilt plugin needs none of these tools.

```sh
cargo test --locked
cargo build --locked --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/prism.wasm prism.wasm
cargo run -q --manifest-path ../Music/Cargo.toml -p music-plugin --example check -- prism.wasm
```
