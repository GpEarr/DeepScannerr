using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace DeepScannerr;

/// <summary>
/// The objects of a file that come from a library: what its imports name and the variables made from it.
/// "import redis" names redis; then "r = redis.Redis()" makes r. Any call on them may be external, whatever its name.
/// </summary>
public static class Imports
{
    const RegexOptions Options = RegexOptions.Compiled | RegexOptions.IgnorePatternWhitespace | RegexOptions.Multiline | RegexOptions.CultureInvariant;

    /// <summary>"object" is a variable and "from" is its type, or what its value starts with.</summary>
    static readonly Regex Variable = new("""
        (?<![\w.])(?<from>[A-Za-z_]\w*)(?:<[^;(){}=]{0,60}>)?[?*]?[ \t]+(?<object>[a-z_]\w*)(?=\s*(?:[;=,)]|\{\s*get|$))                  # RedisClient client;
        | (?<![\w$])(?<object>[\w$]+)\??\s*:\s*(?:[&*]|(?:mut|dyn|readonly)\s|(?:Option|Arc|Box|Rc|Mutex|RwLock|Optional)[<[])*(?<from>[A-Za-z_$][\w$]*)   # client: RedisClient
        | (?<![\w$])(?<object>[A-Za-z_]\w*)[ \t]+[*&]?(?<from>[a-z]\w*)\.[A-Z]\w*(?=\s*(?:[,)`]|$))                                      # client *redis.Client
        | (?<![\w$])(?<object>[\w$]+)(?:\s*,\s*[\w$]+)*\s*:?=(?![=>])\s*(?:(?:await|new)\s+|[&(])*(?<from>[A-Za-z_$][\w$]*)(?=\s*(?:\.|::|[(<{`;]|$))   # client, err := redis.New(
        """, Options);

    /// <summary>Words that stand where a type or an object could.</summary>
    static readonly HashSet<string> Keywords = [.. "return await new case using throw else in this self cls public private static final var const let type from import as err error ok _".Split(' ')];

    /// <summary>What a name starts with when it is likely to communicate, whatever the library: sendAll, get, create_user.</summary>
    static readonly Regex Verb = new("""
        ^(?i:accept|ack|add|answer|append|apply|ask|attach|auth|authenticate|authorize|ban|batch|begin|browse|bulk|call|cancel|chat|checkout|clone|commit|complete|connect|consume
        |copy|count|create|delete|deploy|dequeue|describe|detach|dial|disable|disconnect|dispatch|download|drop|edit|embed|emit|enable|enqueue|exchange|exec|execute|exists|export
        |fetch|find|forward|generate|get|head|import|insert|install|invite|invoke|join|kick|launch|list|load|login|logout|lookup|merge|migrate|modify|move|navigate|notify|open
        |patch|ping|poll|post|publish|pull|purge|push|put|query|read|receive|reconnect|recv|refresh|register|remove|rename|reply|request|resolve|restart|restore|retrieve|revoke
        |rollback|rotate|run|save|scan|schedule|search|select|send|set|sign|spawn|start|stop|stream|submit|subscribe|sync|terminate|transfer|translate|trigger|truncate|unsubscribe
        |update|upload|upsert|wait|watch|write)(?![a-z])
        """, Options);

    public static bool Communicates(string name) => Verb.IsMatch(name);

    /// <summary>With other words after the verb the name is enough in a project that uses the library: getObject, but not get.</summary>
    public static bool SaysSo(string name) => Communicates(name) && Regex.IsMatch(name, "[a-z][A-Z]|[a-z]_[a-z]");

    public static Dictionary<string, Library> In(Language language, string code, HashSet<Library> seen)
    {
        var found = new Dictionary<string, Library>();
        var open = seen.Where(library => library is { Seen: not null, Complete: false }).ToList();
        if (open.Count == 0)
            return found;
        foreach (Match import in language.Import!.Matches(code))
            if (open.FirstOrDefault(library => library.Seen!.IsMatch(import.Value)) is { } library)
                foreach (var name in import.Groups["name"].Captures.Select(name => name.Value).Where(name => !Keywords.Contains(name)))
                    found.TryAdd(name, library);
        foreach (Match variable in Variable.Matches(code))
            if (!Keywords.Contains(variable.Groups["object"].Value) && found.TryGetValue(variable.Groups["from"].Value, out var library))
                found.TryAdd(variable.Groups["object"].Value, library);
        return found;
    }
}
