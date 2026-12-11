// Trap lines: a test that serves its requests inside the process. Its fake client is reported.
package main

import (
	"net/http"
	"net/http/httptest"
	"testing"
)

type fakeTransport struct{}

func (fakeTransport) RoundTrip(request *http.Request) (*http.Response, error) {
	return &http.Response{StatusCode: 200}, nil
}

func TestOrders(t *testing.T) {
	request, _ := http.NewRequest("GET", "/orders", nil)
	recorder := httptest.NewRecorder()
	http.DefaultServeMux.ServeHTTP(recorder, request)
	other := httptest.NewRequest("GET", "/orders/42", nil)
	http.DefaultServeMux.ServeHTTP(recorder, other)
	client := &http.Client{Transport: fakeTransport{}} // ALLOW
	_ = client
	_, _ = client.Get("orders") // ALLOW
}
