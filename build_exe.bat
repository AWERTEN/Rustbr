@echo off
chcp 65001 >nul
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

where cargo >nul 2>nul
if %errorlevel% neq 0 (
    echo [!] Rust (cargo) не найден на этом ПК.
    echo Установите Rust: winget install Rustlang.Rustup
    pause
    exit /b 1
)

echo [*] Сборка релизного klever_rust.exe (версия 5.0 Chrome Rust)...
cargo build --release
if %errorlevel% neq 0 (
    echo [!] Ошибка сборки.
    pause
    exit /b 1
)

copy /Y "target\release\klever_rust.exe" "klever_rust.exe" >nul
echo [OK] Готово! Файл создан: %cd%\klever_rust.exe
pause
