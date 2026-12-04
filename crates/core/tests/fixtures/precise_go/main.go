package main

import (
	"fmt"

	"example.com/shop/email"
	"example.com/shop/notify"
	"example.com/shop/sms"
	"example.com/shop/store"
)

func main() {
	saveOrder()
	var n notify.Notifier = pick(true)
	n.Send("shipped")
	apply(store.Clean)
}

func saveOrder() {
	repo := store.Open()
	repo.Save("order")
	fmt.Println("saved")
}

func pick(mail bool) notify.Notifier {
	if mail {
		return email.Email{}
	}
	return &sms.SMS{}
}

func apply(f func()) {
	f()
}
