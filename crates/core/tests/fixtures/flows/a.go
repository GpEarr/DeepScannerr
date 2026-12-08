package main

func f(x int) error {
	if err := a(x); err != nil {
		return err
	} else if c {
		d()
	} else {
		e()
	}
	for i := range g() {
		h(i)
	}
	for {
		break
	}
	switch x {
	case 1:
		p()
	default:
		q()
	}
	switch v := y.(type) {
	case int:
		s(v)
	}
	select {
	case m := <-ch:
		t(m)
	default:
	}
	defer u()
	return nil
}
