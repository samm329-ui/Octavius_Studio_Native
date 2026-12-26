@echo off
set PATH=C:\Users\jishu\.cargo\bin;%PATH%
set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222
set PORT=3001
cd /d D:\Octavius_Studio_Native
call pnpm --dir apps\desktop tauri dev
