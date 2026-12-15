// A Medusa — instalador online (baixa a versão mais nova e monta a pasta portátil).
//
// Compilar (Windows, sem instalar nada): tools\41-compilar-downloader.cmd
//   csc /target:winexe /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll
//       /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll medusa-downloader.cs
//
// De onde baixa: um "medusa-latest.json" publicado junto das versões, por exemplo
//   { "app": "Medusa", "versao": "4.0.0", "arquivo": "Medusa-4.0.0-portatil.zip",
//     "tamanho": 123, "sha256": "…", "executavel": "Medusa.exe" }
// O endereço desse arquivo vem, nesta ordem: --fonte <url>  |  medusa-downloader.ini (fonte=…) ao lado
// do instalador  |  o campo "Endereço das versões" da janela. Aceita https:// (ou http:// só para
// localhost) e file:/// (pasta local ou da rede).
//
// Segurança: o pacote só é instalado se o SHA-256 bater com o do medusa-latest.json. A pasta escolhida
// só é limpa se já for uma instalação da Medusa (tem medusa-versao.txt); a subpasta "dados" (biblioteca,
// configurações, conquistas…) nunca é apagada. Pasta com outros arquivos → instala em "<pasta>\Medusa".
// Não envia nada sobre o PC; o único pedido é o download (identificação genérica de navegador).
//
// Modo sem janela (para testes/scripts):
//   medusa-downloader.exe --silencioso --pasta "C:\Jogos\Medusa" --fonte "https://…/medusa-latest.json"
//                         [--sem-atalho] [--nao-abrir] [--log arquivo.txt]

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

[assembly: AssemblyTitle("Medusa — instalador")]
[assembly: AssemblyProduct("Medusa")]
[assembly: AssemblyDescription("Baixa a Medusa e monta a pasta portátil")]
[assembly: AssemblyVersion("1.0.0.0")]

namespace MedusaDownloader
{
    class Manifest
    {
        public string Versao;
        public Uri Pacote;
        public long Tamanho;
        public string Sha256;
        public string Executavel;
    }

    class Installer
    {
        public Action<string> Status = delegate { };
        public Action<int> Progress = delegate { };
        const string UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

        static Uri CheckUri(string raw)
        {
            Uri uri;
            if (!Uri.TryCreate((raw ?? "").Trim(), UriKind.Absolute, out uri))
            {
                // Caminho de pasta/arquivo comum → file:///
                string p = (raw ?? "").Trim().Trim('"');
                if (p.Length > 0 && (File.Exists(p) || Directory.Exists(p)))
                {
                    if (Directory.Exists(p)) p = Path.Combine(p, "medusa-latest.json");
                    return new Uri(Path.GetFullPath(p));
                }
                throw new Exception("Endereço das versões inválido.");
            }
            if (uri.Scheme == Uri.UriSchemeHttps || uri.Scheme == Uri.UriSchemeFile) return uri;
            if (uri.Scheme == Uri.UriSchemeHttp && (uri.IsLoopback)) return uri;
            throw new Exception("Use um endereço https:// (ou um arquivo/pasta local) para baixar com segurança.");
        }

        static WebResponse Open(Uri uri)
        {
            WebRequest req = WebRequest.Create(uri);
            HttpWebRequest http = req as HttpWebRequest;
            if (http != null)
            {
                http.UserAgent = UA;
                http.AllowAutoRedirect = true;
                http.Timeout = 30000;
                http.ReadWriteTimeout = 60000;
            }
            return req.GetResponse();
        }

