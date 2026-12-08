package main

import "example.com/shop/store"

// hooks holds what runs around an order.
type hooks struct {
	before func()
}

var defaults = hooks{before: store.Clean}

func run(h hooks) {
	h.before()
	saveOrder()
}
