# Planted external calls: PowerShell.
$Api = 'https://api.example.com'
$BackupHost = 'backup.example.com'

$orders = Invoke-RestMethod -Uri "$Api/orders" -Method Get # EXPECT http
Invoke-WebRequest -Uri 'https://downloads.example.com/tools/latest.zip' -OutFile "$env:TEMP\tools.zip" # EXPECT http
iwr https://api.example.com/health -UseBasicParsing | Out-Null # EXPECT http

$client = New-Object System.Net.WebClient # ALLOW @webclient
$client.DownloadFile('https://legacy.example.com/export.csv', "$env:TEMP\export.csv") # EXPECT http @webclient

Invoke-Sqlcmd -ServerInstance 'sql.example.com' -Database 'Orders' -Query 'SELECT COUNT(*) FROM Orders' # EXPECT database

$connection = New-Object System.Data.SqlClient.SqlConnection('Server=sql.example.com;Database=Orders;Integrated Security=true') # EXPECT database @ado
$connection.Open() # ALLOW @ado

$session = New-PSSession -ComputerName $BackupHost # EXPECT file_transfer
Invoke-Command -ComputerName 'app01.example.com' -ScriptBlock { Restart-Service Orders } # EXPECT file_transfer

Get-WmiObject -Class Win32_Service -ComputerName 'app01.example.com' # EXPECT rpc
Get-CimInstance -ClassName Win32_OperatingSystem -ComputerName $BackupHost # EXPECT rpc

Test-NetConnection -ComputerName 'cache.example.com' -Port 6379 # EXPECT socket
$tcp = New-Object System.Net.Sockets.TcpClient('cache.example.com', 6379) # EXPECT socket

Start-Process -FilePath 'robocopy.exe' -ArgumentList 'C:\Orders', 'D:\Backup', '/MIR' -Wait # EXPECT process

Send-MailMessage -SmtpServer 'smtp.example.com' -From 'orders@example.com' -To 'ops@example.com' -Subject 'Orders export' # EXPECT mail

Install-Module -Name SqlServer -Repository PSGallery -Force # EXPECT http
Write-S3Object -BucketName 'example-backups' -File "$env:TEMP\export.csv" # EXPECT cloud
az storage blob upload --account-name examplebackups --container-name orders --file "$env:TEMP\export.csv" # EXPECT cloud
Restart-Computer -ComputerName 'app02.example.com' -Force # EXPECT rpc
New-PSDrive -Name Files -PSProvider FileSystem -Root '\\files.example.com\exports' # EXPECT file_transfer

# Nothing below talks to anything outside the program.
Write-Host "Use Invoke-WebRequest to fetch the report by hand"
Get-ChildItem -Path 'C:\Orders' | Sort-Object Length
Get-Process -Name pwsh | Out-Null
Get-Service -Name Spooler | Out-Null
Invoke-Expression 'Get-Date'
Add-Type -AssemblyName System.Web
$token = gh auth token # ALLOW
Restart-Computer -Force
Stop-Computer -ComputerName localhost
New-PSDrive -Name Local -PSProvider FileSystem -Root 'C:\Orders'
New-PSDrive -Name Hive -PSProvider Registry -Root HKLM:\Software\Orders
Restart-Computer -ComputerName 'app03.example.com' -WhatIf
{ Test-Connection 'app04.example.com' -BufferSize -1 } | Should -Throw -ErrorId "ParameterArgumentValidationError,Microsoft.PowerShell.Commands.TestConnectionCommand"
[System.Reflection.Assembly]::Load($bytes) | Out-Null
{ Invoke-RestMethod -Uri 'http://app05.example.com/orders' -Credential $credential } | Should -Throw -ErrorId "WebCmdletAllowUnencryptedAuthenticationRequiredException,Microsoft.PowerShell.Commands.InvokeRestMethodCommand"
npm run build # ALLOW
Update-Help -SourcePath .\help -Force
Update-Help -Module SqlServer # EXPECT http

# The same programs a Bash script runs.
dotnet tool install --global sign # EXPECT http
pg_dump -h pg.example.com orders # EXPECT database
rsync -az .\out deploy@backup.example.com:/srv/orders/ # EXPECT file_transfer
& 7z.exe x tools.zip # EXPECT process
attrib +R .\out\orders.zip # EXPECT process
& $nugetPath install Newtonsoft.Json # EXPECT process
& $PSHOME/pwsh -NoProfile -Command 'Get-Date' # EXPECT process
