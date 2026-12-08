Import-Module SqlServer
. .\lib.ps1
$api = "https://api.example.com"
function Get-Data {
    param([string]$Id)
    Invoke-RestMethod -Uri "$api/items/$Id" -Method Get
    Invoke-WebRequest https://x.example.com/file.zip -OutFile f.zip
    Invoke-Sqlcmd -ServerInstance "db.internal" -Query "select 1"
    $c = New-Object System.Net.WebClient
    [System.Net.Dns]::GetHostEntry("x")
    & curl.exe https://y.example.com
    Start-Process notepad.exe
}
class Thing { [void] Run() {} }
Restart-Computer -ComputerName $env:COMPUTERNAME
Restart-Computer -ComputerName $ComputerName
Get-Service -ComputerName localhost, srv01
Invoke-WebRequest 'https://q.example.com/a'
