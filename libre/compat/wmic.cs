// A Medusa — substituto do WMIC (wmic.exe) para jogos antigos.
//
// O Windows 11 removeu o programa wmic.exe (e ele não pode mais ser reinstalado), mas o serviço
// que ele consultava — o WMI — continua no Windows. Alguns jogos, instaladores e ferramentas antigas
// ainda chamam o wmic para perguntar coisas como "quais programas estão abertos" ou "qual é a placa
// de vídeo"; sem ele, travam (ex.: o Doki Doki Literature Club Plus fica numa tela preta).
//
// Este programa entende os pedidos de LEITURA no formato do wmic e responde com a mesma consulta ao
// WMI, no mesmo formato de saída:
//   wmic <apelido> [where <condição>] get [Prop1,Prop2…] [/value | /format:list | /format:csv]
//   wmic path <ClasseWMI> [where …] get …          wmic <apelido> [list [brief|full]]
// Apelidos comuns: process, cpu, os, csproduct, computersystem, bios, baseboard, diskdrive,
// logicaldisk, memorychip, nic, nicconfig, desktopmonitor, sounddev, service, startup, qfe…
// Nunca altera nada: "call", "set", "create" e "delete" são recusados.
//
// A Medusa coloca a pasta deste programa no FIM do PATH só dos jogos que ela abre: se o Windows
// ainda tiver o wmic original, é ele que o jogo usa. Compilar: tools\36-compilar-wmic.cmd
// (csc do .NET Framework 4, que já vem no Windows). Licença: MIT, como o resto da Medusa.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Management;
using System.Text;

static class WmicCompat
{
    const string NL = "\r\r\n"; // o wmic original termina as linhas assim; scripts antigos contam com isso.

    static readonly Dictionary<string, string> Aliases = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
    {
        { "baseboard", "Win32_BaseBoard" }, { "bios", "Win32_BIOS" }, { "bootconfig", "Win32_BootConfiguration" },
        { "cdrom", "Win32_CDROMDrive" }, { "computersystem", "Win32_ComputerSystem" }, { "cpu", "Win32_Processor" },
        { "csproduct", "Win32_ComputerSystemProduct" }, { "desktop", "Win32_Desktop" }, { "desktopmonitor", "Win32_DesktopMonitor" },
        { "diskdrive", "Win32_DiskDrive" }, { "environment", "Win32_Environment" }, { "fan", "Win32_Fan" },
        { "group", "Win32_Group" }, { "idecontroller", "Win32_IDEController" }, { "logicaldisk", "Win32_LogicalDisk" },
        { "logon", "Win32_LogonSession" }, { "memorychip", "Win32_PhysicalMemory" }, { "memphysical", "Win32_PhysicalMemoryArray" },
        { "netuse", "Win32_NetworkConnection" }, { "nic", "Win32_NetworkAdapter" }, { "nicconfig", "Win32_NetworkAdapterConfiguration" },
        { "onboarddevice", "Win32_OnBoardDevice" }, { "os", "Win32_OperatingSystem" }, { "pagefile", "Win32_PageFileUsage" },
        { "pagefileset", "Win32_PageFileSetting" }, { "partition", "Win32_DiskPartition" }, { "portconnector", "Win32_PortConnector" },
        { "printer", "Win32_Printer" }, { "process", "Win32_Process" }, { "product", "Win32_Product" },
        { "qfe", "Win32_QuickFixEngineering" }, { "recoveros", "Win32_OSRecoveryConfiguration" }, { "service", "Win32_Service" },
        { "share", "Win32_Share" }, { "sounddev", "Win32_SoundDevice" }, { "startup", "Win32_StartupCommand" },
        { "sysaccount", "Win32_SystemAccount" }, { "sysdriver", "Win32_SystemDriver" }, { "systemenclosure", "Win32_SystemEnclosure" },
        { "systemslot", "Win32_SystemSlot" }, { "temperature", "Win32_TemperatureProbe" }, { "timezone", "Win32_TimeZone" },
        { "useraccount", "Win32_UserAccount" }, { "voltage", "Win32_VoltageProbe" }, { "volume", "Win32_Volume" },
        { "videocontroller", "Win32_VideoController" }, { "gpu", "Win32_VideoController" },
    };

