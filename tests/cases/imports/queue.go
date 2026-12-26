package main

import mq "github.com/segmentio/kafka-go"

type Queue struct {
	reader *mq.Reader
}

func (q *Queue) Next() {
	q.reader.FetchNewThings(ctx) // call: kafka-go
	q.Next()
}
