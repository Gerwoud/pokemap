# PokéMap: no ROMs are baked into the image. Mount your own folder of .gba/.nds files at /app/roms.
FROM python:3.12-slim

WORKDIR /app
ENV PYTHONUNBUFFERED=1 \
    PYTHONDONTWRITEBYTECODE=1 \
    POKEMAP_HOST=0.0.0.0 \
    POKEMAP_CACHE_DIR=/app/cache \
    PORT=8000

COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt

COPY backend/ backend/
COPY frontend/ frontend/

# Run as an unprivileged user; the ROM folder only needs to be readable. DS map renders
# go to /app/cache, which the user owns.
RUN useradd --create-home pokemap && mkdir -p /app/cache && chown pokemap /app/cache
USER pokemap

EXPOSE 8000
VOLUME ["/app/roms", "/app/cache"]
CMD ["python", "backend/server.py"]
