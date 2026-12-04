namespace Shop.Orders;

public class Catalog
{
    public Order Find(string id)
    {
        return new Order();
    }
}

public class Repository
{
    public static Repository Open()
    {
        return new Repository();
    }

    public Order Find(string id)
    {
        return new Order();
    }
}