    // "list brief": as colunas mais usadas de cada apelido (o resto cai em "todas as propriedades").
    static readonly Dictionary<string, string[]> Brief = new Dictionary<string, string[]>(StringComparer.OrdinalIgnoreCase)
    {
        { "Win32_Process", new[] { "HandleCount", "Name", "Priority", "ProcessId", "ThreadCount", "WorkingSetSize" } },
        { "Win32_Processor", new[] { "Caption", "DeviceID", "Manufacturer", "MaxClockSpeed", "Name", "SocketDesignation" } },
        { "Win32_OperatingSystem", new[] { "BuildNumber", "Organization", "RegisteredUser", "SerialNumber", "SystemDirectory", "Version" } },
        { "Win32_LogicalDisk", new[] { "DeviceID", "DriveType", "FreeSpace", "ProviderName", "Size", "VolumeName" } },
        { "Win32_VideoController", new[] { "AdapterRAM", "Caption", "DriverVersion", "Name", "VideoProcessor" } },
    };

    static int Main(string[] args)
    {
        try { return Run(args); }
        catch (ManagementException error) { Fail("ERROR:" + NL + "Description = " + error.Message.Trim()); return 1; }
        catch (Exception error) { Fail("ERROR:" + NL + "Description = " + error.Message.Trim()); return 1; }
    }

    static void Fail(string text) { Console.Error.Write(text + NL); }

