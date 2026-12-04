package main

import (
	"database/sql"
	"net/http"
	pgx "github.com/jackc/pgx/v5"
	_ "github.com/lib/pq"
)

const base = "https://api.example.com"

type Server struct{ db *sql.DB }
type Doer interface{ Do() }

func (s *Server) Run(id string) error {
	resp, err := http.Get(base + "/v1/" + id)
	client := &http.Client{}
	client.Do(req)
	var c http.Client
	db, _ := sql.Open("postgres", os.Getenv("DSN"))
	pgx.Connect(ctx, "postgres://u:p@h/db")
	return nil
}
func main() {}
