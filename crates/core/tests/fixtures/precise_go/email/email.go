package email

type Email struct{}

func (Email) Send(message string) error {
	return nil
}
