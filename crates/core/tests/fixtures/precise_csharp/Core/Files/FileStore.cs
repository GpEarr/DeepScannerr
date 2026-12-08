using Shop.Orders;

namespace Shop.Files;

public class FileStore : IStore
{
    public virtual void Save(Order order)
    {
    }
}

public class BackupStore : FileStore
{
    public override void Save(Order order)
    {
        base.Save(order);
    }
}
