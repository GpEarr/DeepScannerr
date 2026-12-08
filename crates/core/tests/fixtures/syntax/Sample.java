package com.example.app;

import java.net.http.HttpClient;
import java.sql.*;
import static java.lang.System.getenv;

public class Service implements Runnable {
    private static final String URL = "jdbc:postgresql://db.internal:5432/app";
    interface Inner {}
    enum Mode { A }
    public void run() throws Exception {
        HttpClient client = HttpClient.newHttpClient();
        client.send(req, handler);
        Connection c = DriverManager.getConnection(URL, "user", "secret");
        new java.net.URL("https://x.example.com/" + id).openConnection();
        Runtime.getRuntime().exec("ls");
        var s = new Socket(host, 80);
    }
}
record Point(int x) {}
