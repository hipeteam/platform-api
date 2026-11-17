@echo off
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvarsall.bat" x64
set PATH=%PATH%;%USERPROFILE%\.cargo\bin
cd C:\Projects\dev-tool-platform\bonkimals
cargo build --workspace --all-features 2>&1