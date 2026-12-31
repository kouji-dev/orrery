@echo off
rem One line for each step and no label: cmd loses labels in a file with bare line breaks.
if "%~1"=="auth" if defined ASKER_SIGNED_OUT exit /b 1
if "%~1"=="auth" if defined ASKER_SILENT ping -n 120 127.0.0.1 >nul
if "%~1"=="auth" exit /b 0
if defined ASKER_SEEN >"%ASKER_SEEN%\args" echo %*
if defined ASKER_SEEN >"%ASKER_SEEN%\cwd" cd
if defined ASKER_SEEN >"%ASKER_SEEN%\env" set
if defined ASKER_SEEN findstr "^" >"%ASKER_SEEN%\stdin"
if not defined ASKER_SEEN findstr "^" >nul
if not defined ASKER_SLOW set ASKER_SLOW=120
if "%ASKER_MODE%"=="slow" if not defined ASKER_SEEN ping -n %ASKER_SLOW% 127.0.0.1 >nul
if "%ASKER_MODE%"=="slow" if defined ASKER_SEEN cmd /d /c "ping -n %ASKER_SLOW% 127.0.0.1" >"%ASKER_SEEN%\child"
if "%ASKER_MODE%"=="error" >&2 echo asker: the plan is used up
if "%ASKER_MODE%"=="error" echo {"result":"The plan is used up","is_error":true}& exit /b 0
if "%ASKER_MODE%"=="garbage" echo Welcome to Asker 2.0& exit /b 0
set K=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
set K=%K%%K%%K%%K%
set K=%K%%K%%K%%K%
if "%ASKER_MODE%"=="big" (for /l %%i in (1,1,1200) do @echo %K%) & exit /b 0
if "%ASKER_MODE%"=="cost" echo {"result":"Moves refunds to the new queue","is_error":false,"total_cost_usd":0.0021,"usage":{"input_tokens":120,"output_tokens":14,"cache_read_input_tokens":30,"cache_creation_input_tokens":6},"modelUsage":{"asker-small-1":{}}}& exit /b 0
echo {"result":"Moves refunds to the new queue","is_error":false,"usage":{"input_tokens":120,"output_tokens":14,"cache_read_input_tokens":30,"cache_creation_input_tokens":6},"modelUsage":{"asker-small-1":{}}}
