@echo off
rem BANU MUSIC - Gradle bootstrap for Windows.
rem Prefers a real wrapper jar, then GRADLE_HOME, then PATH.
setlocal

set VERSION=8.10.2
cd /d "%~dp0"

if exist "gradle\wrapper\gradle-wrapper.jar" (
  java -classpath gradle\wrapper\gradle-wrapper.jar -Dorg.gradle.appname=gradlew org.gradle.wrapper.GradleWrapperMain %*
  exit /b %ERRORLEVEL%
)

if defined GRADLE_HOME if exist "%GRADLE_HOME%\bin\gradle.bat" (
  call "%GRADLE_HOME%\bin\gradle.bat" %*
  exit /b %ERRORLEVEL%
)

where gradle >nul 2>nul
if %ERRORLEVEL%==0 (
  call gradle %*
  exit /b %ERRORLEVEL%
)

echo BANU: Gradle not found. Install Gradle %VERSION% or JDK 17+ and Gradle, then re-run.
exit /b 1
