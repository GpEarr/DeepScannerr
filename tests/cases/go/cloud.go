package main

import "github.com/oracle/oci-go-sdk/v65/core"

func images(ctx context.Context) {
	client, err := core.NewComputeClientWithConfigurationProvider(provider) // call: github.com/oracle/oci-go-sdk
	client.ListImages(ctx, request) // call: github.com/oracle/oci-go-sdk
	host := os.Getenv("HOST")
	fmt.Println(images)
}
