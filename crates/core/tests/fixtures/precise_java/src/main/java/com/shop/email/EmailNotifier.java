package com.shop.email;

import com.shop.notify.Notifier;

public class EmailNotifier implements Notifier {
    private final String from;

    public EmailNotifier(String from) {
        this.from = from;
    }

    /**
     * Sends by email.
     */
    @Override
    public void send(String message) {
        format(message);
    }

    private String format(String message) {
        return from + message;
    }
}
