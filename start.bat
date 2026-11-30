@echo off
setlocal
cd /d "%~dp0"
set "PROJECT=E:\rlbot-ai\rlbot-ai"
set "PYTHON=%PROJECT%\.venv\Scripts\python.exe"
set "MESHES=%PROJECT%\.venv\Lib\site-packages\rlgym\rocket_league\sim\collision_meshes\soccar"

if not exist "%PYTHON%" (echo Python niet gevonden: %PYTHON% & goto einde)
if not exist "%MESHES%\mesh_0.cmf" (echo Collision meshes niet gevonden: %MESHES% & goto einde)
set /p TORCH=<torch-version.txt

if not exist libtorch-env\klaar.txt (
    echo Eenmalig: PyTorch %TORCH% downloaden, een paar GB...
    "%PYTHON%" -m venv libtorch-env || goto einde
    libtorch-env\Scripts\python.exe -m pip install torch==%TORCH% --index-url https://download.pytorch.org/whl/cu128 || goto einde
    echo ok> libtorch-env\klaar.txt
)

set "PATH=%~dp0libtorch-env\Lib\site-packages\torch\lib;%PATH%"
xcopy /Y /I /Q "%MESHES%" collision_meshes\soccar >nul || goto einde
rlbot-snel.exe

:einde
echo.
pause
