<# Invoke-WebRequest in a comment #>
Invoke-WebRequest -Uri "https://example.com" # call: PowerShell web cmdlets
$path = "C:\temp\"; git push # call: git
& "$path\tool.exe" --run # call: program with the call operator
$text = $client.DownloadString($url) # call: System.Net
& "C:\Tools\tool.exe" --run # call: program with the call operator
Exec { & $env:TOOL build } # call: program with the call operator
Write-Host "done" 2>&1
