<# Invoke-WebRequest in a comment #>
Invoke-WebRequest -Uri "https://example.com" # call: PowerShell web cmdlets
$path = "C:\temp\"; git push # call: git
& "$path\tool.exe" --run # call: program with the call operator
$text = $client.DownloadString($url) # call: System.Net
& "C:\Tools\tool" --run # call: program with the call operator
Exec { & $env:TOOL build } # call: program with the call operator
Write-Host "done" 2>&1
CURL https://example.com # call: PowerShell web cmdlets
$user = Get-ADUser -Filter * # call: WMI / CIM or directory services, Active Directory / LDAP and DNS server cmdlets
Write-Host Get-ADUserName # possible: Active Directory / LDAP and DNS server cmdlets
mytool.exe --go # call: any other program (by its .exe)
