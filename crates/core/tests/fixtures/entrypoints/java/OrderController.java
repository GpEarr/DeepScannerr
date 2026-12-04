package com.example.orders;

import org.springframework.kafka.annotation.KafkaListener;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.web.bind.annotation.*;

@RestController
@RequestMapping("/api/orders")
public class OrderController {

    @GetMapping
    public List<Order> list() { return null; }

    @PostMapping(value = "/{id}/pay", consumes = "application/json")
    public void pay(@PathVariable String id) {}

    @RequestMapping(path = "/legacy", method = RequestMethod.PUT)
    public void legacy() {}

    @KafkaListener(topics = "orders.created", groupId = "billing")
    public void onCreated(String message) {}

    @Scheduled(cron = "0 0 2 * * *")
    public void nightly() {}

    public static void main(String[] args) {
        Spark.get("/ping", (req, res) -> "pong");
        // A request, not a route.
        client.get("/remote", headers);
    }
}
