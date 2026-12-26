# tiles-rs: PokéMap's PNG writer

RGBA pixels in, a PNG out. Map tiles have few colours (about 20 in a tile of Kanto), so pictures
with 256 colours or fewer are written as indexed PNGs, one byte a pixel (half a byte with 16 or
fewer), and zlib has a quarter of the data to squeeze. Measured on 48 animated tiles: about 40%
faster than Pillow and 3 to 4 times smaller. The pixels come back exactly.

One library, two uses, through the same C functions (`tiles_alloc`, `tiles_encode_png`,
`tiles_free`):

- **The server** loads the native library with ctypes (`backend/web/images.py`) when it's been
  built, or the file `POKEMAP_TILES_LIB` names. Without it, Pillow writes the pictures.
- **The static site** gets the WebAssembly build (`tools/build_site.py` builds and copies it to
  `wasm/tiles.wasm`); the Python worker calls it through JavaScript.

```sh
cargo test --release
cargo build --release                                  # target/release/libpokemap_tiles.so
cargo build --release --target wasm32-unknown-unknown  # rustup target add wasm32-unknown-unknown
```
