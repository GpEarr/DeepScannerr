package notify

// Notifier sends a message to a customer.
type Notifier interface {
	Send(message string) error
}
