// A Medusa — Assistente do Google Drive: lógica (sem interface).
//
// Este arquivo tem tudo o que não depende das janelas: geração do ID do projeto, leitura e
// validação da chave do Google, localização da Medusa e do rclone.conf, conferência da chave no
// Google, conexão pelo Rclone e tradução dos erros. A interface fica em Assistente.UI.cs.
//
// Compilar: assistente\compilar-assistente.cmd (usa o csc do .NET Framework 4, que vem no Windows).
// O código é C# 5 de propósito (é o que esse csc entende).

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

namespace MedusaAssistente
{
    // ------------------------------------------------------------------------------------------
    // ID do projeto no Google Cloud
    // ------------------------------------------------------------------------------------------

    /// <summary>
    /// ID do projeto do Google Cloud gerado com o gerador criptográfico do Windows
    /// (RNGCryptoServiceProvider), sem viés: o alfabeto tem 32 símbolos, então cada byte & 31 tem
    /// a mesma chance de cair em qualquer símbolo. 8 símbolos = 40 bits (cerca de 1 trilhão de
    /// combinações): imprevisível e sem colisões na prática. Antes o ID vinha de um gerador comum
    /// (previsível pelo relógio), o que permitia adivinhar ou repetir IDs.
    ///
    /// Regras do Google para o ID: 6 a 30 caracteres, letras minúsculas, números e hífens,
    /// começando com letra e sem terminar em hífen.
    /// </summary>
    public static class ProjectId
    {
        public const string Prefix = "medusa-saves-";
        public const int RandomLength = 8;
        // Sem "l", "o", "0" e "1" (fáceis de confundir ao digitar): 24 letras + 8 dígitos = 32.
        public const string Alphabet = "abcdefghijkmnpqrstuvwxyz23456789";
        static readonly Regex Valid = new Regex("^[a-z][a-z0-9-]{4,28}[a-z0-9]$");
        // O Google recusa IDs com estas palavras (docs.cloud.google.com/resource-manager, "Creating projects").
        static readonly string[] Restricted = { "google", "ssl", "null", "undefined" };

        public static string New()
        {
            if (Alphabet.Length != 32) throw new InvalidOperationException("alfabeto do ID precisa ter 32 símbolos");
            byte[] bytes = new byte[RandomLength];
            using (RNGCryptoServiceProvider rng = new RNGCryptoServiceProvider()) rng.GetBytes(bytes);
            StringBuilder sb = new StringBuilder(Prefix);
            for (int i = 0; i < bytes.Length; i++) sb.Append(Alphabet[bytes[i] & 31]);
            Array.Clear(bytes, 0, bytes.Length);
            string id = sb.ToString();
            if (!IsValid(id)) throw new InvalidOperationException("ID gerado fora do formato do Google: " + id);
            return id;
        }

        /// <summary>null = ID aceito pelo Google; senão, o motivo em português.</summary>
        public static string Problem(string id)
        {
            id = id ?? "";
            if (id.Length == 0) return "Escreva o ID do projeto.";
            if (id.Length < 6 || id.Length > 30) return "O ID do projeto precisa ter de 6 a 30 caracteres.";
            if (id != id.Trim()) return "Tire os espaços do ID do projeto.";
            if (!char.IsLetter(id[0]) || id[0] > 'z' || id[0] < 'a') return "O ID do projeto precisa começar com uma letra minúscula.";
            if (id.EndsWith("-")) return "O ID do projeto não pode terminar com hífen.";
            if (!Valid.IsMatch(id)) return "Use só letras minúsculas, números e hífens no ID do projeto.";
            foreach (string word in Restricted)
                if (id.Contains(word)) return "O Google não aceita “" + word + "” dentro do ID do projeto.";
            return null;
        }

        /// <summary>
        /// Aceita o ID puro ou o endereço de uma página do Google Cloud (…?project=meu-id): é o jeito
        /// mais seguro de saber qual ID o Google usou de verdade.
        /// </summary>
        public static string FromText(string text)
        {
            string t = (text ?? "").Trim().Trim('"', '\'', '`').Trim();
            Match m = Regex.Match(t, @"[?&]project=([^&#\s]+)");
            if (m.Success) { try { return Uri.UnescapeDataString(m.Groups[1].Value); } catch { return m.Groups[1].Value; } }
            return t;
        }

        public static bool IsValid(string id) { return Problem(id) == null; }
    }

    // ------------------------------------------------------------------------------------------
    // Progresso (para continuar depois com o MESMO projeto)
    // ------------------------------------------------------------------------------------------

    /// <summary>
    /// O ID do projeto e o passo em que a pessoa parou. Antes, o ID era sorteado de novo a cada
    /// abertura: quem fechava no meio voltava com links apontando para um projeto que não existe.
    /// Só guarda o ID, o passo e datas — nunca a chave, o e-mail ou a autorização.
    /// </summary>
    public class SavedProgress
    {
        public const string FileName = "assistente-drive.json";
        public string ProjectId;
        public int Step;
        public bool Published;
        public bool Done;
        public DateTime StartedUtc;

        /// <summary>Medusa portátil: junto dos dados dela. Senão: %LOCALAPPDATA%\Medusa.</summary>
        public static string PathFor(MedusaInstall m)
        {
            if (m != null && m.Portable) return Path.Combine(m.DataLibre, FileName);
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Medusa", FileName);
        }

        /// <summary>null = não há progresso que sirva (arquivo ausente, quebrado ou com ID inválido).</summary>
        public static SavedProgress Load(string file)
        {
            try
            {
                if (!File.Exists(file)) return null;
                Dictionary<string, object> d = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(file, Encoding.UTF8)) as Dictionary<string, object>;
                if (d == null) return null;
                SavedProgress p = new SavedProgress();
                object v;
                if (d.TryGetValue("projeto", out v)) p.ProjectId = v as string;
                if (!MedusaAssistente.ProjectId.IsValid(p.ProjectId)) return null;
                if (d.TryGetValue("passo", out v) && v is int) p.Step = Math.Max(1, Math.Min(7, (int)v));
                else p.Step = 1;
                p.Published = d.TryGetValue("publicado", out v) && v is bool && (bool)v;
                p.Done = d.TryGetValue("concluido", out v) && v is bool && (bool)v;
                DateTime when;
                if (d.TryGetValue("inicio", out v) && DateTime.TryParse(v as string, System.Globalization.CultureInfo.InvariantCulture,
                    System.Globalization.DateTimeStyles.AdjustToUniversal | System.Globalization.DateTimeStyles.AssumeUniversal, out when)) p.StartedUtc = when;
                else p.StartedUtc = File.GetLastWriteTimeUtc(file);
                return p;
            }
            catch { return null; }
        }

