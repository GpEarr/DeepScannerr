using CommandLine;

namespace Shop.Cli
{
    [Verb("export", HelpText = "Exports the orders")]
    public class ExportOptions
    {
        [Option('o', "output")]
        public string Output { get; set; }
    }

    public static class Tool
    {
        public static int Main(string[] args) => 0;
    }
}
