package com.shop.store;

public class Orders extends BaseRepository {
    public void save(Order order) {
        save(order.id);
    }

    public void save(String id) {
    }
}
