// Trap lines: calls written among the arguments of a Mockito stubbing or verification never run. Nothing here is reported.
package com.example.orders;

import static org.mockito.ArgumentMatchers.eq;
import static org.mockito.BDDMockito.given;
import static org.mockito.Mockito.doReturn;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;

import java.net.URI;
import org.springframework.web.client.RestTemplate;

public class OrderGatewayTest {
    private final RestTemplate rest = new RestTemplate(); // ALLOW @rest

    public void stubs() throws Exception {
        when(rest.getForObject(eq("https://stub.example.com/a"), eq(String.class))).thenReturn("a");
        given(rest.getForObject(new URI("https://stub.example.com/b"), String.class)).willReturn("b");
        doReturn("c").when(rest).getForObject(new URI("https://stub.example.com/c"), String.class);
        verify(rest).getForObject(new URI("https://stub.example.com/d"), String.class);
    }
}
