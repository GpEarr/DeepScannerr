namespace Shop.Orders;

public static class OrderExtensions
{
    public static string Describe(this Order order)
    {
        return order.Id;
    }
}