        public Manifest ReadManifest(string fonte)
        {
            Uri uri = CheckUri(fonte);
            Status("Procurando a versão mais nova…");
            string json;
            using (WebResponse res = Open(uri))
            using (StreamReader sr = new StreamReader(res.GetResponseStream(), Encoding.UTF8))
                json = sr.ReadToEnd();
            Dictionary<string, object> d = new JavaScriptSerializer().Deserialize<Dictionary<string, object>>(json);
            Func<string, string> s = k => d.ContainsKey(k) && d[k] != null ? Convert.ToString(d[k]) : null;
            Manifest m = new Manifest();
            m.Versao = s("versao");
            m.Sha256 = (s("sha256") ?? "").Trim().ToLowerInvariant();
            m.Executavel = s("executavel") ?? "Medusa.exe";
            long t; long.TryParse(s("tamanho") ?? "0", out t); m.Tamanho = t;
            if (string.IsNullOrEmpty(m.Versao) || string.IsNullOrEmpty(s("arquivo")) || m.Sha256.Length != 64)
                throw new Exception("O medusa-latest.json está incompleto (versao, arquivo e sha256 são obrigatórios).");
            if (m.Executavel.IndexOfAny(new[] { '\\', '/', ':' }) >= 0) throw new Exception("Nome de executável inválido no medusa-latest.json.");
            m.Pacote = CheckUri(new Uri(uri, s("arquivo")).AbsoluteUri);
            return m;
        }

        /// Pasta final: a escolhida, ou "<escolhida>\Medusa" se ela tiver outros arquivos.
        public static string ResolveFolder(string chosen)
        {
            string full = Path.GetFullPath(chosen.Trim().Trim('"'));
            if (!Directory.Exists(full)) return full;
            if (File.Exists(Path.Combine(full, "medusa-versao.txt"))) return full;
            if (Directory.GetFileSystemEntries(full).Length == 0) return full;
            return Path.Combine(full, "Medusa");
        }

        public static string InstalledVersion(string folder)
        {
            try { return File.ReadAllText(Path.Combine(folder, "medusa-versao.txt")).Trim(); } catch { return null; }
        }

