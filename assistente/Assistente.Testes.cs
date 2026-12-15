// A Medusa — Assistente do Google Drive: testes automáticos e capturas de tela.
//
//   --autoteste [arquivo]   roda os testes (o resultado vai para o arquivo, ou para a pasta do programa)
//   --capturas <pasta>      salva uma imagem de cada tela, em janela larga e estreita, com dados fictícios
//
// Os testes não mexem na Medusa nem no Google Drive: usam pastas temporárias e um "rclone falso"
// (uma cópia deste próprio programa com o nome rclone.exe, que finge as respostas do Rclone).
// Só dois testes usam a internet (marcados [rede]): a página de privacidade oficial e a recusa de
// uma chave inventada pelo Google.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Text;
using System.Windows.Forms;

namespace MedusaAssistente
{
    public static class Testes
    {
        static StringBuilder log;
        static int failures, total;

        static void Check(string name, bool ok, string detail)
        {
            total++;
            if (!ok) failures++;
            log.AppendLine((ok ? "OK      " : "FALHOU  ") + name + (detail != null && !ok ? "  — " + detail : ""));
        }

        static void Check(string name, bool ok) { Check(name, ok, null); }

        static string Temp(string tag)
        {
            string dir = Path.Combine(Path.GetTempPath(), "medusa-assistente-teste-" + tag + "-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            Directory.CreateDirectory(dir);
            return dir;
        }

        const string KeyJson = "{\"installed\":{\"client_id\":\"123456789012-medusaassistenteteste0001.apps.googleusercontent.com\",\"project_id\":\"medusa-saves-123456\",\"auth_uri\":\"https://accounts.google.com/o/oauth2/auth\",\"token_uri\":\"https://oauth2.googleapis.com/token\",\"client_secret\":\"GOCSPX-medusa-teste-falso-0001\",\"redirect_uris\":[\"http://localhost\"]}}";
        const string OtherJson = "{\"installed\":{\"client_id\":\"999999999999-outrachavequalquer0002.apps.googleusercontent.com\",\"client_secret\":\"GOCSPX-outra-chave-0002\"}}";

        public static int Run(string output)
        {
            log = new StringBuilder();
            log.AppendLine("Assistente do Google Drive — testes " + DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"));
            log.AppendLine();
            List<string> temps = new List<string>();
            try
            {
                TestIds();
                TestProgress(temps);
                TestKeys(temps);
                TestConf();
                TestArgs();
                TestTranslate();
                TestUrls();
                TestInstall(temps);
                TestAccount(temps);
                TestConnector(temps);
                TestRealRclone(temps);
                TestNetwork();
            }
            catch (Exception e) { Check("execução dos testes", false, e.ToString()); }
            finally
            {
                foreach (string t in temps) { try { Directory.Delete(t, true); } catch { } }
            }
            log.AppendLine();
            log.AppendLine(failures == 0 ? "RESULTADO: todos os " + total + " testes passaram." : "RESULTADO: " + failures + " falha(s) em " + total + " testes.");
            string file = output ?? Path.Combine(Path.GetDirectoryName(Application.ExecutablePath), "assistente-autoteste.txt");
            File.WriteAllText(file, log.ToString(), new UTF8Encoding(true));
            return failures == 0 ? 0 : 1;
        }

        static void TestIds()
        {
            HashSet<string> seen = new HashSet<string>();
            int[] counts = new int[32];
            bool allValid = true, allPrefix = true;
            const int N = 20000;
            for (int i = 0; i < N; i++)
            {
                string id = ProjectId.New();
                if (!ProjectId.IsValid(id)) allValid = false;
                if (!id.StartsWith(ProjectId.Prefix) || id.Length != ProjectId.Prefix.Length + ProjectId.RandomLength) allPrefix = false;
                seen.Add(id);
                for (int j = ProjectId.Prefix.Length; j < id.Length; j++) counts[ProjectId.Alphabet.IndexOf(id[j])]++;
            }
            Check("ID: " + N + " IDs gerados no formato do Google (6–30, minúsculas, começa com letra)", allValid);
            Check("ID: prefixo medusa-saves- + 8 símbolos", allPrefix);
            Check("ID: nenhum repetido em " + N, seen.Count == N, seen.Count + " únicos");
            double expected = N * ProjectId.RandomLength / 32.0;
            int min = int.MaxValue, max = 0;
            foreach (int c in counts) { min = Math.Min(min, c); max = Math.Max(max, c); }
            Check("ID: símbolos distribuídos por igual (sem viés)", min > expected * 0.9 && max < expected * 1.1, "min " + min + ", max " + max + ", esperado " + expected);
            Check("ID: alfabeto sem l, o, 0 e 1", ProjectId.Alphabet.IndexOfAny("lo01".ToCharArray()) < 0 && ProjectId.Alphabet.Length == 32);
            Check("ID: gerado pelo RNG criptográfico (dois seguidos diferem)", ProjectId.New() != ProjectId.New());
            Check("ID: recusa terminar com hífen", ProjectId.Problem("medusa-saves-") != null);
            Check("ID: recusa maiúsculas", ProjectId.Problem("Medusa-saves-abc") != null);
            Check("ID: recusa começar com número", ProjectId.Problem("1medusa-saves") != null);
            Check("ID: recusa curto demais", ProjectId.Problem("abc") != null);
            Check("ID: recusa comprido demais", ProjectId.Problem("medusa-saves-abcdefghijklmnopqr") != null);
            Check("ID: recusa espaços", ProjectId.Problem(" medusa-saves-a") != null);
            Check("ID: aceita um ID digitado válido", ProjectId.Problem("medusa-saves-123456") == null);
            Check("ID: recusa palavras que o Google não aceita", ProjectId.Problem("meu-google-saves") != null && ProjectId.Problem("saves-ssl-01") != null && ProjectId.Problem("saves-null-01") != null);
            Check("ID: tirado do endereço colado", ProjectId.FromText(" https://console.cloud.google.com/apis/dashboard?authuser=1&project=medusa-saves-482913-a1&x=2 ") == "medusa-saves-482913-a1");
            Check("ID: digitado puro continua igual", ProjectId.FromText(" medusa-saves-k7m2x9qa ") == "medusa-saves-k7m2x9qa");
        }

        static void TestProgress(List<string> temps)
        {
            string dir = Temp("progresso"); temps.Add(dir);
            string file = Path.Combine(dir, "sub", SavedProgress.FileName);
            Check("progresso: sem arquivo = começo do zero", SavedProgress.Load(file) == null);
            SavedProgress p = new SavedProgress();
            p.ProjectId = ProjectId.New(); p.Step = 4; p.Published = true; p.StartedUtc = new DateTime(2026, 1, 2, 3, 4, 5, DateTimeKind.Utc);
            Check("progresso: gravado", p.Save(file) && File.Exists(file));
            SavedProgress q = SavedProgress.Load(file);
            Check("progresso: reabrir continua com o MESMO projeto e passo", q != null && q.ProjectId == p.ProjectId && q.Step == 4 && q.Published && !q.Done && q.StartedUtc == p.StartedUtc);
            p.Step = 7; p.Done = true; p.Save(file);
            q = SavedProgress.Load(file);
            Check("progresso: regravado por cima", q != null && q.Step == 7 && q.Done);
            Check("progresso: nenhum temporário sobrou", Directory.GetFiles(Path.GetDirectoryName(file)).Length == 1);
            string text = File.ReadAllText(file);
            Check("progresso: sem chave nem autorização no arquivo", !text.Contains("GOCSPX") && !text.Contains("token") && !text.Contains("client"));
            File.WriteAllText(file, "{\"projeto\":\"x\"");
            Check("progresso: arquivo quebrado é ignorado", SavedProgress.Load(file) == null);
            File.WriteAllText(file, "{\"projeto\":\"ID INVÁLIDO\",\"passo\":3}");
            Check("progresso: ID inválido é ignorado", SavedProgress.Load(file) == null);
        }

        static void TestKeys(List<string> temps)
        {
            GoogleKey k = GoogleKey.FromJson(KeyJson, null);
            Check("JSON do Google (App para computador) — lido",
                k.ClientId == "123456789012-medusaassistenteteste0001.apps.googleusercontent.com" &&
                k.ClientSecret == "GOCSPX-medusa-teste-falso-0001" && k.ProjectId == "medusa-saves-123456");
            Check("chave do tipo Web — recusada com explicação", Throws("{\"web\":{\"client_id\":\"123456789012-medusaassistenteteste0001.apps.googleusercontent.com\",\"client_secret\":\"x\"}}", "App para computador"));
            Check("arquivo inválido — recusado", Throws("isto não é json", "JSON válido"));
            Check("JSON sem Client Secret — recusado", Throws("{\"installed\":{\"client_id\":\"123456789012-medusaassistenteteste0001.apps.googleusercontent.com\"}}", "Secret"));
            Check("ID e Secret trocados de lugar são detectados",
                GoogleKey.Check("GOCSPX-medusa-teste-falso-0001", "123456789012-x.apps.googleusercontent.com").Contains("Troque"));
            Check("formato correto — aceito", GoogleKey.Check("111111111111-outrachaveexemplo.apps.googleusercontent.com", "GOCSPX-exemplo") == null);
            Check("Client ID sem o domínio — recusado", GoogleKey.Check("111111111111-outra", "GOCSPX-exemplo") != null);
            GoogleKey back = GoogleKey.FromJson(k.ToJson(), null);
            Check("chave exportada pode ser importada de volta", back.ClientId == k.ClientId && back.ClientSecret == k.ClientSecret && back.ProjectId == k.ProjectId);

            string dl = Temp("downloads"); temps.Add(dl);
            File.WriteAllText(Path.Combine(dl, "client_secret_A.json"), KeyJson);
            File.WriteAllText(Path.Combine(dl, "client_secret_A (1).json"), KeyJson);
            File.WriteAllText(Path.Combine(dl, "client_secret_B.json"), OtherJson);
            File.WriteAllText(Path.Combine(dl, "minha-copia.json"), KeyJson);
            File.WriteAllText(Path.Combine(dl, "client_secret_quebrado.json"), "{");
            GoogleKey fromFile = GoogleKey.FromFile(Path.Combine(dl, "client_secret_A.json"));
            Check("chave lida de arquivo guarda o caminho", fromFile.SourceFile != null && fromFile.SourceFile.EndsWith("client_secret_A.json"));
            List<string> left = KeyFiles.Leftovers(fromFile, dl);
            Check("acha o JSON baixado e cópias com o mesmo Client ID (e só eles)", left.Count == 2 &&
                left.Exists(delegate(string f) { return f.EndsWith("client_secret_A.json"); }) &&
                left.Exists(delegate(string f) { return f.EndsWith("client_secret_A (1).json"); }), string.Join(" | ", left.ToArray()));
            GoogleKey typed = GoogleKey.FromFields(k.ClientId, k.ClientSecret);
            Check("chave digitada: só as cópias dos Downloads", KeyFiles.Leftovers(typed, dl).Count == 2);
            GoogleKey newest = KeyFiles.NewestDownloaded(dl, DateTime.Now.AddMinutes(-5));
            Check("Downloads: acha a chave baixada agora", newest != null && (newest.ClientId == k.ClientId || newest.ClientId.StartsWith("999999999999")));
            Check("Downloads: ignora arquivos antigos", KeyFiles.NewestDownloaded(dl, DateTime.Now.AddMinutes(5)) == null);
            string third = "{\"installed\":{\"client_id\":\"888888888888-chavedomeuprojeto0003.apps.googleusercontent.com\",\"project_id\":\"medusa-saves-k7m2x9qa\",\"client_secret\":\"GOCSPX-terceira-chave-0003\"}}";
            string mine = Path.Combine(dl, "client_secret_C.json");
            File.WriteAllText(mine, third);
            File.SetLastWriteTime(mine, DateTime.Now.AddHours(-3));
            GoogleKey pick = KeyFiles.NewestDownloaded(dl, DateTime.Now.AddHours(-5), "medusa-saves-k7m2x9qa", DateTime.Now.AddMinutes(-5));
            Check("Downloads: prefere a chave do projeto em andamento, mesmo mais velha", pick != null && pick.ProjectId == "medusa-saves-k7m2x9qa");
            pick = KeyFiles.NewestDownloaded(dl, DateTime.Now.AddHours(-5), "medusa-saves-outro99", DateTime.Now.AddMinutes(5));
            Check("Downloads: chave antiga de outro projeto não é usada", pick == null);
            File.Delete(mine);
            foreach (string f in left) File.Delete(f);
            Check("depois de apagar, não sobra nada a oferecer", KeyFiles.Leftovers(typed, dl).Count == 0);
            Check("arquivo grande demais — recusado", ThrowsFile(dl, new string('x', 70000), "grande demais"));
        }

        static bool Throws(string json, string expected)
        {
            try { GoogleKey.FromJson(json, null); return false; }
            catch (KeyException e) { return e.Message.Contains(expected); }
        }

        static bool ThrowsFile(string dir, string text, string expected)
        {
            string f = Path.Combine(dir, "grande.json");
            File.WriteAllText(f, text);
            try { GoogleKey.FromFile(f); return false; }
            catch (KeyException e) { return e.Message.Contains(expected); }
        }

        static void TestConf()
        {
            DriveState s = DriveState.Parse("[outro]\ntype = local\n\n[pessoal]\ntype = drive\nclient_id = 123456789012-medusaassistenteteste0001.apps.googleusercontent.com\nclient_secret = GOCSPX-medusa-teste-falso-0001\nscope = drive.file\n");
            Check("rclone.conf: seção [pessoal] lida", s.Configured && s.ClientId == "123456789012-medusaassistenteteste0001.apps.googleusercontent.com" && !s.SharedClient);
            Check("rclone.conf: seção ausente = sem conexão", !DriveState.Parse("[outro]\ntype = local\n").Configured);
            Check("rclone.conf: sem client_id = credencial compartilhada", DriveState.Parse("[pessoal]\r\ntype = drive\r\nscope = drive.file\r\n").SharedClient);
            Check("rclone.conf: [pessoal] vazia no fim do arquivo", DriveState.Parse("[outro]\ntype = local\n[pessoal]\n").Configured);
            Check("rclone.conf: não confunde [pessoal2]", !DriveState.Parse("[pessoal2]\ntype = drive\n").Configured);
            string token = "token = {\"access_token\":\"a\",\"refresh_token\":\"b\",\"expiry\":\"2020-01-01T00:00:00Z\"}\n";
            Check("rclone.conf: autorização gravada é reconhecida", DriveState.Parse("[pessoal]\r\ntype = drive\r\n" + token.Replace("\n", "\r\n")).HasToken);
            Check("rclone.conf: sem autorização = pela metade", !DriveState.Parse("[pessoal]\ntype = drive\nclient_id = x\n").HasToken);
            Check("rclone.conf: autorização cortada = pela metade", !DriveState.Parse("[pessoal]\ntype = drive\ntoken = {\"access_token\":\"a\n").HasToken);
            Check("rclone.conf: autorização de OUTRA conta não conta", !DriveState.Parse("[pessoal]\ntype = drive\n\n[outro]\ntype = drive\n" + token).HasToken);
            Check("rclone.conf: começo de arquivo com BOM", DriveState.Parse("\uFEFF[pessoal]\ntype = drive\n" + token).HasToken);
            Check("rclone.conf: protegido por senha não vira “sem conta”", DriveState.Parse("# Encrypted rclone configuration File\n\nRCLONE_ENCRYPT_V0:\nabc").ReadProblem != null);
            string merged = DriveState.WithSection("[a]\ntype = local\n\n[pessoal]\ntype = drive\nclient_id = velho\n\n[b]\ntype = local\n", "[pessoal]\ntype = drive\nclient_id = novo\n");
            Check("rclone.conf: troca só a [pessoal] e mantém as outras", merged.Contains("[a]") && merged.Contains("[b]") && merged.Contains("novo") && !merged.Contains("velho"), merged);
            Check("e-mail mascarado como na Medusa", Google.Mask("fulano@gmail.com") == "fula***@gmail.com" && Google.Mask("ab@x.com") == "a***@x.com");
        }

        static void TestArgs()
        {
            Check("aspas de argumentos com espaços", Args.Quote(@"C:\Pasta (1)\a b.conf") == "\"C:\\Pasta (1)\\a b.conf\"");
            Check("aspas de argumentos com barra no fim", Args.Quote(@"C:\a b\") == "\"C:\\a b\\\\\"");
            Check("argumento simples fica sem aspas", Args.Quote("drive.file") == "drive.file");
            Check("argumento vazio vira \"\"", Args.Quote("") == "\"\"");
            Check("aspas dentro do argumento", Args.Quote("a\"b") == "\"a\\\"b\"");
        }

        static void TestTranslate()
        {
            Check("erro de API desativada — traduzido", Connector.Translate("Error 403: Google Drive API has not been used in project 123 before or it is disabled., accessNotConfigured").Contains("passo 2"));
            Check("erro de acesso negado — traduzido", Connector.Translate("CRITICAL: Failed to create file system: access_denied").Contains("passo 5"));
            Check("porta 53682 ocupada — traduzido", Connector.Translate("listen tcp 127.0.0.1:53682: bind: Only one usage of each socket address").Contains("53682"));
            string redacted = Connector.Translate("ERROR : falha com client_secret GOCSPX-segredoDeVerdade123");
            Check("segredos nunca aparecem nas mensagens", !redacted.Contains("segredoDeVerdade"), redacted);
        }

        static void TestUrls()
        {
            string u = Google.Console("auth/audience", "medusa-saves-abc234");
            Check("links do Google Cloud levam o projeto", u == "https://console.cloud.google.com/auth/audience?project=medusa-saves-abc234", u);
            Check("ID inválido não entra no link", !Google.Console("auth/audience", "x y").Contains("project="));
        }

        static string Fake(string folder, bool portable)
        {
            Directory.CreateDirectory(Path.Combine(folder, "resources", "libre"));
            File.Copy(Application.ExecutablePath, Path.Combine(folder, "resources", "libre", "rclone.exe"), true);
            File.WriteAllText(Path.Combine(folder, "Medusa.exe"), "");
            if (portable) File.WriteAllText(Path.Combine(folder, "medusa-portatil.txt"), "teste");
            return folder;
        }

        static void TestInstall(List<string> temps)
        {
            string root = Temp("medusa"); temps.Add(root);
            Fake(root, true);
            MedusaInstall m = MedusaInstall.At(root);
            Check("Medusa encontrada", m != null);
            Check("modo portátil detectado — dados em <pasta>\\dados\\libre", m != null && m.Portable && m.DataLibre == Path.Combine(root, "dados", "libre"));
            string sub = Path.Combine(root, "assistente"); Directory.CreateDirectory(sub);
            MedusaInstall found = MedusaInstall.Find(sub);
            Check("acha a Medusa na pasta de cima", found != null && found.Folder == m.Folder);
            Check("Medusa antiga: o assistente sabe que ela não liga a opção sozinha", !m.KnowsRequest && !m.AskToEnable());
            File.WriteAllText(Path.Combine(root, "resources", "libre", "drive-link.cjs"), "");
            Check("opção do Drive: desconhecida até a Medusa informar", m.DriveOption() == null);
            Check("pedido para ligar a opção gravado", m.AskToEnable() && File.ReadAllText(Path.Combine(m.DataLibre, "drive-ligar.json")).Contains("\"ligar\":true"));
            File.WriteAllText(Path.Combine(m.DataLibre, "drive-estado.json"), "{\"versao\":1,\"ligado\":false}");
            Check("opção do Drive: desligada", m.DriveOption() == false);
            File.WriteAllText(Path.Combine(m.DataLibre, "drive-estado.json"), "{\"versao\":1,\"ligado\":true}");
            Check("opção do Drive: ligada", m.DriveOption() == true);
            Check("Medusa de outra pasta de dados aberta não atrapalha", !m.IsRunning());

            // mesma regra de tauri/src-tauri/src/boot.rs
            string app = Temp("appdata"); temps.Add(app);
            Check("dados: PC novo usa Medusa", MedusaInstall.DataRoot(app) == Path.Combine(app, "Medusa"));
            Directory.CreateDirectory(Path.Combine(app, "Hydra Livre Local"));
            Check("dados: pasta antiga vazia não conta", MedusaInstall.DataRoot(app) == Path.Combine(app, "Medusa"));
            Directory.CreateDirectory(Path.Combine(app, "Medusa"));
            Directory.CreateDirectory(Path.Combine(app, "Hydra Livre Local", "hydra-db"));
            Check("dados: quem veio do Hydra Livre continua na pasta antiga", MedusaInstall.DataRoot(app) == Path.Combine(app, "Hydra Livre Local"));
            Check("pasta sem Medusa — nada encontrado", MedusaInstall.At(Temp("vazia")) == null);
        }

        // ---- rclone falso ------------------------------------------------------------------------

        /// <summary>Quando este programa roda com o nome rclone.exe, finge ser o Rclone (só nos testes).</summary>
        public static int FakeRclone(string[] args)
        {
            string mode = Environment.GetEnvironmentVariable("MEDUSA_RCLONE_FALSO") ?? "ok";
            string conf = null;
            for (int i = 0; i < args.Length - 1; i++) if (args[i] == "--config") conf = args[i + 1];
            string record = Environment.GetEnvironmentVariable("MEDUSA_RCLONE_FALSO_LOG");
            if (record != null) File.AppendAllText(record, string.Join(" ", args) + "\n");
            if (args.Length > 0 && args[0] == "version") { Console.WriteLine("rclone v0.0.0-falso"); return 0; }
            if (args.Length > 2 && args[0] == "config" && args[1] == "update")
            {
                Console.Error.WriteLine("If your browser doesn't open automatically go to the following link: http://127.0.0.1:53682/auth?state=testefalso123");
                if (mode == "nega") { Console.Error.WriteLine("CRITICAL: Failed to create file system: access_denied"); return 1; }
                string text = File.ReadAllText(conf);
                if (!DriveState.Parse(text).Configured) { Console.Error.WriteLine("ERROR : remote not found"); return 1; }
                if (mode == "semtoken") return 0;
                File.AppendAllText(conf, "token = {\"access_token\":\"falso\",\"refresh_token\":\"falso\",\"expiry\":\"2099-01-01T00:00:00Z\"}\n");
                return 0;
            }
            if (args.Length > 0 && args[0] == "lsf")
            {
                if (mode == "semdrive") { Console.Error.WriteLine("ERROR : Google Drive API has not been used in project 1 before or it is disabled. accessNotConfigured"); return 1; }
                if (mode == "expirou") { Console.Error.WriteLine("ERROR : couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect pessoal:\""); return 1; }
                if (mode == "chaveapagada") { Console.Error.WriteLine("ERROR : couldn't fetch token: deleted_client: The OAuth client was deleted."); return 1; }
                if (mode == "seminternet") { Console.Error.WriteLine("ERROR : Get \"https://www.googleapis.com/drive/v3/files\": dial tcp: lookup www.googleapis.com: no such host"); return 1; }
                if (mode == "limite") { Console.Error.WriteLine("CRITICAL: Failed to create file system for \"pessoal:\": couldn't find root directory ID: googleapi: Error 403: Quota exceeded for quota metric 'Queries' and limit 'Previous quota: Requests per minute' of service 'drive.googleapis.com' for consumer 'project_number:1'., rateLimitExceeded"); return 1; }
                if (mode == "estranho") { Console.Error.WriteLine("ERROR : alguma coisa nova"); return 1; }
                Console.WriteLine("Medusa Launcher/");
                return 0;
            }
            Console.Error.WriteLine("rclone falso: comando desconhecido");
            return 2;
        }

        static Account StateOf(MedusaInstall m, string mode)
        {
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", mode);
            try { return AccountCheck.Live(m).State; }
            finally { Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", null); }
        }

        static void TestAccount(List<string> temps)
        {
            string root = Temp("conta"); temps.Add(root);
            Check("conta: sem Medusa", AccountCheck.Live(null).State == Account.NoMedusa);
            MedusaInstall m = MedusaInstall.At(Fake(root, true));
            Check("conta: Medusa nova = sem conta", StateOf(m, "ok") == Account.None);
            Directory.CreateDirectory(m.DataLibre);
            File.WriteAllText(m.Conf, "");
            Check("conta: arquivo vazio = sem conta", StateOf(m, "ok") == Account.None);
            File.WriteAllText(m.Conf, "[outro]\ntype = local\n");
            Check("conta: outra conexão do Rclone não é a da Medusa", StateOf(m, "ok") == Account.None);
            GoogleKey k = GoogleKey.FromJson(KeyJson, null);
            File.WriteAllText(m.Conf, Connector.NewSection(k));
            Check("conta: sem autorização = pela metade", StateOf(m, "ok") == Account.Incomplete);
            string full = Connector.NewSection(k) + "token = {\"access_token\":\"falso\",\"refresh_token\":\"falso\",\"expiry\":\"2020-01-01T00:00:00Z\"}\n";
            File.WriteAllText(m.Conf, full);
            Check("conta: só com o arquivo, ainda não afirma que está conectada", AccountCheck.FromFile(m, DriveState.Read(m)) == Account.Unchecked);
            Check("conta: o Drive respondeu = conectada", StateOf(m, "ok") == Account.Connected);
            Check("conta: autorização recusada = expirada", StateOf(m, "expirou") == Account.Expired);
            Check("conta: chave apagada no Google", StateOf(m, "chaveapagada") == Account.KeyGone);
            Check("conta: API desativada", StateOf(m, "semdrive") == Account.ApiOff);
            Check("conta: sem internet não vira “sem conta”", StateOf(m, "seminternet") == Account.Offline);
            Check("conta: limite de uso estourado = conta vale, chave ocupada", StateOf(m, "limite") == Account.Busy);
            Check("conta: erro desconhecido não vira “sem conta”", StateOf(m, "estranho") == Account.Problem);
            Check("conta: conferir não altera o rclone.conf", File.ReadAllText(m.Conf) == full);
            Check("conta: conferir não deixa cópia da autorização", Directory.GetFiles(m.DataLibre, "rclone-assistente-*").Length == 0);
            using (FileStream hold = new FileStream(m.Conf, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
                Check("conta: arquivo travado = não deu para ler (e não “sem conta”)", StateOf(m, "ok") == Account.Unreadable);
            using (FileStream hold = new FileStream(m.Conf, FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite))
                Check("conta: arquivo aberto pela Medusa é lido", StateOf(m, "ok") == Account.Connected);
            File.WriteAllText(m.Conf, "RCLONE_ENCRYPT_V0:\nabc");
            Check("conta: arquivo com senha = não deu para ler", StateOf(m, "ok") == Account.Unreadable);
            ConnectResult r = new Connector(m, k).Run();
            Check("conta: não conecta por cima de um arquivo que não dá para ler", !r.Ok && File.ReadAllText(m.Conf).Contains("RCLONE_ENCRYPT_V0"), r.Message);
        }

        static void TestConnector(List<string> temps)
        {
            GoogleKey k = GoogleKey.FromJson(KeyJson, null);

            // sucesso
            string root = Temp("conecta"); temps.Add(root);
            MedusaInstall m = MedusaInstall.At(Fake(root, true));
            Directory.CreateDirectory(m.DataLibre);
            File.WriteAllText(m.Conf, "[outro]\ntype = local\n");
            string commands = Path.Combine(root, "comandos.txt");
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", "ok");
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO_LOG", commands);
            Connector c = new Connector(m, k);
            List<string> steps = new List<string>();
            string link = null;
            c.Progress = delegate(string s) { steps.Add(s); };
            c.AuthLink = delegate(string l) { link = l; };
            ConnectResult r = c.Run();
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO_LOG", null);
            string conf = File.ReadAllText(m.Conf);
            Check("conexão simulada: o segredo não passa pela linha de comando", File.Exists(commands) && !File.ReadAllText(commands).Contains("GOCSPX") && File.ReadAllText(commands).Contains("config update"));
            Check("conexão simulada: [pessoal] gravada", r.Ok && DriveState.Parse(conf).ClientId == k.ClientId, r.Message);
            Check("conexão simulada: outras conexões preservadas", conf.Contains("[outro]"));
            Check("conexão simulada: cópia de segurança do rclone.conf", File.Exists(m.Conf + ".antes-do-assistente") && !File.ReadAllText(m.Conf + ".antes-do-assistente").Contains("[pessoal]"));
            Check("conexão simulada: nenhum arquivo temporário sobrou", Directory.GetFiles(m.DataLibre, "rclone-assistente-*").Length == 0);
            Check("conexão simulada: link do navegador capturado", link == "http://127.0.0.1:53682/auth?state=testefalso123", link);
            Check("conexão simulada: mensagens de andamento", steps.Count >= 3, string.Join(" | ", steps.ToArray()));

            // reconectar e trocar de chave, com a conexão anterior no lugar
            ConnectResult again = new Connector(m, k).Run();
            Check("reconectar com a mesma chave", again.Ok && DriveState.Read(m).ClientId == k.ClientId, again.Message);
            GoogleKey other = GoogleKey.FromJson(OtherJson, null);
            ConnectResult swap = new Connector(m, other).Run();
            conf = File.ReadAllText(m.Conf);
            Check("trocar de chave: uma só [pessoal], a nova", swap.Ok && conf.IndexOf("[pessoal]") == conf.LastIndexOf("[pessoal]") && DriveState.Parse(conf).ClientId == other.ClientId && conf.Contains("[outro]"), conf);
            Check("Medusa antiga: não promete ligar a opção sozinha", !swap.WillEnable);
            File.WriteAllText(Path.Combine(root, "resources", "libre", "drive-link.cjs"), "");
            swap = new Connector(m, k).Run();
            Check("Medusa nova: recebe o pedido para ligar a opção", swap.Ok && swap.WillEnable && File.Exists(Path.Combine(m.DataLibre, "drive-ligar.json")));
            string kept = File.ReadAllText(m.Conf);
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", "nega");
            swap = new Connector(m, other).Run();
            Check("troca recusada: a conexão anterior continua valendo", !swap.Ok && File.ReadAllText(m.Conf) == kept);
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", "semtoken");
            swap = new Connector(m, other).Run();
            Check("autorização sem resultado não é dada como conectada", !swap.Ok && File.ReadAllText(m.Conf) == kept, swap.Message);
            System.Net.Sockets.TcpListener busy = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, Connector.AuthPort);
            busy.Start();
            swap = new Connector(m, other).Run();
            busy.Stop();
            Check("porta da autorização ocupada: avisa antes de abrir o navegador", !swap.Ok && swap.Message.Contains("53682"), swap.Message);

            // acesso negado: nada muda
            string root2 = Temp("nega"); temps.Add(root2);
            MedusaInstall m2 = MedusaInstall.At(Fake(root2, true));
            Directory.CreateDirectory(m2.DataLibre);
            File.WriteAllText(m2.Conf, "[outro]\ntype = local\n");
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", "nega");
            ConnectResult r2 = new Connector(m2, k).Run();
            Check("falha na autorização: erro informado", !r2.Ok && r2.Message.Contains("passo 5"), r2.Message);
            Check("falha na autorização: rclone.conf intacto", File.ReadAllText(m2.Conf) == "[outro]\ntype = local\n");
            Check("falha na autorização: nenhum temporário sobrou", Directory.GetFiles(m2.DataLibre, "rclone-assistente-*").Length == 0);

            // Drive sem resposta: nada muda
            string root3 = Temp("semdrive"); temps.Add(root3);
            MedusaInstall m3 = MedusaInstall.At(Fake(root3, true));
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", "semdrive");
            ConnectResult r3 = new Connector(m3, k).Run();
            Check("Drive sem resposta não cria o rclone.conf", !r3.Ok && !File.Exists(m3.Conf) && r3.Message.Contains("passo 2"), r3.Message);
            Environment.SetEnvironmentVariable("MEDUSA_RCLONE_FALSO", null);
        }

        static void TestRealRclone(List<string> temps)
        {
            MedusaInstall m = MedusaInstall.Find(Path.GetDirectoryName(Application.ExecutablePath));
            if (m == null) { log.AppendLine("(pulado) Medusa não está ao lado do assistente: rclone real não conferido"); return; }
            log.AppendLine("  Medusa ao lado do assistente: " + m.Folder + (m.Portable ? " (portátil)" : ""));
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo(m.Rclone, "version");
                psi.UseShellExecute = false; psi.CreateNoWindow = true; psi.RedirectStandardOutput = true;
                using (Process p = Process.Start(psi))
                {
                    string first = p.StandardOutput.ReadLine();
                    p.WaitForExit(20000);
                    Check("rclone da Medusa roda (" + first + ")", p.ExitCode == 0 && first != null && first.StartsWith("rclone v"));
                }
            }
            catch (Exception e) { Check("rclone da Medusa roda", false, e.Message); }

            // O Rclone de verdade, com uma chave inventada e numa pasta temporária: a autorização começa
            // (o link aparece) e é cancelada. Não abre o navegador e não toca na conexão da Medusa.
            string dir = Temp("rclone"); temps.Add(dir);
            string conf = Path.Combine(dir, "rclone.conf");
            GoogleKey k = GoogleKey.FromJson(KeyJson, null);
            File.WriteAllText(conf, Connector.NewSection(k), new UTF8Encoding(false));
            if (Connector.PortBusy()) log.AppendLine("(pulado) porta 53682 ocupada: início da autorização não conferido");
            else
            {
                string link = null;
                RcloneProcess real = new RcloneProcess(m.Rclone);
                real.Line = delegate(string line)
                {
                    System.Text.RegularExpressions.Match hit = System.Text.RegularExpressions.Regex.Match(line, Connector.AuthLinkPattern);
                    if (hit.Success && link == null) { link = hit.Value; System.Threading.ThreadPool.QueueUserWorkItem(delegate { System.Threading.Thread.Sleep(500); real.Cancel(); }); }
                };
                RcloneProcess.Result r = real.Run(45, "config", "update", "pessoal", "config_is_local", "true", "config_auth_no_browser", "true", "--config", conf);
                Check("rclone de verdade: pede a autorização com a chave lida do arquivo", link != null, r.Output);
                System.Threading.Thread.Sleep(300);
                Check("rclone de verdade: cancelar solta a porta", !Connector.PortBusy());
            }
            MedusaInstall fake = new MedusaInstall();
            fake.Folder = dir; fake.Portable = true; fake.DataLibre = dir; fake.Rclone = m.Rclone;
            File.WriteAllText(conf, Connector.NewSection(k) + "token = {\"access_token\":\"x\",\"token_type\":\"Bearer\",\"refresh_token\":\"y\",\"expiry\":\"2020-01-01T00:00:00Z\"}\n", new UTF8Encoding(false));
            AccountInfo invented = AccountCheck.Live(fake);
            Check("[rede] rclone de verdade: chave inventada é reconhecida como inexistente", invented.State == Account.KeyGone, invented.State + " " + invented.Detail);

            AccountInfo now = AccountCheck.Live(m);
            log.AppendLine("  conta desta Medusa agora (só leitura): " + now.State + (now.Email != null ? ", e-mail identificado" : "") + (now.Detail != null ? " — " + now.Detail : ""));
            bool? option = m.DriveOption();
            log.AppendLine("  opção Salvar no meu Google Drive: " + (option == null ? "ainda não informada" : (option.Value ? "ligada" : "desligada")) + "; dados em " + (m.Portable ? "pasta portátil" : Path.GetFileName(Path.GetDirectoryName(m.DataLibre))));
        }

        static void TestNetwork()
        {
            Check("[rede] página inicial oficial no ar", Google.PageOnline(Google.HomePage));
            Check("[rede] política de privacidade oficial no ar", Google.PageOnline(Google.PrivacyPage));
            Check("[rede] domínio autorizado é o domínio das páginas", new Uri(Google.PrivacyPage).Host == Google.Domain);
            string detail;
            KeyVerdict v = Google.Verify(GoogleKey.FromFields("111111111111-outrachaveexemplo.apps.googleusercontent.com", "GOCSPX-exemploexemplo"), out detail);
            Check("[rede] Google recusa uma chave inventada (invalid_client)", v == KeyVerdict.Rejected, v + " " + detail);
        }

        // ---- capturas ----------------------------------------------------------------------------

        public static int Captures(string folder)
        {
            Directory.CreateDirectory(folder);
            StringBuilder report = new StringBuilder();
            GoogleKey key = GoogleKey.FromJson(KeyJson, @"C:\Users\voce\Downloads\client_secret_123456789012-medusa.apps.googleusercontent.com.json");
            MedusaInstall fake = new MedusaInstall();
            fake.Folder = @"D:\Jogos\Medusa";
            fake.Portable = true;
            fake.DataLibre = @"D:\Jogos\Medusa\dados\libre";
            fake.Rclone = @"D:\Jogos\Medusa\resources\libre\rclone.exe";

            List<object[]> screens = new List<object[]>();
            screens.Add(new object[] { "00-inicio", 0 });
            screens.Add(new object[] { "00b-inicio-ja-conectado", 0 });
            screens.Add(new object[] { "00c-inicio-sem-medusa", 0 });
            screens.Add(new object[] { "00d-inicio-conferindo", 0 });
            screens.Add(new object[] { "00e-inicio-expirada", 0 });
            screens.Add(new object[] { "00f-inicio-metade", 0 });
            screens.Add(new object[] { "00g-inicio-sem-internet", 0 });
            screens.Add(new object[] { "00h-inicio-continuar", 0 });
            screens.Add(new object[] { "00i-inicio-desligada", 0 });
            screens.Add(new object[] { "00j-inicio-chave-apagada", 0 });
            screens.Add(new object[] { "00k-inicio-ilegivel", 0 });
            screens.Add(new object[] { "00l-inicio-limite-compartilhada", 0 });
            screens.Add(new object[] { "00m-inicio-compartilhada", 0 });
            for (int i = 1; i <= 5; i++) screens.Add(new object[] { "0" + i + "-passo", i });
            screens.Add(new object[] { "04b-site-fora-do-ar", 4 });
            screens.Add(new object[] { "06a-aguardando-chave", 6 });
            screens.Add(new object[] { "06b-chave-carregada", 6 });
            screens.Add(new object[] { "06c-importar", 6 });
            screens.Add(new object[] { "06d-chave-invalida", 6 });
            screens.Add(new object[] { "07a-pronto-para-conectar", 7 });
            screens.Add(new object[] { "07c-chave-recusada", 7 });
            screens.Add(new object[] { "07d-erro", 7 });
            screens.Add(new object[] { "07g-conectando", 7 });
            screens.Add(new object[] { "07e-conectado", 7 });
            screens.Add(new object[] { "07f-ja-tem-outra-conexao", 7 });

            Size[] sizes = { new Size(U.S(1080), U.S(760)), new Size(U.S(700), U.S(600)) };
            string[] sizeNames = { "larga", "estreita" };
            foreach (object[] sc in screens)
            {
                string name = (string)sc[0];
                int step = (int)sc[1];
                for (int si = 0; si < sizes.Length; si++)
                {
                    MainForm f = new MainForm();
                    f.offline = true;
                    f.StartPosition = FormStartPosition.Manual;
                    f.Location = new Point(-20000, -20000);
                    f.ShowInTaskbar = false;
                    f.Size = sizes[si];
                    f.medusa = name.Contains("sem-medusa") ? null : fake;
                    f.drive = new DriveState();
                    f.projectId = "medusa-saves-k7m2x9qa";
                    f.siteOnline = true;
                    f.account.State = f.medusa == null ? Account.NoMedusa : Account.None;
                    if (name.StartsWith("00") && !name.StartsWith("00-") && !name.Contains("sem-medusa") && !name.Contains("continuar") || name.Contains("outra-conexao"))
                    {
                        f.drive.Configured = true; f.drive.HasToken = true;
                        f.drive.ClientId = "987654321098-chavepropriadovoce.apps.googleusercontent.com"; f.drive.ClientSecret = "GOCSPX-exemplo-de-captura";
                        f.account.State = Account.Connected; f.account.Email = "voce***@gmail.com"; f.optionForTests = true;
                    }
                    if (name.Contains("conferindo")) f.checkingAccount = true;
                    if (name.Contains("expirada")) { f.account.State = Account.Expired; f.account.Email = null; }
                    if (name.Contains("metade")) { f.account.State = Account.Incomplete; f.account.Email = null; f.drive.HasToken = false; }
                    if (name.Contains("sem-internet")) { f.account.State = Account.Offline; f.account.Email = null; }
                    if (name.Contains("compartilhada")) { f.drive.ClientId = null; f.drive.ClientSecret = null; }
                    if (name.Contains("limite")) f.account.State = Account.Busy;
                    if (name.Contains("desligada")) f.optionForTests = false;
                    if (name.Contains("chave-apagada")) { f.account.State = Account.KeyGone; f.account.Email = null; }
                    if (name.Contains("ilegivel")) { f.account.State = Account.Unreadable; f.account.Detail = "O arquivo de conexão está protegido por senha do Rclone."; }
                    if (name.Contains("continuar") || name.Contains("chave-apagada"))
                    {
                        f.saved = new SavedProgress(); f.saved.ProjectId = f.projectId; f.saved.Step = 4; f.saved.Done = name.Contains("chave-apagada");
                    }
                    if (name.Contains("site-fora")) f.siteOnline = false;
                    if (name.StartsWith("05")) f.published = false;
                    if (step >= 6 && !name.Contains("aguardando") && !name.Contains("importar") && !name.Contains("invalida")) f.key = key;
                    if (name.Contains("importar")) f.importMode = true;
                    if (name.Contains("invalida")) f.keyError = "Esta chave é do tipo “Aplicativo da Web”. No Google, crie outra do tipo “App para computador” (Desktop app).";
                    if (step == 7) { f.verdict = KeyVerdict.Accepted; }
                    if (name.Contains("recusada")) f.verdict = KeyVerdict.Rejected;
                    if (name.Contains("07d")) { f.connectResult = new ConnectResult(); f.connectResult.Message = "A autorização não foi concluída. O acesso foi negado. Se o Google disse que o app está “em teste”, volte ao passo 5 e publique o app. Nada foi alterado na Medusa."; }
                    if (name.Contains("conectando")) { f.connecting = true; f.connectStatus = "Abrindo o navegador para você entrar na conta Google e permitir o acesso…"; f.authLink = "http://127.0.0.1:53682/auth?state=x"; }
                    if (name.Contains("07e") || name.Contains("07f"))
                    {
                        if (name.Contains("07e")) { f.connectResult = new ConnectResult(); f.connectResult.Ok = true; f.connectResult.WillEnable = true; f.connectResult.ClosedMedusa = true; f.connectResult.Email = "voce***@gmail.com"; }
                        f.leftovers = new List<string>();
                        f.leftovers.Add(key.SourceFile);
                        f.leftovers.Add(@"C:\Users\voce\Downloads\client_secret_123456789012-medusa.apps.googleusercontent.com (1).json");
                    }
                    f.Show();
                    f.GoTo(step);
                    Application.DoEvents();
                    using (Bitmap b = f.Snapshot()) b.Save(Path.Combine(folder, name + "-" + sizeNames[si] + ".png"), ImageFormat.Png);
                    if (si == 0) using (Bitmap b = f.CaptureFull()) b.Save(Path.Combine(folder, name + "-pagina.png"), ImageFormat.Png);
                    report.AppendLine(name + " " + sizeNames[si] + ": janela " + f.Width + "x" + f.Height + ", conteúdo " + f.ContentHeight + " px (visível " + f.ViewHeight + "), barra lateral " + (f.SidebarCompact ? "compacta" : "completa"));
                    f.Close();
                    f.Dispose();
                }
            }
            File.WriteAllText(Path.Combine(folder, "capturas.txt"), report.ToString(), new UTF8Encoding(true));
            return 0;
        }
    }
}
