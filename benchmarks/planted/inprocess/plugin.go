// Trap file: a gRPC server and its client joined in memory. The client is reported with a note.
package inprocess

import (
	"context"
	"net"

	"google.golang.org/grpc"
	"google.golang.org/grpc/credentials/insecure"
	"google.golang.org/grpc/test/bufconn"
)

func connect(server *grpc.Server) (*grpc.ClientConn, error) {
	lis := bufconn.Listen(1 << 20)
	go server.Serve(lis)
	return grpc.NewClient("passthrough:///in-process", // ALLOW
		grpc.WithContextDialer(func(context.Context, string) (net.Conn, error) { return lis.Dial() }),
		grpc.WithTransportCredentials(insecure.NewCredentials()),
	)
}
