package main

import (
	"context"
	"net/http"
	db "database/sql"
	"os/exec"
)

func Get(url string) error {
	client := &http.Client{Timeout: 1} // call: net, net/http
	response, err := client.Do(request) // call: net, net/http
	rows, err := db.QueryRowContext(ctx, "select 1") // call: database/sql
	// http.Get("in a comment")
	text := "http://"
	command := exec.Command("git", "push") // call: os/exec
	command.Run() // call: os/exec
	return nil
}
