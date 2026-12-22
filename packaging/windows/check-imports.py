"""Refuse un exécutable Windows qui importe au chargement une DLL hors de la liste.

Une DLL importée qui manque empêche le programme de démarrer, sans message utile. La liste
contient les DLL présentes dès Windows 10 1607 et Windows Server 2016. Pour une autre DLL
(cldapi.dll, par exemple, qui date de Windows 10 1709), charger la fonction à l'exécution
depuis System32 et prévoir son absence. N'ajouter une DLL ici qu'après avoir vérifié qu'elle
existe sur Windows Server 2016.

Usage : check-imports.py <exécutable>...
"""
import re
import subprocess
import sys

ALLOWED = set(
    """
    advapi32 bcryptprimitives combase d3d11 dwmapi dwrite dxgi gdi32 imm32 kernel32 msi netapi32
    ntdll ole32 oleaut32 opengl32 setupapi shell32 shlwapi uiautomationcore user32 userenv
    uxtheme winhttp wtsapi32
    api-ms-win-core-synch-l1-2-0 api-ms-win-core-winrt-error-l1-1-0
    api-ms-win-crt-environment-l1-1-0 api-ms-win-crt-heap-l1-1-0 api-ms-win-crt-locale-l1-1-0
    api-ms-win-crt-math-l1-1-0 api-ms-win-crt-private-l1-1-0 api-ms-win-crt-runtime-l1-1-0
    api-ms-win-crt-stdio-l1-1-0 api-ms-win-crt-string-l1-1-0
    """.split()
)

failed = len(sys.argv) < 2
for path in sys.argv[1:]:
    dump = subprocess.run(
        ["x86_64-w64-mingw32-objdump", "-p", path], check=True, capture_output=True, text=True
    ).stdout
    names = {name.lower() for name in re.findall(r"DLL Name: (\S+)", dump)}
    refused = sorted(name for name in names if name.removesuffix(".dll") not in ALLOWED)
    if refused or not names:
        failed = True
        print(f"{path} : DLL refusées : {', '.join(refused) or 'aucun import lu'}", file=sys.stderr)
    else:
        print(f"{path} : {len(names)} DLL importées, toutes présentes sur Windows Server 2016")
sys.exit(failed)
