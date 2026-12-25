import java.net.URL;
import java.sql.*;

class Main {
    void run(DataSource source) throws Exception {
        var stream = new URL("http://example.com").openStream(); // call: java.net
        ResultSet rows = statement.executeQuery("select 1"); // call: java.sql
        new ProcessBuilder("git", "push").start(); // call: Java processes
    }

    ResultSet executeQuery(String sql) { return null; }
}
