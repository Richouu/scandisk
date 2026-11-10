@echo off
rem Lanceur exécuté à chaque ouverture de session dans la VM de test.
rem Si la clé USB contient autorun.flag : lance les tests puis éteint la VM.
rem Sans ce fichier, ne fait rien (utilisation manuelle de la VM).
set USB=
for %%d in (D E F G H I J K L M) do if exist %%d:\run-tests.ps1 set USB=%%d:
if not defined USB exit /b 0
if not exist %USB%\autorun.flag exit /b 0
del %USB%\autorun.flag
if not exist %USB%\results mkdir %USB%\results
powershell -NoProfile -ExecutionPolicy Bypass -File %USB%\run-tests.ps1 -Usb %USB% > %USB%\results\console.txt 2>&1
shutdown /s /t 5 /f