        static void EnsureNotRunning(string folder)
        {
            string prefix = folder.TrimEnd('\\') + "\\";
            foreach (Process p in Process.GetProcesses())
            {
                try
                {
                    string f = p.MainModule.FileName;
                    if (f.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                        throw new Exception("A Medusa desta pasta está aberta. Feche-a (também na bandeja, perto do relógio) e tente de novo.");
                }
                catch (Exception e) { if (e.Message.StartsWith("A Medusa")) throw; }
            }
        }

        string Download(Manifest m)
        {
            string tmp = Path.Combine(Path.GetTempPath(), "medusa-" + m.Versao + "-portatil.zip.part");
            Status("Baixando a Medusa " + m.Versao + "…");
            using (WebResponse res = Open(m.Pacote))
            using (Stream input = res.GetResponseStream())
            using (FileStream output = new FileStream(tmp, FileMode.Create, FileAccess.Write))
            using (SHA256 sha = SHA256.Create())
            {
                long total = res.ContentLength > 0 ? res.ContentLength : m.Tamanho;
                byte[] buf = new byte[1 << 16];
                long done = 0; int n; int last = -1;
                while ((n = input.Read(buf, 0, buf.Length)) > 0)
                {
                    output.Write(buf, 0, n);
                    sha.TransformBlock(buf, 0, n, null, 0);
                    done += n;
                    if (total > 0)
                    {
                        int pct = (int)(done * 100 / total);
                        if (pct != last) { last = pct; Progress(Math.Min(pct, 100)); Status(string.Format("Baixando a Medusa {0}… {1:0.0} de {2:0.0} MB", m.Versao, done / 1048576.0, total / 1048576.0)); }
                    }
                }
                sha.TransformFinalBlock(new byte[0], 0, 0);
                string hex = BitConverter.ToString(sha.Hash).Replace("-", "").ToLowerInvariant();
                output.Close();
                if (hex != m.Sha256)
                {
                    try { File.Delete(tmp); } catch { }
                    throw new Exception("O arquivo baixado não confere (SHA-256 diferente). Nada foi instalado.");
                }
            }
            return tmp;
        }

        /// Instala. Devolve o caminho do executável.
        public string Install(Manifest m, string chosenFolder, bool shortcut)
        {
            string folder = ResolveFolder(chosenFolder);
            bool upgrade = File.Exists(Path.Combine(folder, "medusa-versao.txt"));
            if (upgrade) EnsureNotRunning(folder);

            string zip = Download(m);
            Progress(100);
            Status("Conferido. Instalando…");

            string staging = folder + ".instalando";
            if (Directory.Exists(staging)) Directory.Delete(staging, true);
            ZipFile.ExtractToDirectory(zip, staging);
            if (!File.Exists(Path.Combine(staging, m.Executavel)))
            {
                Directory.Delete(staging, true);
                throw new Exception("O pacote não tem " + m.Executavel + ". Nada foi alterado.");
            }

            Directory.CreateDirectory(folder);
            if (upgrade)
            {
                // Remove só os arquivos do programa; "dados" (tudo do usuário) fica.
                foreach (string e in Directory.GetFileSystemEntries(folder))
                {
                    string name = Path.GetFileName(e);
                    if (name.Equals("dados", StringComparison.OrdinalIgnoreCase)) continue;
                    if (Directory.Exists(e)) Directory.Delete(e, true); else File.Delete(e);
                }
            }
            foreach (string e in Directory.GetFileSystemEntries(staging))
            {
                string name = Path.GetFileName(e);
                if (name.Equals("dados", StringComparison.OrdinalIgnoreCase)) continue;
                string dest = Path.Combine(folder, name);
                if (Directory.Exists(e)) Directory.Move(e, dest); else File.Move(e, dest);
            }
            Directory.Delete(staging, true);
            try { File.Delete(zip); } catch { }

            Directory.CreateDirectory(Path.Combine(folder, "dados"));
            File.WriteAllText(Path.Combine(folder, "medusa-portatil.txt"),
                "Medusa em modo portátil: biblioteca, configurações, conquistas e perfil ficam na pasta \"dados\".\r\n" +
                "Apagar este arquivo faz a Medusa voltar a usar a pasta de dados do Windows (%APPDATA%).\r\n", new UTF8Encoding(true));
            File.WriteAllText(Path.Combine(folder, "medusa-versao.txt"), m.Versao);

            string exe = Path.Combine(folder, m.Executavel);
            if (shortcut) CreateShortcut(exe);
            Status("A Medusa " + m.Versao + " foi instalada em " + folder);
            return exe;
        }

        static void CreateShortcut(string exe)
        {
            try
            {
                string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
                Type t = Type.GetTypeFromProgID("WScript.Shell");
                object shell = Activator.CreateInstance(t);
                object lnk = t.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { Path.Combine(desktop, "Medusa.lnk") });
                Type lt = lnk.GetType();
                lt.InvokeMember("TargetPath", BindingFlags.SetProperty, null, lnk, new object[] { exe });
                lt.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, lnk, new object[] { Path.GetDirectoryName(exe) });
                lt.InvokeMember("IconLocation", BindingFlags.SetProperty, null, lnk, new object[] { exe + ",0" });
                lt.InvokeMember("Description", BindingFlags.SetProperty, null, lnk, new object[] { "Medusa" });
                lt.InvokeMember("Save", BindingFlags.InvokeMethod, null, lnk, null);
            }
            catch { /* atalho é opcional */ }
        }
    }

    class MainForm : Form
    {
        readonly TextBox folderBox = new TextBox();
        readonly TextBox sourceBox = new TextBox();
        readonly CheckBox shortcutBox = new CheckBox();
        readonly CheckBox openBox = new CheckBox();
        readonly ProgressBar bar = new ProgressBar();
        readonly Label status = new Label();
        readonly Button go = new Button();
        readonly Button browse = new Button();

        static readonly Color Bg = Color.FromArgb(12, 16, 14), Fg = Color.FromArgb(226, 240, 234),
            Muted = Color.FromArgb(150, 170, 162), Field = Color.FromArgb(24, 31, 28), Accent = Color.FromArgb(34, 196, 143);

        public MainForm(string fonte, string pasta)
        {
            Text = "Medusa — instalador";
            Font = new Font("Segoe UI", 9.5f);
            BackColor = Bg; ForeColor = Fg;
            FormBorderStyle = FormBorderStyle.FixedDialog; MaximizeBox = false;
            ClientSize = new Size(560, 330);
            StartPosition = FormStartPosition.CenterScreen;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

            Label title = new Label { Text = "Medusa", Font = new Font("Segoe UI Semibold", 20f), AutoSize = true, Location = new Point(24, 16), ForeColor = Fg };
            Label sub = new Label { Text = "Baixa a versão mais nova e monta a Medusa numa pasta portátil.", AutoSize = true, Location = new Point(27, 56), ForeColor = Muted };

            Label lf = new Label { Text = "Pasta da Medusa", AutoSize = true, Location = new Point(27, 92), ForeColor = Muted };
            folderBox.SetBounds(27, 112, 410, 26); Style(folderBox);
            folderBox.Text = pasta;
            browse.Text = "Escolher…"; browse.SetBounds(445, 110, 88, 28); StyleButton(browse, false);
            browse.Click += delegate
            {
                using (FolderBrowserDialog d = new FolderBrowserDialog { Description = "Onde a Medusa deve ficar?", ShowNewFolderButton = true })
                    if (d.ShowDialog(this) == DialogResult.OK) folderBox.Text = Installer.ResolveFolder(d.SelectedPath);
            };

            Label ls = new Label { Text = "Endereço das versões (medusa-latest.json)", AutoSize = true, Location = new Point(27, 146), ForeColor = Muted };
            sourceBox.SetBounds(27, 166, 506, 26); Style(sourceBox);
            sourceBox.Text = fonte;

            shortcutBox.Text = "Criar atalho na Área de Trabalho"; shortcutBox.Checked = true; shortcutBox.AutoSize = true; shortcutBox.Location = new Point(27, 202);
            openBox.Text = "Abrir a Medusa ao terminar"; openBox.Checked = true; openBox.AutoSize = true; openBox.Location = new Point(290, 202);

            bar.SetBounds(27, 238, 506, 8);
            status.SetBounds(27, 252, 506, 36); status.ForeColor = Muted;
            status.Text = "A pasta \"dados\" dentro dela guarda biblioteca, conquistas e configurações.";

            go.Text = "Baixar e instalar"; go.SetBounds(383, 288, 150, 32); StyleButton(go, true);
            go.Click += delegate { Start(); };
            AcceptButton = go;

            Controls.AddRange(new Control[] { title, sub, lf, folderBox, browse, ls, sourceBox, shortcutBox, openBox, bar, status, go });
        }

        void Style(TextBox t) { t.BackColor = Field; t.ForeColor = Fg; t.BorderStyle = BorderStyle.FixedSingle; }
        void StyleButton(Button b, bool primary)
        {
            b.FlatStyle = FlatStyle.Flat; b.FlatAppearance.BorderColor = primary ? Accent : Color.FromArgb(60, 74, 68);
            b.BackColor = primary ? Accent : Field; b.ForeColor = primary ? Color.FromArgb(4, 16, 12) : Fg;
            if (primary) b.Font = new Font("Segoe UI Semibold", 9.5f);
        }

        void UI(Action a) { if (IsHandleCreated) BeginInvoke(a); }

        bool finished;

        void Start()
        {
            if (finished) { Close(); return; }
            string fonte = sourceBox.Text, pasta = folderBox.Text;
            bool shortcut = shortcutBox.Checked, open = openBox.Checked;
            if (string.IsNullOrWhiteSpace(pasta)) { status.Text = "Escolha a pasta da Medusa."; return; }
            if (string.IsNullOrWhiteSpace(fonte)) { status.Text = "Informe o endereço das versões (medusa-latest.json)."; return; }
            go.Enabled = browse.Enabled = folderBox.Enabled = sourceBox.Enabled = false;
            bar.Value = 0;
            Installer inst = new Installer();
            inst.Status = s => UI(() => status.Text = s);
            inst.Progress = p => UI(() => bar.Value = Math.Max(0, Math.Min(100, p)));
            new Thread(() =>
            {
                try
                {
                    Manifest m = inst.ReadManifest(fonte);
                    string folder = Installer.ResolveFolder(pasta);
                    string current = Installer.InstalledVersion(folder);
                    string exe;
                    if (current == m.Versao && File.Exists(Path.Combine(folder, m.Executavel)))
                    {
                        exe = Path.Combine(folder, m.Executavel);
                        UI(() => { status.Text = "A Medusa " + m.Versao + " já está instalada e atualizada em " + folder; bar.Value = 100; });
                    }
                    else exe = inst.Install(m, pasta, shortcut);
                    UI(() =>
                    {
                        go.Text = "Fechar"; go.Enabled = true; finished = true;
                        if (open) { try { Process.Start(new ProcessStartInfo(exe) { WorkingDirectory = Path.GetDirectoryName(exe) }); } catch { } }
                    });
                }
                catch (Exception e)
                {
                    string msg = e is WebException ? "Não foi possível baixar: " + e.Message : e.Message;
                    UI(() => { status.Text = msg; go.Enabled = browse.Enabled = folderBox.Enabled = sourceBox.Enabled = true; });
                }
            }) { IsBackground = true }.Start();
        }
    }

    static class Program
    {
        static string Arg(string[] a, string name)
        {
            for (int i = 0; i < a.Length - 1; i++) if (a[i].Equals(name, StringComparison.OrdinalIgnoreCase)) return a[i + 1];
            return null;
        }
        static bool Flag(string[] a, string name) { return Array.Exists(a, x => x.Equals(name, StringComparison.OrdinalIgnoreCase)); }

        static string IniSource()
        {
            try
            {
                string ini = Path.Combine(Path.GetDirectoryName(Application.ExecutablePath), "medusa-downloader.ini");
                foreach (string line in File.ReadAllLines(ini))
                {
                    string l = line.Trim();
                    if (l.StartsWith("fonte=", StringComparison.OrdinalIgnoreCase)) return l.Substring(6).Trim();
                }
            }
            catch { }
            return "";
        }

        [STAThread]
        static int Main(string[] args)
        {
            ServicePointManager.SecurityProtocol = (SecurityProtocolType)3072; // TLS 1.2
            string fonte = Arg(args, "--fonte") ?? IniSource();
            string pasta = Arg(args, "--pasta") ??
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Medusa");

            if (Flag(args, "--silencioso"))
            {
                string log = Arg(args, "--log");
                Action<string> write = s => { if (log != null) File.AppendAllText(log, DateTime.Now.ToString("HH:mm:ss ") + s + "\r\n", Encoding.UTF8); };
                try
                {
                    Installer inst = new Installer();
                    inst.Status = write;
                    Manifest m = inst.ReadManifest(fonte);
                    write("manifesto: versao " + m.Versao + ", pacote " + m.Pacote + ", sha256 " + m.Sha256);
                    string exe = inst.Install(m, pasta, !Flag(args, "--sem-atalho"));
                    write("OK " + exe);
                    if (!Flag(args, "--nao-abrir")) Process.Start(new ProcessStartInfo(exe) { WorkingDirectory = Path.GetDirectoryName(exe) });
                    return 0;
                }
                catch (Exception e) { write("ERRO " + e.Message); return 1; }
            }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new MainForm(fonte, pasta));
            return 0;
        }
    }
}
