package com.shop.notify;

public interface Notifier {
    void send(String message);

    default void ping() {
        send("ping");
    }
}
