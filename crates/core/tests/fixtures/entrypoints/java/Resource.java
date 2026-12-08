package com.example.rs;

import javax.ws.rs.GET;
import javax.ws.rs.POST;
import javax.ws.rs.Path;

@Path("/customers")
public class Resource {
    @GET
    @Path("/{id}")
    public Customer get(String id) { return null; }

    @POST
    public void create() {}
}
