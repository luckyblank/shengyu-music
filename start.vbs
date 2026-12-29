Option Explicit

Dim shell, fileSystem, projectRoot, scriptPath, powershellPath
Dim command, argument, extraArguments, exitCode, profilePath, logPath
Set shell = CreateObject("WScript.Shell")
Set fileSystem = CreateObject("Scripting.FileSystemObject")
projectRoot = fileSystem.GetParentFolderName(WScript.ScriptFullName)
scriptPath = fileSystem.BuildPath(projectRoot, "scripts\start-project.ps1")
powershellPath = shell.ExpandEnvironmentStrings("%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe")
extraArguments = ""

' Forward only supported switches; never interpolate arbitrary shell text.
For Each argument In WScript.Arguments
  Select Case LCase(argument)
    Case "-check"
      extraArguments = extraArguments & " -Check"
    Case "-buildonly"
      extraArguments = extraArguments & " -BuildOnly"
    Case "--no-pause"
      ' The hidden launcher never pauses.
    Case Else
      MsgBox "Unknown option: " & argument & vbCrLf & "Usage: start.vbs [-Check | -BuildOnly]", vbExclamation, "Shengyu Music"
      WScript.Quit 2
  End Select
Next

command = Quote(powershellPath) & " -NoProfile -ExecutionPolicy Bypass -File " & Quote(scriptPath) & " -Quiet" & extraArguments
On Error Resume Next
exitCode = shell.Run(command, 0, True)
If Err.Number <> 0 Then
  MsgBox "Cannot start PowerShell: " & Err.Description, vbCritical, "Shengyu Music"
  WScript.Quit 1
End If
On Error GoTo 0

If exitCode <> 0 Then
  profilePath = shell.Environment("PROCESS")("SHENGYU_USER_DATA_DIR")
  If Len(Trim(profilePath)) = 0 Then
    profilePath = fileSystem.BuildPath(shell.ExpandEnvironmentStrings("%USERPROFILE%"), ".shengyu-music")
  End If
  logPath = fileSystem.BuildPath(profilePath, "logs\launcher.log")
  MsgBox "Startup failed (exit code " & exitCode & ")." & vbCrLf & "See: " & logPath & vbCrLf & "Run start.bat to see the error details.", vbCritical, "Shengyu Music"
End If
WScript.Quit exitCode

Function Quote(ByVal value)
  Quote = Chr(34) & value & Chr(34)
End Function
