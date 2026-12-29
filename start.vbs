Option Explicit

Dim shell, fileSystem, projectRoot, scriptPath, powershellPath
Dim command, argument, extraArguments, exitCode, logPath, appName
' Keep the launcher independent of the Windows ANSI code page.
appName = ChrW(&H58F0) & ChrW(&H5C7F) & ChrW(&H97F3) & ChrW(&H4E50)
Set shell = CreateObject("WScript.Shell")
Set fileSystem = CreateObject("Scripting.FileSystemObject")
projectRoot = fileSystem.GetParentFolderName(WScript.ScriptFullName)
scriptPath = fileSystem.BuildPath(projectRoot, "scripts\start-native.ps1")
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
      MsgBox "Unknown option: " & argument & vbCrLf & "Usage: start.vbs [-Check | -BuildOnly]", vbExclamation, appName
      WScript.Quit 2
  End Select
Next

command = Quote(powershellPath) & " -NoProfile -ExecutionPolicy Bypass -File " & Quote(scriptPath) & " -Quiet" & extraArguments
On Error Resume Next
exitCode = shell.Run(command, 0, True)
If Err.Number <> 0 Then
  MsgBox "Cannot start PowerShell: " & Err.Description, vbCritical, appName
  WScript.Quit 1
End If
On Error GoTo 0

If exitCode <> 0 Then
  logPath = fileSystem.BuildPath(projectRoot, "dist\launcher.log")
  MsgBox "Startup failed (exit code " & exitCode & ")." & vbCrLf & "See: " & logPath & vbCrLf & "Run start.bat to see the error details.", vbCritical, appName
End If
WScript.Quit exitCode

Function Quote(ByVal value)
  Quote = Chr(34) & value & Chr(34)
End Function