        public bool Save(string file)
        {
            try
            {
                Dictionary<string, object> d = new Dictionary<string, object>();
                d["versao"] = 1;
                d["projeto"] = ProjectId;
                d["passo"] = Step;
                d["publicado"] = Published;
                d["concluido"] = Done;
                d["inicio"] = StartedUtc.ToString("o", System.Globalization.CultureInfo.InvariantCulture);
                SafeFile.Write(file, new JavaScriptSerializer().Serialize(d));
                return true;
            }
            catch { return false; }
        }
    }

    public static class SafeFile
    {
        /// <summary>Grava num arquivo ao lado e só então troca: nunca fica pela metade.</summary>
        public static void Write(string file, string text)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            string temp = file + "." + Guid.NewGuid().ToString("N").Substring(0, 8) + ".tmp";
            try
            {
                File.WriteAllText(temp, text, new UTF8Encoding(false));
                if (File.Exists(file)) File.Replace(temp, file, null, true);
                else File.Move(temp, file);
            }
            finally { if (File.Exists(temp)) { try { File.Delete(temp); } catch { } } }
        }

        /// <summary>Lê mesmo com a Medusa ou o Rclone com o arquivo aberto, com algumas tentativas.</summary>
        public static string Read(string file)
        {
            for (int attempt = 0; ; attempt++)
            {
                try
                {
                    using (FileStream f = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                    using (StreamReader r = new StreamReader(f, Encoding.UTF8, true)) return r.ReadToEnd();
                }
                catch (FileNotFoundException) { throw; }
                catch (DirectoryNotFoundException) { throw; }
                catch (IOException) { if (attempt >= 4) throw; Thread.Sleep(150); }
            }
        }
    }

    // ------------------------------------------------------------------------------------------
    // Chave do Google (Client ID + Client Secret, tipo "App para computador")
    // ------------------------------------------------------------------------------------------

    public class GoogleKey
    {
        public string ClientId;
        public string ClientSecret;
        public string ProjectId;
        public string SourceFile;   // arquivo de onde a chave foi lida (null = digitada)

        public static readonly Regex IdFormat = new Regex(@"^\d+-[A-Za-z0-9_-]+\.apps\.googleusercontent\.com$");
        public static readonly Regex SecretFormat = new Regex(@"^[A-Za-z0-9_-]{10,}$");

        /// <summary>Confere os dois campos. null = tudo certo; senão, a explicação.</summary>
        public static string Check(string id, string secret)
        {
            id = (id ?? "").Trim();
            secret = (secret ?? "").Trim();
            if (id.Length == 0) return "Falta o Client ID.";
            if (secret.Length == 0) return "Falta o Client Secret.";
            if (id.StartsWith("GOCSPX-")) return "O que está no campo Client ID parece ser o Client Secret. Troque os dois de lugar.";
            if (secret.EndsWith(".apps.googleusercontent.com")) return "O que está no campo Client Secret parece ser o Client ID. Troque os dois de lugar.";
            if (!IdFormat.IsMatch(id)) return "O Client ID não está no formato esperado (números-letras.apps.googleusercontent.com).";
            if (!SecretFormat.IsMatch(secret)) return "O Client Secret não está no formato esperado. Copie exatamente como o Google mostra, sem espaços.";
            return null;
        }

        public static GoogleKey FromFields(string id, string secret)
        {
            string problem = Check(id, secret);
            if (problem != null) throw new KeyException(problem);
            GoogleKey k = new GoogleKey();
            k.ClientId = id.Trim();
            k.ClientSecret = secret.Trim();
            return k;
        }

        /// <summary>Lê o JSON baixado do Google (client_secret_….json) ou o salvo por este assistente.</summary>
        public static GoogleKey FromJson(string json, string sourceFile)
        {
            Dictionary<string, object> root;
            try { root = new JavaScriptSerializer().DeserializeObject(json ?? "") as Dictionary<string, object>; }
            catch { throw new KeyException("O arquivo não é um JSON válido."); }
            if (root == null) throw new KeyException("O arquivo não é um JSON válido.");
            if (root.ContainsKey("web"))
                throw new KeyException("Esta chave é do tipo “Aplicativo da Web”. No Google, crie outra do tipo “App para computador” (Desktop app).");
            if (!root.ContainsKey("installed"))
            {
                if (root.ContainsKey("client_id")) throw new KeyException("Este arquivo não contém uma chave do Google (falta “installed”).");
                throw new KeyException("Este arquivo não contém uma chave do Google.");
            }
            Dictionary<string, object> inst = root["installed"] as Dictionary<string, object>;
            if (inst == null) throw new KeyException("Este arquivo não contém uma chave do Google.");
            string id = Str(inst, "client_id");
            string secret = Str(inst, "client_secret");
            if (string.IsNullOrEmpty(id)) throw new KeyException("Este arquivo não contém uma chave do Google.");
            if (string.IsNullOrEmpty(secret)) throw new KeyException("O arquivo não traz o Client Secret. Baixe o JSON na janela que aparece logo depois de criar a chave.");
            GoogleKey k = FromFields(id, secret);
            k.ProjectId = Str(inst, "project_id");
            k.SourceFile = sourceFile;
            return k;
        }

        public static GoogleKey FromFile(string path)
        {
            FileInfo info = new FileInfo(path);
            if (!info.Exists) throw new KeyException("Arquivo não encontrado.");
            if (info.Length > 64 * 1024) throw new KeyException("Este arquivo é grande demais para ser uma chave do Google.");
            string text;
            try { text = File.ReadAllText(path, Encoding.UTF8); }
            catch (Exception e) { throw new KeyException("Não foi possível ler o arquivo: " + e.Message); }
            return FromJson(text, path);
        }

        /// <summary>Mesmo formato do arquivo do Google (a Medusa e este assistente leem os dois).</summary>
        public string ToJson()
        {
            Dictionary<string, object> inst = new Dictionary<string, object>();
            inst["client_id"] = ClientId;
            if (!string.IsNullOrEmpty(ProjectId)) inst["project_id"] = ProjectId;
            inst["auth_uri"] = "https://accounts.google.com/o/oauth2/auth";
            inst["token_uri"] = "https://oauth2.googleapis.com/token";
            inst["client_secret"] = ClientSecret;
            inst["redirect_uris"] = new string[] { "http://localhost" };
            Dictionary<string, object> root = new Dictionary<string, object>();
            root["installed"] = inst;
            return new JavaScriptSerializer().Serialize(root);
        }

        static string Str(Dictionary<string, object> d, string key)
        {
            object v;
            return d.TryGetValue(key, out v) && v != null ? Convert.ToString(v).Trim() : null;
        }
    }

    public class KeyException : Exception
    {
        public KeyException(string message) : base(message) { }
    }

    // ------------------------------------------------------------------------------------------
    // Arquivos da chave nos Downloads
    // ------------------------------------------------------------------------------------------

    public static class KeyFiles
    {
        [DllImport("shell32.dll")]
        static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid id, uint flags, IntPtr token, out IntPtr path);

        public static string Downloads()
        {
            try
            {
                IntPtr p;
                if (SHGetKnownFolderPath(new Guid("374DE290-123F-4565-9164-39C4925E467B"), 0, IntPtr.Zero, out p) == 0)
                {
                    string s = Marshal.PtrToStringUni(p);
                    Marshal.FreeCoTaskMem(p);
                    if (!string.IsNullOrEmpty(s)) return s;
                }
            }
            catch { }
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
        }

        public static GoogleKey NewestDownloaded(string folder, DateTime since) { return NewestDownloaded(folder, since, null, since); }

        /// <summary>
        /// O client_secret*.json da pasta baixado depois de "since", já validado. A chave do projeto que
        /// está sendo configurado tem preferência; de outro projeto, só vale a baixada depois de "sinceAny"
        /// (nesta sessão), para não pegar uma chave antiga de outra coisa.
        /// </summary>
        public static GoogleKey NewestDownloaded(string folder, DateTime since, string project, DateTime sinceAny)
        {
            if (!Directory.Exists(folder)) return null;
            List<FileInfo> files = new List<FileInfo>();
            try
            {
                foreach (string f in Directory.GetFiles(folder, "client_secret*.json"))
                {
                    FileInfo fi = new FileInfo(f);
                    if (fi.LastWriteTimeUtc >= since.ToUniversalTime()) files.Add(fi);
                }
            }
            catch { return null; }
            files.Sort(delegate(FileInfo a, FileInfo b) { return b.LastWriteTimeUtc.CompareTo(a.LastWriteTimeUtc); });
            GoogleKey other = null;
            foreach (FileInfo fi in files)
            {
                try
                {
                    GoogleKey k = GoogleKey.FromFile(fi.FullName);
                    if (project != null && k.ProjectId == project) return k;
                    if (other == null && fi.LastWriteTimeUtc >= sinceAny.ToUniversalTime()) other = k;
                }
                catch { }
            }
            return other;
        }

        /// <summary>
        /// Arquivos da chave que ficaram soltos: o arquivo lido e, nos Downloads, os client_secret*.json
        /// (e cópias "(1)") com o MESMO Client ID. Nunca entra outro arquivo.
        /// </summary>
        public static List<string> Leftovers(GoogleKey key, string downloads)
        {
            List<string> found = new List<string>();
            if (key == null) return found;
            if (key.SourceFile != null && File.Exists(key.SourceFile)) found.Add(Path.GetFullPath(key.SourceFile));
            if (downloads != null && Directory.Exists(downloads))
            {
                string[] list;
                try { list = Directory.GetFiles(downloads, "client_secret*.json"); }
                catch { list = new string[0]; }
                foreach (string f in list)
                {
                    try
                    {
                        GoogleKey other = GoogleKey.FromFile(f);
                        string full = Path.GetFullPath(f);
                        if (other.ClientId == key.ClientId && !found.Exists(delegate(string x) { return string.Equals(x, full, StringComparison.OrdinalIgnoreCase); }))
                            found.Add(full);
                    }
                    catch { }
                }
            }
            return found;
        }
    }

    // ------------------------------------------------------------------------------------------
    // Onde está a Medusa e a conexão com o Drive
    // ------------------------------------------------------------------------------------------

    public class MedusaInstall
    {
        public string Folder;
        public bool Portable;
        public string DataLibre;     // pasta "libre" dos dados (rclone.conf fica aqui)
        public string Rclone;        // resources\libre\rclone.exe

        public string Conf { get { return Path.Combine(DataLibre, "rclone.conf"); } }
        public string Exe { get { return Path.Combine(Folder, "Medusa.exe"); } }

        public static bool Looks(string folder)
        {
            return folder != null && File.Exists(Path.Combine(folder, "Medusa.exe")) &&
                   File.Exists(Path.Combine(folder, "resources", "libre", "rclone.exe"));
        }

        public static MedusaInstall At(string folder)
        {
            if (!Looks(folder)) return null;
            MedusaInstall m = new MedusaInstall();
            m.Folder = Path.GetFullPath(folder);
            m.Rclone = Path.Combine(m.Folder, "resources", "libre", "rclone.exe");
            m.Portable = File.Exists(Path.Combine(m.Folder, "medusa-portatil.txt"));
            m.DataLibre = Path.Combine(m.Portable ? Path.Combine(m.Folder, "dados") : DataRoot(null), "libre");
            return m;
        }

        /// <summary>
        /// Pasta de dados fora do modo portátil. É a MESMA regra do launcher (tauri/src-tauri/src/boot.rs):
        /// a pasta das versões de teste só se tiver dados; senão "Medusa". Se as duas regras divergirem, o
        /// assistente grava a conexão numa pasta que a Medusa não lê.
        /// </summary>
        public static string DataRoot(string appData)
        {
            if (appData == null) appData = Environment.GetEnvironmentVariable("APPDATA");
            if (string.IsNullOrEmpty(appData)) appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
            string legacy = Path.Combine(appData, "Hydra Livre Local");
            foreach (string name in new string[] { "hydra-db", "libre", "Local Storage" })
            {
                string item = Path.Combine(legacy, name);
                if (Directory.Exists(item) || File.Exists(item)) return legacy;
            }
            return Path.Combine(appData, "Medusa");
        }

        /// <summary>Esta Medusa liga o "Salvar no meu Google Drive" sozinha quando o assistente pede?</summary>
        public bool KnowsRequest { get { return File.Exists(Path.Combine(Folder, "resources", "libre", "drive-link.cjs")); } }

        /// <summary>A opção "Salvar no meu Google Drive" está ligada? null = a Medusa ainda não informou.</summary>
        public bool? DriveOption()
        {
            try
            {
                Match m = Regex.Match(SafeFile.Read(Path.Combine(DataLibre, "drive-estado.json")), @"""ligado""\s*:\s*(true|false)");
                return m.Success ? (bool?)(m.Groups[1].Value == "true") : null;
            }
            catch { return null; }
        }

        /// <summary>Pede para a Medusa ligar a opção na próxima abertura. Sem chave, token ou e-mail.</summary>
        public bool AskToEnable()
        {
            if (!KnowsRequest) return false;
            try { SafeFile.Write(Path.Combine(DataLibre, "drive-ligar.json"), "{\"versao\":1,\"ligar\":true}"); return true; }
            catch { return false; }
        }

        /// <summary>
        /// Acha a Medusa: ao lado deste programa ou na pasta de cima; senão, a que está aberta; senão,
        /// a que o Windows usa para abrir os atalhos "medusa://".
        /// </summary>
        public static MedusaInstall Locate(string start)
        {
            MedusaInstall found = Find(start);
            if (found != null) return found;
            foreach (string exe in RunningPaths())
            {
                found = exe == null ? null : At(Path.GetDirectoryName(exe));
                if (found != null) return found;
            }
            try
            {
                using (Microsoft.Win32.RegistryKey k = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Classes\medusa\shell\open\command"))
                {
                    string command = k == null ? null : k.GetValue(null) as string;
                    Match m = Regex.Match(command ?? "", "^\"([^\"]+)\"");
                    if (m.Success) return At(Path.GetDirectoryName(m.Groups[1].Value));
                }
            }
            catch { }
            return null;
        }

        /// <summary>Procura ao lado deste programa e na pasta de cima.</summary>
        public static MedusaInstall Find(string start)
        {
            string dir = start;
            for (int i = 0; i < 2 && dir != null; i++)
            {
                MedusaInstall m = At(dir);
                if (m != null) return m;
                DirectoryInfo parent = Directory.GetParent(dir);
                dir = parent == null ? null : parent.FullName;
            }
            return null;
        }

        /// <summary>Caminhos dos Medusa.exe abertos (null = aberto, mas o Windows não deixou ver o caminho).</summary>
        static List<string> RunningPaths()
        {
            List<string> paths = new List<string>();
            foreach (Process p in Process.GetProcessesByName("Medusa"))
            {
                try { paths.Add(Path.GetFullPath(p.MainModule.FileName)); }
                catch
                {
                    bool gone;
                    try { gone = p.HasExited; } catch { gone = false; }
                    if (!gone) paths.Add(null);
                }
                finally { p.Dispose(); }
            }
            return paths;
        }

        /// <summary>
        /// Há uma Medusa aberta usando ESTES dados? Cópias em pastas diferentes dividem a mesma pasta de
        /// dados (%APPDATA%\Medusa), então comparar só o caminho do programa deixava passar.
        /// </summary>
        public bool IsRunning()
        {
            foreach (string exe in RunningPaths())
            {
                if (exe == null) return true; // sem acesso ao caminho: melhor considerar aberta
                if (string.Equals(exe, Path.GetFullPath(Exe), StringComparison.OrdinalIgnoreCase)) return true;
                MedusaInstall other = At(Path.GetDirectoryName(exe));
                if (other != null && string.Equals(Path.GetFullPath(other.DataLibre), Path.GetFullPath(DataLibre), StringComparison.OrdinalIgnoreCase)) return true;
            }
            return false;
        }

        /// <summary>Fecha a Medusa pelo caminho normal dela (nunca à força). false = continua aberta.</summary>
        public bool AskToQuit(int seconds)
        {
            if (!IsRunning()) return true;
            if (!KnowsRequest) return false; // versão antiga: não conhece o "--quit"
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo(Exe, "--quit");
                psi.UseShellExecute = false;
                psi.WorkingDirectory = Folder;
                using (Process.Start(psi)) { }
            }
            catch { return false; }
            for (int i = 0; i < seconds * 4; i++)
            {
                Thread.Sleep(250);
                if (!IsRunning()) return true;
            }
            return false;
        }
    }

    /// <summary>O que está escrito sobre a conta "pessoal" no rclone.conf (o mesmo nome que a Medusa usa).</summary>
    public class DriveState
    {
        public bool Configured;      // existe a seção [pessoal]
        public bool HasToken;        // ...com a autorização do Google gravada
        public string ClientId;      // null = credencial compartilhada do Rclone
        public string ClientSecret;  // só para reconectar e para "Salvar esta chave para outro PC"
        public string AccessToken;   // só para perguntar ao Google de quem é a conta
        public string ReadProblem;   // o arquivo existe, mas não deu para ler: NÃO é o mesmo que "sem conta"

        public bool SharedClient { get { return Configured && string.IsNullOrEmpty(ClientId); } }

        static readonly Regex Header = new Regex(@"^[ \t]*\[([^\]]*)\][ \t]*$");

        /// <summary>Separa o arquivo em "o resto" e "a seção [pessoal]" (null se não houver).</summary>
        public static void Split(string conf, out string rest, out string section)
        {
            StringBuilder others = new StringBuilder();
            StringBuilder mine = null;
            bool inside = false;
            foreach (string raw in (conf ?? "").Replace("\uFEFF", "").Replace("\0", "").Split('\n'))
            {
                string line = raw.TrimEnd('\r');
                Match h = Header.Match(line);
                if (h.Success)
                {
                    inside = h.Groups[1].Value.Trim() == "pessoal";
                    if (inside) { if (mine == null) mine = new StringBuilder(); mine.Append("[pessoal]\n"); continue; }
                }
                (inside ? mine : others).Append(line).Append('\n');
            }
            rest = others.ToString().Trim('\n');
            if (rest.Length > 0) rest += "\n";
            section = mine == null ? null : mine.ToString().Trim('\n') + "\n";
        }

        /// <summary>Troca só a seção [pessoal], mantendo as outras conexões do Rclone.</summary>
        public static string WithSection(string conf, string section)
        {
            string rest, old;
            Split(conf, out rest, out old);
            return rest + (rest.Length > 0 ? "\n" : "") + section;
        }

        static string Value(string section, string key)
        {
            Match m = Regex.Match(section, @"(?m)^[ \t]*" + key + @"[ \t]*=[ \t]*([^\n]*?)[ \t]*$");
            return m.Success && m.Groups[1].Value.Length > 0 ? m.Groups[1].Value : null;
        }

        public static DriveState Parse(string conf)
        {
            DriveState s = new DriveState();
            if (conf == null) return s;
            if (conf.Contains("RCLONE_ENCRYPT_V"))
            {
                s.ReadProblem = "O arquivo de conexão está protegido por senha do Rclone.";
                return s;
            }
            string rest, section;
            Split(conf, out rest, out section);
            if (section == null) return s;
            s.Configured = true;
            s.ClientId = Value(section, "client_id");
            s.ClientSecret = Value(section, "client_secret");
            string type = Value(section, "type");
            string token = Value(section, "token");
            if ((type == null || type == "drive") && token != null && token.StartsWith("{"))
            {
                try
                {
                    Dictionary<string, object> t = new JavaScriptSerializer().DeserializeObject(token) as Dictionary<string, object>;
                    object v;
                    if (t != null && t.TryGetValue("access_token", out v)) s.AccessToken = v as string;
                    s.HasToken = t != null && (!string.IsNullOrEmpty(s.AccessToken) || (t.TryGetValue("refresh_token", out v) && !string.IsNullOrEmpty(v as string)));
                }
                catch { } // JSON cortado: conexão pela metade
            }
            return s;
        }

        public static DriveState Read(MedusaInstall m)
        {
            if (m == null) return new DriveState();
            try { return File.Exists(m.Conf) ? Parse(SafeFile.Read(m.Conf)) : new DriveState(); }
            catch (Exception e)
            {
                DriveState s = new DriveState();
                s.ReadProblem = "O Windows não deixou ler o arquivo de conexão (" + e.Message.Trim().TrimEnd('.') + ").";
                return s;
            }
        }
    }

    // ------------------------------------------------------------------------------------------
    // A Medusa já tem conta?
    // ------------------------------------------------------------------------------------------

    public enum Account
    {
        NoMedusa,     // a Medusa não foi encontrada
        Unreadable,   // há um arquivo de conexão, mas não deu para ler
        None,         // nenhuma conta
        Incomplete,   // a conexão existe, mas sem autorização (alguém parou no meio)
        Unchecked,    // há autorização gravada; falta perguntar ao Google se ainda vale
        Connected,    // o Google Drive respondeu agora com essa autorização
        Busy,         // a conta vale, mas o limite de uso da chave estourou agora
        Expired,      // o Google não aceita mais a autorização (expirou ou foi removida)
        KeyGone,      // a chave (Client ID) não existe mais no Google ou o segredo mudou
        ApiOff,       // a API do Google Drive está desativada no projeto
        Offline,      // sem internet: não dá para afirmar nada além de que há uma conta gravada
        Problem       // outro erro do Google ou do Rclone
    }

    public class AccountInfo
    {
        public Account State = Account.NoMedusa;
        public string Email;    // mascarado, como na Medusa
        public string Detail;
    }

    public static class AccountCheck
    {
        /// <summary>O que dá para dizer só com o arquivo, sem internet.</summary>
        public static Account FromFile(MedusaInstall m, DriveState s)
        {
            if (m == null) return Account.NoMedusa;
            if (s.ReadProblem != null) return Account.Unreadable;
            if (!s.Configured) return Account.None;
            return s.HasToken ? Account.Unchecked : Account.Incomplete;
        }

        /// <summary>
        /// Pergunta ao Google Drive se a autorização ainda vale. Usa uma CÓPIA do rclone.conf: a Medusa
        /// pode estar aberta e o arquivo dela não é tocado. Só lista a pasta da Medusa; nada é criado.
        /// </summary>
        public static AccountInfo Live(MedusaInstall m)
        {
            AccountInfo info = new AccountInfo();
            DriveState s = DriveState.Read(m);
            info.State = FromFile(m, s);
            info.Detail = s.ReadProblem;
            if (info.State != Account.Unchecked) return info;
            string temp = null;
            try
            {
                temp = Path.Combine(m.DataLibre, "rclone-assistente-" + Guid.NewGuid().ToString("N") + ".conf");
                File.WriteAllText(temp, SafeFile.Read(m.Conf), new UTF8Encoding(false));
                RcloneProcess.Result r = new RcloneProcess(m.Rclone).Run(90, "lsf", "pessoal:", "--dirs-only", "--max-depth", "1",
                    "--retries", "1", "--low-level-retries", "6", "--contimeout", "15s", "--timeout", "30s", "--config", temp);
                info.State = r.Code == 0 ? Account.Connected : Classify(r.Output);
                if (r.Code != 0) info.Detail = Connector.Translate(r.Output);
                if (r.Code == 0 || info.State == Account.Busy) info.Email = Google.AccountEmail(DriveState.Parse(SafeFile.Read(temp)).AccessToken);
            }
            catch (Exception e) { info.State = Account.Problem; info.Detail = e.Message; }
            finally { if (temp != null) { try { File.Delete(temp); } catch { } } }
            return info;
        }

        static bool Has(string text, params string[] words)
        {
            foreach (string w in words) if (text.IndexOf(w, StringComparison.OrdinalIgnoreCase) >= 0) return true;
            return false;
        }

        /// <summary>O motivo da recusa, pela mensagem do Rclone. Na dúvida, "Problem" (nunca "sem conta").</summary>
        public static Account Classify(string output)
        {
            string o = output ?? "";
            if (Has(o, "deleted_client", "invalid_client", "unauthorized_client")) return Account.KeyGone;
            if (Has(o, "invalid_grant", "expired or revoked", "no refresh token", "empty token found")) return Account.Expired;
            // Limite por minuto: o Google só chega a contar isso depois de aceitar a autorização.
            if (Has(o, "Quota exceeded", "rateLimitExceeded", "RATE_LIMIT_EXCEEDED")) return Account.Busy;
            if (Has(o, "accessNotConfigured", "has not been used in project", "it is disabled")) return Account.ApiOff;
            if (Has(o, "no such host", "dial tcp", "i/o timeout", "TLS handshake timeout", "connectex", "network is unreachable",
                       "context deadline exceeded", "proxyconnect", RcloneProcess.TooSlow)) return Account.Offline;
            return Account.Problem;
        }
    }

    // ------------------------------------------------------------------------------------------
    // Google: conferência da chave e das páginas oficiais
    // ------------------------------------------------------------------------------------------

    public enum KeyVerdict { Accepted, Rejected, WrongType, Unknown }

    public static class Google
    {
        public const string HomePage = "https://krizmi7.github.io/medusa/";
        public const string PrivacyPage = "https://krizmi7.github.io/medusa/privacidade.html";
        public const string Domain = "krizmi7.github.io";
        public const string ManageAccess = "https://myaccount.google.com/permissions";

        static Google()
        {
            // TLS 1.2 (o .NET 4 antigo começa só com TLS 1.0).
            try { ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072; } catch { }
        }

        public static string Console(string page, string projectId)
        {
            string url = "https://console.cloud.google.com/" + page;
            if (!string.IsNullOrEmpty(projectId) && ProjectId.IsValid(projectId))
                url += (url.Contains("?") ? "&" : "?") + "project=" + Uri.EscapeDataString(projectId);
            return url;
        }

        /// <summary>
        /// Troca um código inventado por token: o Google responde "invalid_grant" se a chave existe e o
        /// segredo confere (o código é que é falso), "invalid_client" se não. Nada é autorizado.
        /// </summary>
        public static KeyVerdict Verify(GoogleKey key, out string detail)
        {
            detail = null;
            string body = "client_id=" + Uri.EscapeDataString(key.ClientId) +
                          "&client_secret=" + Uri.EscapeDataString(key.ClientSecret) +
                          "&code=medusa_verificacao&redirect_uri=" + Uri.EscapeDataString("http://127.0.0.1") +
                          "&grant_type=authorization_code";
            string text;
            int status;
            try
            {
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create("https://oauth2.googleapis.com/token");
                req.Method = "POST";
                req.ContentType = "application/x-www-form-urlencoded";
                req.UserAgent = "MedusaAssistente/2.1";
                req.Timeout = 15000;
                req.ReadWriteTimeout = 15000;
                byte[] data = Encoding.ASCII.GetBytes(body);
                using (Stream s = req.GetRequestStream()) s.Write(data, 0, data.Length);
                using (HttpWebResponse res = (HttpWebResponse)req.GetResponse())
                using (StreamReader r = new StreamReader(res.GetResponseStream()))
                {
                    status = (int)res.StatusCode;
                    text = r.ReadToEnd();
                }
            }
            catch (WebException e)
            {
                HttpWebResponse res = e.Response as HttpWebResponse;
                if (res == null) { detail = e.Message; return KeyVerdict.Unknown; }
                status = (int)res.StatusCode;
                using (StreamReader r = new StreamReader(res.GetResponseStream())) text = r.ReadToEnd();
                res.Close();
            }
            catch (Exception e) { detail = e.Message; return KeyVerdict.Unknown; }

            string error = null;
            try
            {
                Dictionary<string, object> d = new JavaScriptSerializer().DeserializeObject(text) as Dictionary<string, object>;
                object v;
                if (d != null && d.TryGetValue("error", out v) && v != null) error = Convert.ToString(v);
            }
            catch { }
            if (error == "invalid_grant") return KeyVerdict.Accepted;
            if (error == "invalid_client") return KeyVerdict.Rejected;
            if (error == "unauthorized_client" || error == "redirect_uri_mismatch") return KeyVerdict.WrongType;
            detail = "Resposta inesperada do Google (HTTP " + status + (error != null ? ", " + error : "") + ").";
            return KeyVerdict.Unknown;
        }

        /// <summary>E-mail (mascarado) da conta ligada, pela API do Drive. null = não deu para saber.</summary>
        public static string AccountEmail(string accessToken)
        {
            if (string.IsNullOrEmpty(accessToken)) return null;
            try
            {
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create("https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)");
                req.UserAgent = "MedusaAssistente/2.1";
                req.Timeout = 12000;
                req.Headers["Authorization"] = "Bearer " + accessToken;
                using (HttpWebResponse res = (HttpWebResponse)req.GetResponse())
                using (StreamReader r = new StreamReader(res.GetResponseStream()))
                {
                    Match m = Regex.Match(r.ReadToEnd(), @"""emailAddress""\s*:\s*""([^""]+)""");
                    return m.Success ? Mask(m.Groups[1].Value) : null;
                }
            }
            catch { return null; }
        }

        /// <summary>Mesma máscara da Medusa (libre-profile.ts): começo do nome + *** + domínio.</summary>
        public static string Mask(string email)
        {
            int at = (email ?? "").IndexOf('@');
            if (at <= 0) return email;
            return email.Substring(0, Math.Min(at, Math.Min(4, Math.Max(1, at - 2)))) + "***" + email.Substring(at);
        }

        /// <summary>true = a página respondeu 200.</summary>
        public static bool PageOnline(string url)
        {
            try
            {
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create(url);
                req.Method = "GET";
                req.UserAgent = "MedusaAssistente/2.1";
                req.Timeout = 12000;
                req.AllowAutoRedirect = true;
                using (HttpWebResponse res = (HttpWebResponse)req.GetResponse()) return (int)res.StatusCode == 200;
            }
            catch { return false; }
        }
    }

    // ------------------------------------------------------------------------------------------
    // Rclone: conexão da conta "pessoal"
    // ------------------------------------------------------------------------------------------

    public static class Args
    {
        /// <summary>Aspas no padrão do Windows (CommandLineToArgvW), inclusive barras antes de aspas.</summary>
        public static string Quote(string arg)
        {
            if (arg == null) arg = "";
            if (arg.Length > 0 && arg.IndexOfAny(new char[] { ' ', '\t', '"' }) < 0) return arg;
            StringBuilder sb = new StringBuilder("\"");
            int slashes = 0;
            foreach (char c in arg)
            {
                if (c == '\\') { slashes++; continue; }
                if (c == '"') { sb.Append('\\', slashes * 2 + 1); sb.Append('"'); slashes = 0; continue; }
                sb.Append('\\', slashes); slashes = 0; sb.Append(c);
            }
            sb.Append('\\', slashes * 2);
            sb.Append('"');
            return sb.ToString();
        }

        public static string Join(params string[] args)
        {
            List<string> q = new List<string>();
            foreach (string a in args) q.Add(Quote(a));
            return string.Join(" ", q.ToArray());
        }
    }

    /// <summary>Uma execução do Rclone da Medusa, sem janela, com limite de tempo e cancelamento.</summary>
    public class RcloneProcess
    {
        public const string TooSlow = "O Rclone demorou demais para responder.";
        public class Result { public int Code; public string Output = ""; }

        readonly string exe;
        readonly object gate = new object();
        Process running;
        bool cancelled;
        public Action<string> Line = delegate { };

        public RcloneProcess(string exe) { this.exe = exe; }

        public bool Cancelled { get { lock (gate) return cancelled; } }

        public void Cancel()
        {
            lock (gate)
            {
                cancelled = true;
                if (running != null) { try { if (!running.HasExited) running.Kill(); } catch { } }
            }
        }

        public Result Run(int timeoutSeconds, params string[] args)
        {
            Result r = new Result();
            ProcessStartInfo psi = new ProcessStartInfo(exe, Args.Join(args));
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardInput = true; // nunca fica parado esperando uma resposta digitada
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;
            StringBuilder output = new StringBuilder();
            using (Process p = new Process())
            {
                p.StartInfo = psi;
                DataReceivedEventHandler collect = delegate(object s, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    lock (output) output.AppendLine(e.Data);
                    Line(e.Data);
                };
                p.OutputDataReceived += collect;
                p.ErrorDataReceived += collect;
                lock (gate)
                {
                    if (cancelled) { r.Code = -1; return r; }
                    p.Start();
                    running = p;
                }
                try { p.StandardInput.Close(); } catch { }
                p.BeginOutputReadLine();
                p.BeginErrorReadLine();
                if (!p.WaitForExit(timeoutSeconds * 1000))
                {
                    try { p.Kill(); } catch { }
                    lock (output) output.AppendLine(TooSlow);
                    r.Code = -1;
                }
                else
                {
                    p.WaitForExit();
                    r.Code = p.ExitCode;
                }
                lock (gate) running = null;
            }
            lock (output) r.Output = output.ToString();
            return r;
        }
    }

    public class ConnectResult
    {
        public bool Ok;
        public bool Cancelled;
        public bool WillEnable;      // a Medusa liga o "Salvar no meu Google Drive" sozinha ao abrir
        public bool ClosedMedusa;    // o assistente fechou a Medusa: precisa abrir de novo
        public string Email;
        public string Message;
    }

    public class Connector
    {
        public const string AuthLinkPattern = @"http://127\.0\.0\.1:53682/auth\?state=[^\s""']+";
        public const int AuthPort = 53682;
        readonly MedusaInstall medusa;
        readonly GoogleKey key;
        readonly RcloneProcess rclone;

        public Action<string> Progress = delegate { };
        public Action<string> AuthLink = delegate { };

        public Connector(MedusaInstall medusa, GoogleKey key)
        {
            this.medusa = medusa;
            this.key = key;
            rclone = new RcloneProcess(medusa.Rclone);
            Regex link = new Regex(AuthLinkPattern);
            rclone.Line = delegate(string line)
            {
                Match m = link.Match(line);
                if (m.Success) AuthLink(m.Value);
            };
        }

        public void Cancel() { rclone.Cancel(); }

        /// <summary>Seção [pessoal] ainda sem autorização. A chave vai por arquivo, e não pela linha de
        /// comando do Rclone, que qualquer programa do PC consegue ver.</summary>
        public static string NewSection(GoogleKey key)
        {
            return "[pessoal]\ntype = drive\nclient_id = " + key.ClientId + "\nclient_secret = " + key.ClientSecret + "\nscope = drive.file\n";
        }

        /// <summary>
        /// Autoriza a conta "pessoal" num arquivo à parte, confere no Drive e só então troca a seção no
        /// rclone.conf da Medusa (o original fica em rclone.conf.antes-do-assistente só até a conferência
        /// final: ele guarda a autorização antiga). Se algo falhar,
        /// a conexão que existia continua valendo. Serve para conectar, reconectar e trocar de chave.
        /// Nada é criado no Drive aqui.
        /// </summary>
        public ConnectResult Run()
        {
            ConnectResult result = new ConnectResult();
            string temp = null;
            try
            {
                Directory.CreateDirectory(medusa.DataLibre);
                DriveState before = DriveState.Read(medusa);
                if (before.ReadProblem != null)
                {
                    result.Message = before.ReadProblem + " Por segurança, não mexi nele.";
                    return result;
                }
                if (PortBusy())
                {
                    result.Message = Translate("53682 bind") + " Nada foi alterado na Medusa.";
                    return result;
                }
                temp = Path.Combine(medusa.DataLibre, "rclone-assistente-" + Guid.NewGuid().ToString("N") + ".conf");
                File.WriteAllText(temp, NewSection(key), new UTF8Encoding(false));

                Progress("Abrindo o navegador para você entrar na conta Google e permitir o acesso…");
                RcloneProcess.Result auth = rclone.Run(900, "config", "update", "pessoal", "config_is_local", "true", "--config", temp);
                if (rclone.Cancelled) return Cancelled(result);
                if (auth.Code != 0 || !DriveState.Parse(SafeFile.Read(temp)).HasToken)
                {
                    result.Message = (auth.Code != 0 ? "A autorização não foi concluída. " : "A autorização terminou, mas a conexão não foi gravada. ") +
                                     Translate(auth.Output) + " Nada foi alterado na Medusa.";
                    return result;
                }

                Progress("Autorizado! Conferindo o acesso ao seu Google Drive…");
                RcloneProcess.Result check = rclone.Run(120, "lsf", "pessoal:", "--dirs-only", "--max-depth", "1", "--config", temp);
                if (rclone.Cancelled) return Cancelled(result);
                if (check.Code != 0)
                {
                    result.Message = "O Google autorizou, mas o Drive não respondeu. " + Translate(check.Output) + " Nada foi alterado na Medusa.";
                    return result;
                }
                string rest, section;
                DriveState.Split(SafeFile.Read(temp), out rest, out section);
                DriveState ready = DriveState.Parse(section);
                result.Email = Google.AccountEmail(ready.AccessToken);

                // Só agora, com tudo conferido, a Medusa precisa estar fechada.
                if (medusa.IsRunning())
                {
                    Progress("Fechando a Medusa por um instante para salvar a conexão…");
                    result.ClosedMedusa = medusa.AskToQuit(25);
                    while (!result.ClosedMedusa && medusa.IsRunning())
                    {
                        if (rclone.Cancelled) return Cancelled(result);
                        Progress("Feche a Medusa para eu salvar a conexão (confira o ícone perto do relógio do Windows)…");
                        Thread.Sleep(1000);
                    }
                }

                Progress("Salvando a conexão na Medusa…");
                // Relido agora: a Medusa pode ter mexido em outras conexões enquanto você autorizava.
                bool existed = File.Exists(medusa.Conf);
                File.WriteAllText(temp, DriveState.WithSection(existed ? SafeFile.Read(medusa.Conf) : "", section), new UTF8Encoding(false));
                if (existed) File.Replace(temp, medusa.Conf, medusa.Conf + ".antes-do-assistente", true);
                else File.Move(temp, medusa.Conf);
                temp = null;

                DriveState saved = DriveState.Read(medusa);
                if (saved.ClientId != key.ClientId || !saved.HasToken)
                {
                    result.Message = "A conexão foi autorizada, mas não ficou gravada. " + saved.ReadProblem;
                    return result;
                }
                try { File.Delete(medusa.Conf + ".antes-do-assistente"); } catch { } // a Medusa tenta de novo ao usar o Drive
                result.WillEnable = medusa.AskToEnable();
                result.Ok = true;
                result.Message = "Conexão conferida no Google Drive.";
                return result;
            }
            catch (Exception e)
            {
                if (rclone.Cancelled) return Cancelled(result);
                result.Message = "Erro inesperado: " + e.Message;
                return result;
            }
            finally
            {
                if (temp != null) { try { File.Delete(temp); } catch { } }
                CleanTemp(medusa.DataLibre);
            }
        }

        static ConnectResult Cancelled(ConnectResult result)
        {
            result.Cancelled = true;
            result.Message = "Conexão cancelada. Nada foi alterado.";
            return result;
        }

        /// <summary>O Google devolve a autorização nesta porta; ocupada, o navegador abriria à toa.</summary>
        public static bool PortBusy()
        {
            System.Net.Sockets.TcpListener l = new System.Net.Sockets.TcpListener(IPAddress.Loopback, AuthPort);
            try { l.ExclusiveAddressUse = true; l.Start(); return false; }
            catch (System.Net.Sockets.SocketException) { return true; }
            finally { try { l.Stop(); } catch { } }
        }

        /// <summary>Restos de execuções interrompidas (o Windows desligou no meio, por exemplo).</summary>
        public static void CleanTemp(string folder)
        {
            try
            {
                foreach (string f in Directory.GetFiles(folder, "rclone-assistente-*.conf"))
                {
                    try { File.Delete(f); } catch { }
                }
            }
            catch { }
        }

        /// <summary>Erros do Rclone/Google em português, com o passo que resolve.</summary>
        public static string Translate(string output)
        {
            string o = output ?? "";
            if (o.Contains("accessNotConfigured") || o.Contains("has not been used in project") || o.Contains("it is disabled"))
                return "A API do Google Drive não está ativada neste projeto. Volte ao passo 2, clique em “Ativar” e tente de novo daqui a 1 minuto.";
            if (o.Contains("Quota exceeded") || o.Contains("ateLimitExceeded"))
                return "O limite de uso da chave no Google estourou agora. Espere um minuto e tente de novo.";
            if (o.Contains("access_denied"))
                return "O acesso foi negado. Se o Google disse que o app está “em teste”, volte ao passo 5 e publique o app. Se você clicou em “Cancelar”, é só tentar de novo.";
            if (o.Contains("invalid_grant") || o.Contains("empty token found"))
                return "A autorização dada à Medusa expirou ou foi removida na conta Google.";
            if (o.Contains("deleted_client") || o.Contains("invalid_client") || o.Contains("unauthorized_client"))
                return "O Google não reconheceu a chave. Baixe o arquivo JSON de novo (passo 6).";
            if (o.Contains("53682") && (o.Contains("bind") || o.Contains("address already in use") || o.Contains("Only one usage")))
                return "A porta 53682 está ocupada por outro programa (talvez outra autorização aberta). Feche-o e tente de novo.";
            if (o.Contains("no such host") || o.Contains("dial tcp") || o.Contains("i/o timeout"))
                return "Sem conexão com o Google. Confira a internet e tente de novo.";
            if (o.Contains(RcloneProcess.TooSlow)) return RcloneProcess.TooSlow;
            string last = null;
            foreach (string line in o.Split('\n'))
            {
                string t = line.Trim();
                if (t.Length == 0) continue;
                if (t.Contains("ERROR") || t.Contains("Failed") || t.Contains("CRITICAL")) last = t;
            }
            if (last == null) return "";
            // Nunca mostrar segredos que o Rclone possa ecoar.
            last = Regex.Replace(last, @"GOCSPX-[A-Za-z0-9_-]+", "GOCSPX-…");
            last = Regex.Replace(last, @"""(access|refresh)_token""\s*:\s*""[^""]*""", "\"$1_token\":\"…\"");
            return "Detalhe: " + (last.Length > 300 ? last.Substring(0, 300) + "…" : last);
        }
    }
}
