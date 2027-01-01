# Better Town Map: no ROMs are baked into the image. Mount your own folder of game files at /app/roms.

# The Rust engine (pokemap-rs/): reads Red to Emerald for the server, as a native library.
# Built on the same Debian as the image below, so it runs against the same C library.
FROM rust:1-slim-trixie AS engine
WORKDIR /src
COPY pokemap-rs/Cargo.toml pokemap-rs/Cargo.lock ./
COPY pokemap-rs/src/ src/
RUN cargo build --release --lib

FROM python:3.12-slim-trixie

WORKDIR /app
ENV PYTHONUNBUFFERED=1 \
    PYTHONDONTWRITEBYTECODE=1 \
    POKEMAP_HOST=0.0.0.0 \
    POKEMAP_CACHE_DIR=/app/cache \
    POKEMAP_TILES_LIB=/app/engine/libpokemap.so \
    PORT=8000

COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt

COPY --from=engine /src/target/release/libpokemap.so /app/engine/libpokemap.so
COPY backend/ backend/
COPY frontend/ frontend/

# Run as an unprivileged user; the ROM folder only needs to be readable. DS map renders
# go to /app/cache, which the user owns.
RUN useradd --create-home pokemap && mkdir -p /app/cache && chown pokemap /app/cache
USER pokemap

EXPOSE 8000
VOLUME ["/app/roms", "/app/cache"]
CMD ["python", "backend/server.py"]
