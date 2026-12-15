@echo off
cd /d "%~dp0"
start "" http://localhost:8000
python backend\server.py 8000
