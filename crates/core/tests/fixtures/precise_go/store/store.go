package store

type UserRepo struct{}

func (u *UserRepo) Save(item string) {}

type Cache struct{}

func (c *Cache) Save(item string) {}

func Open() *Cache {
	return &Cache{}
}

func Clean() {}
