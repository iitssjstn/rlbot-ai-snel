@echo off
setlocal
cd /d "%~dp0"
set "PYTHON=E:\rlbot-ai\rlbot-ai\.venv\Scripts\python.exe"

if not exist "%PYTHON%" (echo Python niet gevonden: %PYTHON% & goto einde)
if not exist checkpoints (echo Geen checkpoints gevonden. Pak de speler uit in je trainingsmap. & goto einde)
echo Match starten. Stoppen: Ctrl+C.
"%PYTHON%" speler\play.py

:einde
echo.
pause
