# PokéMap: no ROMs are baked into the image. Mount your own folder of .gba files at /app/roms.
FROM python:3.12-slim

WORKDIR /app
ENV PYTHONUNBUFFERED=1 \
    PYTHONDONTWRITEBYTECODE=1 \
    POKEMAP_HOST=0.0.0.0 \
    PORT=8000

COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt

COPY backend/ backend/
COPY frontend/ frontend/

# Run as an unprivileged user; the ROM folder only needs to be readable.
RUN useradd --create-home pokemap
USER pokemap

EXPOSE 8000
VOLUME ["/app/roms"]
CMD ["python", "backend/server.py"]
