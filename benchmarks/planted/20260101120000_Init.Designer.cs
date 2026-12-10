// Trap file: a migration of Entity Framework describes the model and never connects. Nothing here is reported.
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Infrastructure;

namespace Example.Orders.Migrations
{
    [DbContext(typeof(OrdersContext))]
    partial class Init
    {
        protected override void BuildTargetModel(ModelBuilder modelBuilder)
        {
            modelBuilder.HasAnnotation("ProductVersion", "9.0.0");
        }
    }
}
