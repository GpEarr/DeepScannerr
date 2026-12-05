function Clear-Sessions {
    Invoke-Sqlcmd -ConnectionString "Server=db;User Id=sa;Password=Fixture-Secret-1" -Query "DELETE FROM sessions"
}
