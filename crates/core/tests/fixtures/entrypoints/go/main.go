package main

import (
	"net/http"

	"github.com/gin-gonic/gin"
	"github.com/go-chi/chi/v5"
	"github.com/robfig/cron/v3"
	"github.com/spf13/cobra"
)

func listOrders(w http.ResponseWriter, r *http.Request) {}

func items(c *gin.Context) {}

func runSync(cmd *cobra.Command, args []string) {}

func cleanup() {}

func main() {
	http.HandleFunc("/orders", listOrders)
	mux := http.NewServeMux()
	mux.HandleFunc("GET /orders/{id}", listOrders)

	r := gin.Default()
	r.GET("/items", items)
	r.POST("/items", func(c *gin.Context) {})

	router := chi.NewRouter()
	router.Get("/users", listOrders)

	c := cron.New()
	c.AddFunc("@hourly", cleanup)

	root := &cobra.Command{Short: "Synchronise", Use: "sync [dir]", Run: runSync}
	_ = root
	// Requests, not routes.
	resp, _ := http.Get("https://example.com/x")
	_ = resp
	client.Post("/upload", "application/json", body)
}
