// A Medusa — abre um jogo com a pasta de trabalho e o PATH da camada de compatibilidade.
//
// Quando o jogo está marcado para rodar como administrador, o Windows abre um processo elevado
// novo, que NÃO herda o ambiente da Medusa: a pasta dos substitutos (ex.: wmic.exe) sumia do PATH e
// o jogo começava em C:\Windows\System32. A Medusa então abre ESTE programa como administrador (o
// Windows pede a permissão, como já pediria para o jogo); ele monta o PATH, entra na pasta do jogo e
// abre o jogo, que herda tudo. Não altera nada no sistema nem nos arquivos do jogo.
//
// Uso: medusa-run.exe --path <pasta para o início do PATH> --cwd <pasta do jogo> -- <jogo.exe> [argumentos…]
// Compilar: tools\36-compilar-wmic.cmd. Licença: MIT, como o resto da Medusa.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Windows.Forms;

[assembly: AssemblyTitle("Medusa — abrir jogo")]
[assembly: AssemblyProduct("Medusa")]
[assembly: AssemblyDescription("Abre o jogo com os ajustes de compatibilidade da Medusa")]

static class MedusaRun
{
    [STAThread]
    static int Main(string[] args)
    {
        string prepend = null, cwd = null;
        int i = 0;
        for (; i < args.Length; i++)
        {
            if (args[i] == "--") { i++; break; }
            if (args[i] == "--path" && i + 1 < args.Length) prepend = args[++i];
            else if (args[i] == "--cwd" && i + 1 < args.Length) cwd = args[++i];
        }
        if (i >= args.Length)
        {
            MessageBox.Show("Uso: medusa-run --path <pasta> --cwd <pasta> -- <jogo.exe> [argumentos]", "Medusa");
            return 2;
        }
        string exe = args[i];
        string arguments = string.Join(" ", args.Skip(i + 1).Select(Quote).ToArray());
        try
        {
            ProcessStartInfo start = new ProcessStartInfo(exe, arguments);
            start.UseShellExecute = false;
            start.WorkingDirectory = string.IsNullOrEmpty(cwd) ? System.IO.Path.GetDirectoryName(exe) : cwd;
            if (!string.IsNullOrEmpty(prepend))
            {
                string current = Environment.GetEnvironmentVariable("PATH") ?? "";
                start.EnvironmentVariables["PATH"] = prepend + ";" + current.TrimEnd(';');
            }
            using (Process.Start(start)) { }
            return 0;
        }
        catch (Exception error)
        {
            MessageBox.Show("Não foi possível abrir o jogo:\n" + exe + "\n\n" + error.Message, "Medusa", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return 1;
        }
    }

    // Mesmas regras do Windows (CommandLineToArgvW) para repassar os argumentos sem mudar nada.
    static string Quote(string arg)
    {
        if (arg.Length > 0 && arg.IndexOfAny(new[] { ' ', '\t', '"' }) < 0) return arg;
        StringBuilder quoted = new StringBuilder("\"");
        int backslashes = 0;
        foreach (char c in arg)
        {
            if (c == '\\') { backslashes++; continue; }
            if (c == '"') { quoted.Append('\\', backslashes * 2 + 1).Append('"'); backslashes = 0; continue; }
            quoted.Append('\\', backslashes).Append(c);
            backslashes = 0;
        }
        quoted.Append('\\', backslashes * 2).Append('"');
        return quoted.ToString();
    }
}
