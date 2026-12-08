package com.shop;

import com.shop.notify.Notifier;
import com.shop.store.Archives;
import com.shop.store.Order;
import com.shop.store.Orders;
import java.util.List;

public class App {
    private final Notifier notifier;
    private final Orders orders = new Orders();

    public App(Notifier notifier) {
        this.notifier = notifier;
    }

    public void run(List<Order> list) {
        Order order = new Order("1");
        notifier.send("start");
        orders.save(order);
        orders.flush();
        Runnable r = this::handle;
        r.run();
        list.forEach(orders::save);
        var store = Archives.open();
        store.put("k");
    }

    private void handle() {
    }
}
