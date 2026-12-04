using Shop.Auditing;
using Shop.Orders;

namespace Shop.App;

public class OrderService
{
    private readonly IStore store;
    private readonly OrderAudit audit = new OrderAudit();

    public OrderService(IStore store)
    {
        this.store = store;
    }

    public void Place(Order order)
    {
        store.Save(order);
        Log(1);
        Log("placed");
        audit.Write(order.Describe());
        var orders = new List<Order> { order };
        orders.ForEach(Handle);
        Action<Order> save = store.Save;
        save(order);
        var repository = Repository.Open();
        repository.Find(order.Id);
    }

    public int Count()
    {
        Log(1);
        return 1;
    }

    private void Handle(Order order)
    {
    }

    private void Log(int count)
    {
    }

    private void Log(string text)
    {
    }
}
