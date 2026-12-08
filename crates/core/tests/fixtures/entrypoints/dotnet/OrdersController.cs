using Microsoft.AspNetCore.Mvc;

namespace Shop.Api
{
    [ApiController]
    [Route("api/[controller]")]
    public class OrdersController : ControllerBase
    {
        [HttpGet]
        public IActionResult List() => Ok();

        [HttpPost("{id}/pay")]
        public IActionResult Pay(string id) => Ok();

        [Function("Nightly")]
        public void Nightly([TimerTrigger("0 0 2 * * *")] TimerInfo timer) {}

        [Function("OnInvoice")]
        public void OnInvoice(
            [ServiceBusTrigger("invoices", Connection = "Bus")] string message) {}

        [NonAction]
        public void Helper() {}
    }
}
