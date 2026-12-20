# Клевер 2.1 (Rust)

## Вариант 1: Собрать `.exe` на Windows в один клик
1. Распакуйте архив в любую папку.
2. Убедитесь, что установлен Rust (`winget install Rustlang.Rustup` + C++ Build Tools).
3. Запустите двойным кликом **`build_exe.bat`** — готовый файл **`klever_rust.exe`** появится прямо рядом в этой папке.

## Вариант 2: Получить `.exe` без установки Rust (через GitHub Actions)
1. Загрузите содержимое архива в новый репозиторий на GitHub (включая папку `.github`).
2. Откройте вкладку **Actions** → выберите **Build Klever Browser (.exe)** → нажмите **Run workflow**.
3. Через ~2–3 минуты скачайте готовый **`klever_rust.exe`** из раздела **Artifacts**.
