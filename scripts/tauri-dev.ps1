$mingwBin = "C:\Users\mbkiw\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin"
$cargoBin = "$env:USERPROFILE\.cargo\bin"
$env:Path = "$mingwBin;$cargoBin;$env:Path"

Set-Location "c:\Users\mbkiw\Desktop\kiwi-light\desktop"
npm run tauri dev
exit $LASTEXITCODE