    static int Run(string[] args)
    {
        List<string> tokens = Tokenize(string.Join(" ", args.Select(Quote).ToArray()));
        if (tokens.Count == 0)
        {
            Fail("wmic (compatibilidade da Medusa): use \"wmic <apelido> get <propriedades>\". O modo interativo não é suportado.");
            return 1;
        }

        string ns = @"root\cimv2";
        int i = 0;
        // Chaves globais antes do apelido (/node, /namespace, /locale…).
        while (i < tokens.Count && tokens[i].StartsWith("/"))
        {
            string sw = tokens[i];
            string value = SwitchValue(sw);
            if (sw.StartsWith("/node", StringComparison.OrdinalIgnoreCase))
            {
                string node = value.Trim('"', '\'');
                if (node.Length > 0 && node != "." && !node.Equals("localhost", StringComparison.OrdinalIgnoreCase)
                    && !node.Equals(Environment.MachineName, StringComparison.OrdinalIgnoreCase))
                {
                    Fail("wmic (compatibilidade da Medusa): consultas a outros computadores (/node) não são suportadas.");
                    return 1;
                }
            }
            else if (sw.StartsWith("/namespace", StringComparison.OrdinalIgnoreCase))
            {
                ns = value.Trim('"', '\'').TrimStart('\\');
            }
            i++;
        }
        if (i >= tokens.Count) { Fail("wmic (compatibilidade da Medusa): falta o apelido ou a classe."); return 1; }

        string className;
        string first = tokens[i++];
        if (first.Equals("path", StringComparison.OrdinalIgnoreCase))
        {
            if (i >= tokens.Count) { Fail("wmic (compatibilidade da Medusa): falta a classe depois de \"path\"."); return 1; }
            className = tokens[i++];
        }
        else if (first.Equals("class", StringComparison.OrdinalIgnoreCase) || first.Equals("context", StringComparison.OrdinalIgnoreCase)
            || first.Equals("quit", StringComparison.OrdinalIgnoreCase) || first.Equals("exit", StringComparison.OrdinalIgnoreCase))
        {
            Fail("wmic (compatibilidade da Medusa): \"" + first + "\" não é suportado.");
            return 1;
        }
        else if (!Aliases.TryGetValue(first, out className))
        {
            Console.Error.Write(first + " - Alias not found." + NL);
            return 44135;
        }
        if (!IsIdentifier(className)) { Fail("Invalid class."); return 1; }

        // Condição: where <cond> | where(<cond>)
        string where = null;
        if (i < tokens.Count && tokens[i].StartsWith("where", StringComparison.OrdinalIgnoreCase))
        {
            string token = tokens[i++];
            string rest = token.Length > 5 ? token.Substring(5) : (i < tokens.Count ? tokens[i++] : "");
            where = Unwrap(rest);
        }

        // Verbo
        string verb = i < tokens.Count && !tokens[i].StartsWith("/") ? tokens[i++].ToLowerInvariant() : "list";
        if (verb == "call" || verb == "set" || verb == "create" || verb == "delete" || verb == "assoc")
        {
            Fail("wmic (compatibilidade da Medusa): só consultas de leitura são suportadas (\"" + verb + "\" altera o sistema).");
            return 1;
        }
        if (verb != "get" && verb != "list")
        {
            Fail("wmic (compatibilidade da Medusa): verbo \"" + verb + "\" não é suportado.");
            return 1;
        }

        List<string> wanted = new List<string>();
        string format = "table";
        bool listMode = verb == "list";
        string listKind = "full";
        for (; i < tokens.Count; i++)
        {
            string token = tokens[i];
            if (token.StartsWith("/"))
            {
                string lower = token.ToLowerInvariant();
                if (lower == "/value") format = "list";
                else if (lower.StartsWith("/format"))
                {
                    string f = SwitchValue(token).Trim('"', '\'').ToLowerInvariant();
                    if (f.StartsWith("list") || f == "value" || f == "textvaluelist") format = "list";
                    else if (f.StartsWith("csv")) format = "csv";
                    else format = "table";
                }
                continue;
            }
            if (listMode) { listKind = token.ToLowerInvariant(); continue; }
            foreach (string part in token.Split(','))
            {
                string name = part.Trim();
                if (name.Length == 0) continue;
                if (!IsIdentifier(name)) { Fail("Invalid GET Expression."); return 1; }
                wanted.Add(name);
            }
        }
        if (listMode && listKind == "brief" && Brief.ContainsKey(className)) wanted.AddRange(Brief[className]);

        string select = wanted.Count > 0 ? string.Join(",", wanted.Distinct(StringComparer.OrdinalIgnoreCase).ToArray()) : "*";
        string query = "SELECT " + select + " FROM " + className + (string.IsNullOrWhiteSpace(where) ? "" : " WHERE " + where);
        ManagementScope scope = new ManagementScope(@"\\.\" + ns);
        List<SortedDictionary<string, string>> rows = new List<SortedDictionary<string, string>>();
        using (ManagementObjectSearcher searcher = new ManagementObjectSearcher(scope, new ObjectQuery(query)))
        {
            foreach (ManagementBaseObject item in searcher.Get())
            {
                using (item)
                {
                    SortedDictionary<string, string> row = new SortedDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    foreach (PropertyData property in item.Properties)
                    {
                        if (wanted.Count > 0 && !wanted.Any(w => w.Equals(property.Name, StringComparison.OrdinalIgnoreCase))) continue;
                        row[property.Name] = Format(property.Value);
                    }
                    rows.Add(row);
                }
            }
        }
        if (rows.Count == 0)
        {
            Console.Error.Write("No Instance(s) Available." + NL);
            return 0;
        }
        // O wmic mostra as colunas em ordem alfabética, com o nome escrito como na classe.
        List<string> columns = rows[0].Keys.OrderBy(k => k, StringComparer.OrdinalIgnoreCase).ToList();
        StringBuilder output = new StringBuilder();
        if (format == "list")
        {
            foreach (SortedDictionary<string, string> row in rows)
            {
                output.Append(NL).Append(NL);
                foreach (string column in columns) output.Append(column).Append('=').Append(Get(row, column)).Append(NL);
            }
            output.Append(NL).Append(NL);
        }
        else if (format == "csv")
        {
            output.Append(NL).Append("Node,").Append(string.Join(",", columns.ToArray())).Append(NL);
            foreach (SortedDictionary<string, string> row in rows)
                output.Append(Environment.MachineName).Append(',').Append(string.Join(",", columns.Select(c => Get(row, c)).ToArray())).Append(NL);
        }
        else
        {
            Dictionary<string, int> widths = new Dictionary<string, int>();
            foreach (string column in columns)
                widths[column] = Math.Max(column.Length, rows.Max(r => Get(r, column).Length)) + 2;
            foreach (string column in columns) output.Append(column.PadRight(widths[column]));
            output.Append(NL);
            foreach (SortedDictionary<string, string> row in rows)
            {
                foreach (string column in columns) output.Append(Get(row, column).PadRight(widths[column]));
                output.Append(NL);
            }
            output.Append(NL);
        }
        Console.Out.Write(output.ToString());
        Console.Out.Flush();
        return 0;
    }

    static string Get(SortedDictionary<string, string> row, string column)
    {
        string value;
        return row.TryGetValue(column, out value) ? value : "";
    }

    static string Format(object value)
    {
        if (value == null) return "";
        if (value is bool) return (bool)value ? "TRUE" : "FALSE";
        if (value is string) return (string)value;
        Array array = value as Array;
        if (array != null)
        {
            List<string> parts = new List<string>();
            foreach (object item in array)
                parts.Add(item is string ? "\"" + item + "\"" : Format(item));
            return "{" + string.Join(",", parts.ToArray()) + "}";
        }
        IFormattable formattable = value as IFormattable;
        return formattable != null ? formattable.ToString(null, CultureInfo.InvariantCulture) : value.ToString();
    }

    static bool IsIdentifier(string text)
    {
        return text.Length > 0 && text.All(c => char.IsLetterOrDigit(c) || c == '_');
    }

    static string SwitchValue(string token)
    {
        int index = token.IndexOf(':');
        return index >= 0 ? token.Substring(index + 1) : "";
    }

    // Os argumentos chegam separados; os que tinham espaço voltam entre aspas para a análise abaixo.
    static string Quote(string arg)
    {
        return arg.IndexOfAny(new[] { ' ', '\t' }) >= 0 && !arg.StartsWith("\"") && !arg.StartsWith("(") ? "\"" + arg + "\"" : arg;
    }

    // Divide respeitando aspas e parênteses: where "name='a b.exe'" ou where(name="a b.exe").
    static List<string> Tokenize(string text)
    {
        List<string> tokens = new List<string>();
        StringBuilder current = new StringBuilder();
        char quote = '\0';
        int depth = 0;
        foreach (char c in text)
        {
            if (quote != '\0') { current.Append(c); if (c == quote) quote = '\0'; continue; }
            if (c == '"' || c == '\'') { quote = c; current.Append(c); continue; }
            if (c == '(') depth++;
            if (c == ')') depth = Math.Max(0, depth - 1);
            if ((c == ' ' || c == '\t') && depth == 0)
            {
                if (current.Length > 0) { tokens.Add(current.ToString()); current.Clear(); }
                continue;
            }
            current.Append(c);
        }
        if (current.Length > 0) tokens.Add(current.ToString());
        return tokens;
    }

    // where(cond) / where "cond" → cond (as aspas internas são da própria WQL).
    static string Unwrap(string text)
    {
        string value = text.Trim();
        if (value.StartsWith("(") && value.EndsWith(")")) value = value.Substring(1, value.Length - 2).Trim();
        if (value.Length >= 2 && value[0] == '"' && value[value.Length - 1] == '"') value = value.Substring(1, value.Length - 2);
        return value;
    }
}
