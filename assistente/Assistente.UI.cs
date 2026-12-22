// A Medusa — Assistente do Google Drive: janela e passos.
//
// O assistente é um programa separado da Medusa (Assistente-Google-Drive-Medusa.exe, na pasta da
// Medusa). Ele guia a criação de uma chave do Google só do usuário e grava a conexão "pessoal" no
// rclone.conf da Medusa, do mesmo jeito que a própria Medusa faria.
//
//   Assistente-Google-Drive-Medusa.exe                 abre o assistente
//   Assistente-Google-Drive-Medusa.exe --autoteste [arquivo]   testes sem janela (sem rede, sem tocar em nada)
//   Assistente-Google-Drive-Medusa.exe --capturas <pasta>      salva imagens de todas as telas (dados fictícios)

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

[assembly: AssemblyTitle("Assistente do Google Drive para a Medusa")]
[assembly: AssemblyDescription("Assistente do Google Drive para a Medusa")]
[assembly: AssemblyCompany("Projeto Medusa (github.com/krizmi7/medusa)")]
[assembly: AssemblyProduct("Medusa")]
[assembly: AssemblyCopyright("Código aberto — github.com/krizmi7/medusa")]
[assembly: AssemblyVersion("2.1.0.0")]
[assembly: AssemblyFileVersion("2.1.0.0")]

namespace MedusaAssistente
{
    public static class Program
    {
        [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
        [DllImport("shcore.dll")] static extern int SetProcessDpiAwareness(int value);

        [STAThread]
        public static int Main(string[] args)
        {
            // Nos testes, uma cópia deste programa com o nome rclone.exe finge ser o Rclone.
            if (string.Equals(Path.GetFileName(Application.ExecutablePath), "rclone.exe", StringComparison.OrdinalIgnoreCase))
                return Testes.FakeRclone(args);
            try { if (SetProcessDpiAwareness(2) != 0) SetProcessDPIAware(); }
            catch { try { SetProcessDPIAware(); } catch { } }
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) U.Scale = Math.Max(1f, g.DpiX / 96f);

            if (args.Length > 0 && args[0] == "--autoteste")
                return Testes.Run(args.Length > 1 ? args[1] : null);

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.ThreadException += delegate(object s, ThreadExceptionEventArgs e)
            {
                MessageBox.Show("Erro inesperado: " + e.Exception.Message, "Assistente do Google Drive", MessageBoxButtons.OK, MessageBoxIcon.Error);
            };
            if (args.Length > 1 && args[0] == "--capturas")
                return Testes.Captures(args[1]);
            Application.Run(new MainForm());
            return 0;
        }
    }

    public class MainForm : Form
    {
        public static readonly string[] StepNames = {
            "Início", "1. Criar o projeto", "2. Ativar o Drive", "3. Tela de permissão",
            "4. Site e privacidade", "5. Publicar o app", "6. Baixar a chave", "7. Conectar" };

        // ---- estado ------------------------------------------------------------------------------
        internal int step;
        internal MedusaInstall medusa;
        internal DriveState drive = new DriveState();
        internal AccountInfo account = new AccountInfo();   // a Medusa já tem conta? (ver AccountCheck)
        internal bool checkingAccount;
        internal bool changing;                             // já há conta, e a pessoa quer trocar
        internal string projectId = ProjectId.New();
        internal SavedProgress saved;                       // progresso de uma abertura anterior (null = começo do zero)
        internal GoogleKey key;
        internal bool importMode;
        internal bool published;
        internal string keyError;
        internal string pasteId = "", pasteSecret = "";
        internal KeyVerdict? verdict;
        internal string verdictDetail;
        internal bool verifying;
        internal bool? siteOnline;
        internal bool checkingSite;
        internal bool connecting;
        internal string connectStatus;
        internal string authLink;
        internal ConnectResult connectResult;
        bool connectWhenVerified;         // "Conectar de novo": segue sozinho se o Google aceitar a chave
        bool reopenMedusa;                // o assistente fechou a Medusa e ainda não a abriu de novo
        int accountCheck;                 // só vale a resposta da conferência mais recente
        DateTime confStamp;
        internal List<string> leftovers = new List<string>();
        internal bool trashed;
        internal bool offline;            // capturas: nada de rede, processos nem arquivos
        Connector connector;
        readonly DateTime started = DateTime.Now;
        readonly string downloads = KeyFiles.Downloads();

        // ---- controles ---------------------------------------------------------------------------
        readonly Sidebar sidebar;
        readonly Panel scroll;
        readonly Stack content;
        readonly Panel footer;
        readonly Row footerRow;
        readonly ModernButton back, next;
        readonly System.Windows.Forms.Timer poll = new System.Windows.Forms.Timer();

        public MainForm()
        {
            Text = "Assistente do Google Drive — Medusa";
            BackColor = Theme.Bg;
            ForeColor = Theme.Text;
            Font = Theme.Font(10f, FontStyle.Regular);
            AutoScaleMode = AutoScaleMode.None;
            DoubleBuffered = true;
            StartPosition = FormStartPosition.CenterScreen;
            Rectangle work = Screen.PrimaryScreen.WorkingArea;
            Size = new Size(Math.Min(U.S(1080), work.Width - U.S(40)), Math.Min(U.S(760), work.Height - U.S(40)));
            MinimumSize = new Size(U.S(620), U.S(500));
            // O mesmo ícone do arquivo (/win32icon em compilar-assistente.cmd).
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { ShowIcon = false; }
            AllowDrop = true;

            sidebar = new Sidebar(StepNames);
            sidebar.Dock = DockStyle.Left;
            sidebar.Width = U.S(250);
            sidebar.StepClicked += delegate(int i) { GoTo(i); };

            Panel main = new Panel();
            main.Dock = DockStyle.Fill;
            main.BackColor = Theme.Bg;

            footer = new Panel();
            footer.Dock = DockStyle.Bottom;
            footer.Height = U.S(72);
            footer.BackColor = Theme.Bg;
            footer.Paint += delegate(object s, PaintEventArgs e)
            {
                using (Pen p = new Pen(Theme.Line)) e.Graphics.DrawLine(p, 0, 0, footer.Width, 0);
            };
            back = new ModernButton("Voltar", ButtonKind.Secondary);
            next = new ModernButton("Próximo", ButtonKind.Primary);
            back.Click += delegate { GoTo(Math.Max(0, step - 1)); };
            next.Click += delegate { Next(); };
            footerRow = new Row(back, next);
            footerRow.AlignRight = true;
            footer.Controls.Add(footerRow);
            footer.Resize += delegate { LayoutFooter(); };

            scroll = new Panel();
            scroll.Dock = DockStyle.Fill;
            scroll.AutoScroll = true;
            scroll.BackColor = Theme.Bg;
            content = new Stack();
            content.Gap = U.S(16);
            content.BackColor = Theme.Bg;
            scroll.Controls.Add(content);
            scroll.ClientSizeChanged += delegate { Relayout(); };

            main.Controls.Add(scroll);
            main.Controls.Add(footer);
            Controls.Add(main);
            Controls.Add(sidebar);

            DragEnter += OnDragEnter;
            DragDrop += OnDragDrop;
            EnableDrop(this);

            poll.Interval = 1500;
            poll.Tick += delegate { WatchDownloads(); };
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            U.DarkTitleBar(Handle);
            U.DarkScroll(scroll.Handle);
        }

        protected override void OnLoad(EventArgs e)
        {
            base.OnLoad(e);
            if (!offline)
            {
                medusa = MedusaInstall.Locate(Path.GetDirectoryName(Application.ExecutablePath));
                if (medusa != null) Connector.CleanTemp(medusa.DataLibre);
                LoadProgress();
                poll.Start();
            }
            GoTo(0);
            if (!offline) CheckAccount();
        }

        /// <summary>Voltou para esta janela: se a Medusa mexeu na conexão nesse meio-tempo, confere de novo.</summary>
        protected override void OnActivated(EventArgs e)
        {
            base.OnActivated(e);
            if (offline || medusa == null || connecting || checkingAccount || !IsHandleCreated) return;
            if (ConfStamp() != confStamp) CheckAccount();
        }

        protected override void OnResize(EventArgs e)
        {
            base.OnResize(e);
            if (sidebar == null) return;
            bool compact = ClientSize.Width < U.S(880);
            if (compact != sidebar.Compact)
            {
                sidebar.Compact = compact;
                sidebar.Width = compact ? U.S(76) : U.S(250);
                sidebar.Invalidate();
            }
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            if (connecting && connector != null) connector.Cancel();
            if (reopenMedusa) { reopenMedusa = false; OpenMedusa(); }
            base.OnFormClosing(e);
        }

        // ---- navegação ---------------------------------------------------------------------------

        internal void GoTo(int s)
        {
            if (s < 0 || s >= StepNames.Length) return;
            bool same = s == step;
            int keep = same ? -scroll.AutoScrollPosition.Y : 0;
            step = s;
            SaveProgress();
            for (int i = 1; i < StepNames.Length; i++) sidebar.Done[i] = sidebar.Done[i] || i < s;
            sidebar.Current = s;
            sidebar.Invalidate();
            Build();
            if (!same) scroll.AutoScrollPosition = new Point(0, 0);
            else scroll.AutoScrollPosition = new Point(0, keep);
            if (s == 4 && siteOnline == null && !checkingSite && !offline) CheckSite();
            if (s == 7 && key != null && verdict == null && !verifying && !offline) VerifyKey();
        }

        void Refresh2() { GoTo(step); }

        void Next()
        {
            switch (step)
            {
                case 0: Close(); break;
                case 1: if (ProjectId.IsValid(projectId)) GoTo(2); break;
                case 5: if (published) GoTo(6); break;
                case 6: if (key != null) GoTo(7); break;
                case 7: Close(); break;
                default: GoTo(step + 1); break;
            }
        }

        void UpdateFooter()
        {
            back.Tag = step == 0 ? "hidden" : null;
            back.Visible = step != 0;
            if (step == 6 && importMode) back.Text = "Voltar ao início";
            else back.Text = "Voltar";
            // No início, cada situação já mostra o botão certo na página: o rodapé só fecha.
            next.Text = step == 0 ? "Fechar" : (step == 7 ? (connectResult != null && connectResult.Ok ? "Concluir" : "Fechar") : "Próximo");
            next.Kind = step == 0 ? ButtonKind.Secondary : ButtonKind.Primary;
            next.Invalidate();
            next.Enabled = !(step == 1 && !ProjectId.IsValid(projectId)) && !(step == 5 && !published) && !(step == 6 && key == null) && !connecting;
            LayoutFooter();
        }

        void LayoutFooter()
        {
            int pad = U.S(24);
            footerRow.SetBounds(pad, (footer.Height - U.S(40)) / 2, Math.Max(10, footer.Width - pad * 2), U.S(40));
            footerRow.PerformLayout();
        }

        void Relayout()
        {
            if (content == null) return;
            // A largura já desconta a barra vertical quando ela vai aparecer; medir pela área visível do
            // momento deixava sobrar uma barra de rolagem horizontal.
            int avail = scroll.Width, width, h;
            for (bool bar = false; ; bar = true)
            {
                if (bar) avail -= SystemInformation.VerticalScrollBarWidth;
                int sidePad = avail < U.S(560) ? U.S(20) : U.S(44);
                width = Math.Min(avail, U.S(820) + sidePad * 2);
                content.Padding = new Padding(sidePad, U.S(34), sidePad, U.S(40));
                h = content.HeightFor(width);
                if (bar || h <= scroll.Height) break;
            }
            int left = Math.Max(0, (avail - width) / 2);
            content.SetBounds(left, scroll.AutoScrollPosition.Y, width, h);
            content.PerformLayout();
        }

        // ---- construção das páginas ----------------------------------------------------------------

        static readonly Color Body = Color.FromArgb(206, 222, 216);

        RichText P(string m) { return new RichText(m, 10.5f, Body); }
        RichText Small(string m) { return new RichText(m, 9.5f, Theme.Muted); }
        RichText Strong(string m) { RichText r = new RichText(m, 11.5f, Theme.Text); r.Strong = true; return r; }

        Stack Steps(params string[] items)
        {
            Stack s = new Stack();
            s.Gap = U.S(10);
            for (int i = 0; i < items.Length; i++)
            {
                RichText r = P(items[i]);
                r.Bullet = (i + 1).ToString();
                s.Controls.Add(r);
            }
            return s;
        }

        Stack Bullets(params string[] items)
        {
            Stack s = new Stack();
            s.Gap = U.S(6);
            foreach (string it in items) { RichText r = P(it); r.Bullet = "•"; s.Controls.Add(r); }
            return s;
        }

        Card CardOf(CardKind kind, params Control[] items)
        {
            Card c = new Card(kind);
            foreach (Control it in items) if (it != null) c.Controls.Add(it);
            return c;
        }

        ModernButton Btn(string text, ButtonKind kind, Action click)
        {
            ModernButton b = new ModernButton(text, kind);
            b.Click += delegate { click(); };
            return b;
        }

        ModernButton Link(string text, string url, ButtonKind kind)
        {
            return Btn(text, kind, delegate { OpenUrl(url); });
        }

        /// <summary>Página do Google Cloud do projeto atual. O endereço é montado no clique, com o ID que valer na hora.</summary>
        ModernButton ConsoleLink(string text, string page, ButtonKind kind)
        {
            return Btn(text, kind, delegate
            {
                // No início, sem projeto conhecido, o link vai sem ID: o Google abre o último projeto usado.
                OpenUrl(Google.Console(page, step == 0 && saved == null ? null : projectId));
            });
        }

        Field Copy(string label, string value)
        {
            return new Field(label, value, false, false);
        }

        void Header(string eyebrow, string title, string subtitle)
        {
            if (eyebrow != null)
            {
                RichText e = new RichText(eyebrow, 8.5f, Theme.Accent);
                e.Strong = true;
                content.Controls.Add(e);
            }
            RichText t = new RichText(title, 19f, Theme.Text);
            t.Strong = true;
            t.LineSpacing = 1.22f;
            content.Controls.Add(t);
            if (subtitle != null) content.Controls.Add(new RichText(subtitle, 11f, Theme.Muted));
        }

        string Eyebrow { get { return "PASSO " + step + " DE 7"; } }

        void Add(params Control[] items) { foreach (Control c in items) if (c != null) content.Controls.Add(c); }

        void Build()
        {
            content.SuspendLayout();
            List<Control> old = new List<Control>();
            foreach (Control c in content.Controls) old.Add(c);
            content.Controls.Clear();
            foreach (Control c in old) c.Dispose();
            switch (step)
            {
                case 0: PageStart(); break;
                case 1: Page1(); break;
                case 2: Page2(); break;
                case 3: Page3(); break;
                case 4: Page4(); break;
                case 5: Page5(); break;
                case 6: Page6(); break;
                case 7: Page7(); break;
            }
            EnableDrop(content);
            content.ResumeLayout(false);
            UpdateFooter();
            Relayout();
        }

        // Início -----------------------------------------------------------------------------------
        void PageStart()
        {
            Header("ASSISTENTE DO GOOGLE DRIVE", "Saves da Medusa no seu Google Drive", null);
            if (medusa == null)
                Add(CardOf(CardKind.Warn,
                    P("**Não encontrei a Medusa.** Coloque este programa na pasta dela ou escolha a pasta abaixo. (Dá para fazer os passos no Google mesmo assim e escolher a pasta no final.)"),
                    new Row(Btn("Escolher a pasta da Medusa…", ButtonKind.Secondary, ChooseMedusa))));

            if (checkingAccount)
                Add(CardOf(CardKind.Plain, new Busy("Conferindo a conta do Google Drive desta Medusa…")));
            else AccountCard();

            bool startOptions = changing;
            if (!checkingAccount)
                switch (account.State)
                {
                    case Account.NoMedusa:
                    case Account.None: startOptions = true; break;
                    case Account.KeyGone: startOptions = true; break;
                    case Account.Incomplete: startOptions = !HasOwnKey || changing; break;
                    case Account.Connected:
                    case Account.Busy:
                    case Account.Problem: startOptions = drive.SharedClient || changing; break;
                }
            if (startOptions) StartOptions();
            else if (account.State == Account.Connected && !drive.SharedClient)
            {
                for (int i = 1; i < StepNames.Length; i++) sidebar.Done[i] = true;
                sidebar.Invalidate();
            }

            if (medusa != null)
                Add(Small("Medusa em `" + medusa.Folder + "`" + (medusa.Portable ? " (portátil)" : "")),
                    new Row(Btn("Usar outra pasta", ButtonKind.Ghost, ChooseMedusa)));
        }

        bool HasOwnKey { get { return drive != null && !string.IsNullOrEmpty(drive.ClientId) && !string.IsNullOrEmpty(drive.ClientSecret); } }

        /// <summary>Diz se a Medusa já tem conta e oferece só o que serve para essa situação.</summary>
        void AccountCard()
        {
            ModernButton again = Btn("Conferir de novo", ButtonKind.Secondary, CheckAccount);
            ModernButton change = changing ? null : Btn("Usar outra conta ou chave", ButtonKind.Ghost, delegate { changing = true; Refresh2(); });
            switch (account.State)
            {
                case Account.NoMedusa: return;

                case Account.None:
                    Add(CardOf(CardKind.Plain, Strong("Esta Medusa ainda não tem conta do Google Drive"),
                        P("O assistente cria uma chave do Google só sua e conecta a conta. Leva uns 5 minutos e só precisa ser feito uma vez.")));
                    return;

                case Account.Unreadable:
                    Add(CardOf(CardKind.Error, Strong("Não consegui ver se há uma conta"),
                        P(account.Detail + " Por isso, não dá para afirmar se a Medusa está conectada, e não vou mexer nesse arquivo."),
                        new Row(again)));
                    return;

                case Account.Incomplete:
                    Add(CardOf(CardKind.Warn, Strong("A conexão ficou pela metade"),
                        P(HasOwnKey
                            ? "A chave `" + ShortId(drive.ClientId) + "` está na Medusa, mas falta a autorização da conta Google."
                            : "Há uma conexão sem autorização da conta Google. Ela não serve para salvar; crie a sua chave para refazer."),
                        HasOwnKey ? new Row(Btn("Autorizar a conta", ButtonKind.Primary, ConnectAgain), change) : null));
                    return;

                case Account.Connected:
                    if (drive.SharedClient)
                    {
                        Add(CardOf(CardKind.Warn, Strong("Conta conectada, mas com a chave compartilhada do Rclone" + Who(" — ")),
                            P("Essa chave é dividida com o mundo todo: é lenta e limitada. Crie a sua para substituí-la.")));
                        return;
                    }
                    bool? option = offline ? optionForTests : medusa.DriveOption();
                    bool off = option == false;
                    Add(CardOf(off ? CardKind.Warn : CardKind.Ok,
                        Strong(off ? "Conta conectada, mas a Medusa não está salvando nela" : "Tudo certo: a Medusa já tem conta" + Who(" — ")),
                        P(off ? "O Google Drive respondeu agora" + Who(" para ") + ", só que **Salvar no meu Google Drive** está desmarcado nos Ajustes."
                              : "O Google Drive respondeu agora. Não é preciso fazer mais nada."),
                        Small("Chave: `" + ShortId(drive.ClientId) + "`"),
                        off && KnowsRequest ? new Row(Btn("Ligar e abrir a Medusa", ButtonKind.Primary, EnableAndOpen)) : null,
                        new Row(Btn("Salvar a chave para outro PC", ButtonKind.Secondary, ExportFromConf),
                                Link("Gerenciar acesso no Google", Google.ManageAccess, ButtonKind.Ghost), change)));
                    return;

                case Account.Busy:
                    Add(CardOf(CardKind.Warn, Strong("Conta conectada, mas o limite de uso da chave estourou agora" + Who(" — ")),
                        P(drive.SharedClient
                            ? "A Medusa usa a chave compartilhada do Rclone. Muita gente divide o mesmo limite, e o Google recusou o pedido deste minuto. Quando isso acontece, os saves podem demorar ou falhar. Crie a sua chave para ter um limite só seu."
                            : "O Google aceitou a conta e recusou só o pedido deste minuto. Espere um pouco e confira de novo."),
                        new Row(again, drive.SharedClient ? null : change)));
                    return;

                case Account.Expired:
                    Add(CardOf(CardKind.Error, Strong("O Google não aceita mais o acesso desta Medusa"),
                        P("Os saves não estão indo para o Drive. Isso acontece quando o acesso é removido na conta Google ou quando o app ficou em modo “Teste”: nele, o Google desconecta a cada 7 dias."),
                        HasOwnKey ? P("Antes de conectar, confira se o app está **Em produção**; a chave continua a mesma, e os saves que já estão no Drive também.") : null,
                        HasOwnKey ? new Row(Btn("Conectar de novo", ButtonKind.Primary, ConnectAgain),
                                            ConsoleLink("Ver se está em produção", "auth/audience", ButtonKind.Secondary), change)
                                  : new Row(Btn("Criar minha chave", ButtonKind.Primary, StartNew))));
                    return;

                case Account.KeyGone:
                    Add(CardOf(CardKind.Error, Strong("A chave desta Medusa não existe mais no Google"),
                        P("O Google não reconhece a chave `" + ShortId(drive.ClientId) + "`: o projeto ou a chave foi apagado, ou o segredo mudou. É preciso carregar outra.")));
                    return;

                case Account.ApiOff:
                    Add(CardOf(CardKind.Error, Strong("A API do Google Drive está desligada no seu projeto"),
                        P("A conta está certa; falta só ativar a API. Depois de ativar, espere 1 minuto e confira de novo."),
                        new Row(ConsoleLink("Abrir a API do Drive", "apis/library/drive.googleapis.com", ButtonKind.Primary), again)));
                    return;

                case Account.Offline:
                case Account.Unchecked:
                    Add(CardOf(CardKind.Info, Strong("Há uma conta gravada, mas não consegui confirmar agora"),
                        P("O Google não respondeu. Confira a internet. Nada foi alterado."),
                        Small(drive.SharedClient ? "Chave compartilhada do Rclone." : "Chave: `" + ShortId(drive.ClientId) + "`"),
                        new Row(again)));
                    return;

                default:
                    Add(CardOf(CardKind.Warn, Strong("Há uma conta gravada, mas o Google Drive deu um erro"),
                        P((string.IsNullOrEmpty(account.Detail) ? "O motivo não foi informado." : account.Detail) + " Nada foi alterado."),
                        new Row(again, HasOwnKey ? Btn("Conectar de novo", ButtonKind.Secondary, ConnectAgain) : null, drive.SharedClient ? null : change)));
                    return;
            }
        }

        internal bool? optionForTests;
        bool KnowsRequest { get { return offline || (medusa != null && medusa.KnowsRequest); } }
        string Who(string before) { return account.Email == null ? "" : before + Shown(account.Email); }
        /// <summary>Os asteriscos da máscara seriam lidos como marcação de negrito (ver RichText).</summary>
        static string Shown(string email) { return email.Replace('*', '•'); }

        void StartOptions()
        {
            bool resume = saved != null && !saved.Done;
            if (resume)
                Add(CardOf(CardKind.Info, Strong("Você parou no passo " + saved.Step + ": " + StepNames[saved.Step].Substring(3).ToLower()),
                    P("Projeto no Google: `" + saved.ProjectId + "`"),
                    new Row(Btn("Continuar do passo " + saved.Step, ButtonKind.Primary, delegate { importMode = false; GoTo(saved.Step); }),
                            Btn("Começar outro projeto", ButtonKind.Ghost, StartNew))));
            bool sameProject = !resume && saved != null && account.State == Account.KeyGone;
            if (sameProject)
                Add(CardOf(CardKind.Info, P("Você criou a chave no projeto `" + saved.ProjectId + "`. Se ele ainda existe no Google, basta criar outra chave nele: ela enxerga os saves já enviados."),
                    new Row(Btn("Criar outra chave neste projeto", ButtonKind.Primary, delegate
                    {
                        saved.Done = false; saved.StartedUtc = DateTime.UtcNow;
                        importMode = false; key = null; connectResult = null;
                        GoTo(6);
                    }))));
            Add(new Row(
                resume ? null : Btn(sameProject ? "Começar outro projeto" : "Criar minha chave", sameProject ? ButtonKind.Secondary : ButtonKind.Primary, StartNew),
                Btn("Já tenho a chave (de outro PC)", ButtonKind.Secondary, delegate { importMode = true; GoTo(6); })));
            Add(Small("Para criar a chave: uma conta Google de maior de 18 anos e um navegador. Não precisa de cartão nem tem custo. Em outro PC, use a **mesma** chave: cada chave só enxerga os arquivos que ela mesma criou no Drive."));
        }

        // 1 ----------------------------------------------------------------------------------------
        void Page1()
        {
            Header(Eyebrow, "Criar um projeto no Google Cloud", "O projeto é a “pasta” do Google onde a sua chave vai ficar.");
            Add(Steps(
                "Clique em **Abrir o Google Cloud** e entre com a conta Google onde os saves vão ficar.",
                "Se for a primeira vez no Google Cloud, aceite os termos de serviço.",
                "Em **Nome do projeto**, cole o nome abaixo.",
                "Logo abaixo aparece o **ID do projeto**: clique em **Editar** e cole o ID abaixo. Depois de criado, ele não muda mais.",
                "Clique em **Criar** e espere alguns segundos."));
            Add(Copy("Nome do projeto", "Medusa Saves"));
            ProjectField("ID do projeto", true);
            Add(new Row(Link("Abrir o Google Cloud", "https://console.cloud.google.com/projectcreate", ButtonKind.Primary)));
            Add(CardOf(CardKind.Info,
                P("Se o Google disser que o ID já está em uso, clique em **Gerar outro ID** e cole de novo."),
                P("Criou sem trocar o ID? Copie o endereço da página do Google Cloud e cole no campo acima: o assistente tira o ID certo dele."),
                Small("Este ID fica guardado. Se você fechar o assistente, ele continua com o mesmo projeto.")));
        }

        /// <summary>Campo do ID: aceita o ID ou o endereço da página do Google Cloud. Os links seguem o que está aqui.</summary>
        void ProjectField(string label, bool canGenerate)
        {
            Field id = new Field(label, projectId, true, false);
            RichText problem = new RichText("", 9.5f, Theme.Error);
            problem.Tag = "hidden";
            if (canGenerate)
                id.AddExtra(Btn("Gerar outro ID", ButtonKind.Secondary, delegate { projectId = ProjectId.New(); saved = null; Refresh2(); }));
            id.Box.TextChanged += delegate
            {
                string text = ProjectId.FromText(id.Box.Text);
                string why = ProjectId.Problem(text);
                if (why == null)
                {
                    projectId = text;
                    SaveProgress();
                    if (id.Box.Text != text) // colou o endereço: fica só o ID
                    {
                        id.Box.Text = text;
                        id.Box.SelectionStart = text.Length;
                        if (!canGenerate) UI(Refresh2); // o passo 2 mostra o ID também no texto
                        return;
                    }
                }
                problem.Markup = why ?? "";
                problem.Tag = why == null ? "hidden" : null;
                problem.Visible = why != null;
                next.Enabled = why == null;
                Relayout();
            };
            Add(id, problem);
        }

        // 2 ----------------------------------------------------------------------------------------
        void Page2()
        {
            Header(Eyebrow, "Ativar a API do Google Drive", "Isso permite que a sua chave converse com o Google Drive.");
            Add(Steps(
                "Clique em **Abrir a API do Drive**.",
                "Confira se no topo da página aparece o projeto **Medusa Saves** (`" + projectId + "`).",
                "Clique em **Ativar** (Enable) e espere terminar."));
            Add(new Row(ConsoleLink("Abrir a API do Drive", "apis/library/drive.googleapis.com", ButtonKind.Primary)));
            Add(CardOf(CardKind.Info, P("Se aparecer **Gerenciar** (Manage) no lugar de **Ativar**, a API já está ativada: pode avançar.")));
            Add(P("O Google disse que o projeto não existe, ou abriu outro? Escolha o **Medusa Saves** no topo da página do Google, copie o endereço e cole aqui:"));
            ProjectField("ID do projeto em uso", false);
        }

        // 3 ----------------------------------------------------------------------------------------
        void Page3()
        {
            Header(Eyebrow, "Configurar a tela de permissão", "É a tela que aparece quando você autoriza a Medusa a usar o seu Drive. Só você vai vê-la.");
            Add(Steps(
                "Clique em **Abrir a configuração** e depois em **Começar** (Get started).",
                "Informações do app: cole o nome abaixo e, em **E-mail para suporte do usuário**, escolha o seu e-mail. Clique em **Próxima**.",
                "Público-alvo: escolha **Externo** (External). Clique em **Próxima**.",
                "Dados de contato: digite o seu e-mail. Clique em **Próxima**.",
                "Marque que concorda com a política de dados do Google e clique em **Criar**."));
            Add(Copy("Nome do app", "Medusa Saves"));
            Add(new Row(ConsoleLink("Abrir a configuração", "auth/overview", ButtonKind.Primary)));
            Add(CardOf(CardKind.Info, P("Não é preciso enviar logotipo, adicionar escopos nem pedir verificação ao Google.")));
        }

        // 4 ----------------------------------------------------------------------------------------
        void Page4()
        {
            Header(Eyebrow, "Site e política de privacidade",
                "Para publicar o app, o Google exige o endereço de uma página inicial e de uma política de privacidade. Use as páginas oficiais da Medusa:");
            Add(Steps(
                "Clique em **Abrir Branding**.",
                "Em **Domínio do app**, cole a página inicial e o link da política de privacidade abaixo.",
                "Em **Domínios autorizados**, clique em **Adicionar domínio** e cole o domínio abaixo.",
                "Clique em **Salvar**, no fim da página."));
            Add(Copy("Página inicial do aplicativo", Google.HomePage));
            Add(Copy("Link da Política de Privacidade", Google.PrivacyPage));
            Add(Copy("Domínio autorizado", Google.Domain));
            Add(new Row(ConsoleLink("Abrir Branding", "auth/branding", ButtonKind.Primary),
                        Link("Ver a política", Google.PrivacyPage, ButtonKind.Secondary)));
            if (siteOnline == null)
                Add(CardOf(CardKind.Plain, new Busy("Conferindo se as páginas da Medusa estão no ar…")));
            else if (siteOnline == false)
                Add(CardOf(CardKind.Warn,
                    P("A política de privacidade da Medusa não abriu agora. Confira a sua internet; se continuar, avise o projeto (github.com/krizmi7/medusa). Sem esse link no ar, o Google não deixa publicar o app."),
                    new Row(Btn("Conferir de novo", ButtonKind.Secondary, delegate { siteOnline = null; CheckSite(); Refresh2(); }))));
            else
                Add(CardOf(CardKind.Ok, P("✓ As páginas oficiais da Medusa estão no ar.")));
            Add(CardOf(CardKind.Warn, P("Deixe o **logotipo** em branco: com logotipo, o Google passa a exigir uma verificação do app.")));
        }

        // 5 ----------------------------------------------------------------------------------------
        void Page5()
        {
            Header(Eyebrow, "Publicar o app (muito importante)", "Publicando o app, a conexão com o Drive fica permanente: você conecta uma vez e pronto.");
            Add(CardOf(CardKind.Warn, P("**Não pule esta etapa:** sem publicar, o app fica em modo “Teste” e aí, sim, o Google desconecta o Drive a cada 7 dias.")));
            Add(Steps(
                "Clique em **Abrir Público-alvo**.",
                "Em **Status de publicação**, clique em **Publicar app** (Publish app) e confirme.",
                "O status deve mudar para **Em produção** (In production)."));
            Add(new Row(ConsoleLink("Abrir Público-alvo", "auth/audience", ButtonKind.Primary)));
            Add(CardOf(CardKind.Info,
                P("Se o botão **Publicar app** estiver cinza, falta algo no Branding: volte ao passo 4 e confira os três campos."),
                Small("A Medusa só pede acesso aos arquivos que ela mesma cria no seu Drive (permissão `drive.file`), a mais restrita do Google Drive. Ela não enxerga seus outros arquivos.")));
            CheckBox done = new CheckBox();
            done.Text = "Publiquei e o status está “Em produção”";
            done.Checked = published;
            done.ForeColor = Theme.Text;
            done.Font = Theme.Font(10.5f, FontStyle.Bold);
            done.BackColor = Theme.Bg;
            done.FlatStyle = FlatStyle.Standard;
            done.Height = U.S(34);
            done.Cursor = Cursors.Hand;
            done.CheckedChanged += delegate { published = done.Checked; SaveProgress(); UpdateFooter(); };
            Add(done);
        }

        // 6 ----------------------------------------------------------------------------------------
        void Page6()
        {
            if (importMode)
                Header("JÁ TENHO A CHAVE", "Carregar a chave", "Use o arquivo **medusa-chave-google.json** salvo no outro PC, ou o arquivo JSON baixado do Google.");
            else
            {
                Header(Eyebrow, "Criar e baixar a chave", null);
                Add(Steps(
                    "Clique em **Abrir a criação da chave**.",
                    "Em **Tipo de aplicativo**, escolha **App para computador** (Desktop app).",
                    "Em **Nome**, pode deixar o sugerido. Clique em **Criar**.",
                    "Na janela que abrir, clique em **Baixar JSON** (Download JSON). O Google só mostra essa janela uma vez!"));
                Add(new Row(ConsoleLink("Abrir a criação da chave", "auth/clients/create", ButtonKind.Primary)));
            }

            if (key != null)
                Add(CardOf(CardKind.Ok,
                    P("✓ **Chave carregada:** `" + ShortId(key.ClientId) + "`"),
                    string.IsNullOrEmpty(key.ProjectId) ? null : Small("Projeto no Google: `" + key.ProjectId + "`"),
                    Small(key.SourceFile != null ? "Arquivo: `" + key.SourceFile + "`" : "Chave digitada.")));
            else if (!importMode)
                Add(CardOf(CardKind.Plain, new Busy("Aguardando o arquivo na pasta Downloads…"),
                    Small("Assim que você baixar, a chave aparece aqui sozinha.")));
            if (keyError != null) Add(CardOf(CardKind.Error, P(keyError)));

            Add(new Row(Btn("Escolher o arquivo…", ButtonKind.Secondary, ChooseKeyFile)));
            Add(Small("Você também pode arrastar o arquivo para esta janela."));

            Field id = new Field("Client ID", pasteId, true, false);
            Field secret = new Field("Client Secret", pasteSecret, true, true);
            id.Box.TextChanged += delegate { pasteId = id.Box.Text; };
            secret.Box.TextChanged += delegate { pasteSecret = secret.Box.Text; };
            id.Copy.Tag = "hidden"; id.Copy.Visible = false;
            secret.Copy.Tag = "hidden"; secret.Copy.Visible = false;
            Add(CardOf(CardKind.Plain, Strong("Ou cole os dados"), id, secret,
                new Row(Btn("Usar estes dados", ButtonKind.Secondary, delegate
                {
                    try { SetKey(GoogleKey.FromFields(pasteId, pasteSecret)); }
                    catch (KeyException e) { keyError = e.Message; Refresh2(); }
                }))));
        }

        // 7 ----------------------------------------------------------------------------------------
        void Page7()
        {
            Header(importMode ? "ÚLTIMO PASSO" : Eyebrow, "Conectar a Medusa ao Google Drive", null);
            if (key == null)
            {
                Add(CardOf(CardKind.Error, P("Nenhuma chave carregada. Volte ao passo 6.")),
                    new Row(Btn("Ir para o passo 6", ButtonKind.Secondary, delegate { GoTo(6); })));
                return;
            }

            // Conferência da chave no Google
            if (verifying || verdict == null)
                Add(CardOf(CardKind.Plain, new Busy("Conferindo a chave `" + ShortId(key.ClientId) + "` com o Google…")));
            else if (verdict == KeyVerdict.Accepted)
                Add(CardOf(CardKind.Ok, P("✓ O Google reconheceu a chave `" + ShortId(key.ClientId) + "`.")));
            else if (verdict == KeyVerdict.Rejected)
                Add(CardOf(CardKind.Error, P("✗ O Google recusou esta chave (o Client ID não existe ou o Secret não confere). Volte ao passo 6 e baixe o arquivo de novo.")));
            else if (verdict == KeyVerdict.WrongType)
                Add(CardOf(CardKind.Error, P("✗ Esta chave não é do tipo **App para computador**. Volte ao passo 6 e crie uma desse tipo.")));
            else
                Add(CardOf(CardKind.Warn,
                    P("Não foi possível conferir a chave agora (sem internet?). Você pode tentar conectar mesmo assim." + (verdictDetail != null ? " " + verdictDetail : "")),
                    new Row(Btn("Conferir de novo", ButtonKind.Secondary, delegate { verdict = null; VerifyKey(); Refresh2(); }))));

            if (medusa == null)
            {
                Add(CardOf(CardKind.Warn, P("Não encontrei a Medusa. Escolha a pasta onde está o **Medusa.exe**."),
                    new Row(Btn("Escolher a pasta da Medusa…", ButtonKind.Secondary, ChooseMedusa))));
                return;
            }

            if (connectResult != null && connectResult.Ok)
            {
                Add(CardOf(CardKind.Ok, Strong("Pronto! A Medusa está conectada" + (connectResult.Email == null ? "" : " — " + Shown(connectResult.Email))),
                    P(connectResult.WillEnable
                        ? (connectResult.ClosedMedusa ? "Ela foi aberta de novo e já está ligando **Salvar no meu Google Drive** sozinha."
                                                      : "Ao abrir, ela liga **Salvar no meu Google Drive** sozinha.")
                        : "O Google Drive respondeu com a sua chave.")));
                FinishBlocks();
                return;
            }

            if (connecting)
            {
                Row row = new Row();
                if (authLink != null) row.Controls.Add(Btn("O navegador não abriu? Clique aqui", ButtonKind.Ghost, delegate { OpenUrl(authLink); }));
                row.Controls.Add(Btn("Cancelar", ButtonKind.Secondary, delegate { if (connector != null) connector.Cancel(); }));
                Add(CardOf(CardKind.Plain, new Busy(connectStatus ?? "Preparando…"),
                    P("No navegador: escolha a sua conta Google e clique em **Continuar** / **Permitir**. Depois volte para esta janela."),
                    row));
                return;
            }

            if (checkingAccount)
            {
                Add(CardOf(CardKind.Plain, new Busy("Conferindo a conta que esta Medusa já tem…")));
                return;
            }

            bool sameKey = drive.Configured && drive.ClientId == key.ClientId;
            bool works = account.State == Account.Connected;
            if (sameKey && works && connectResult == null && !changing)
            {
                Add(CardOf(CardKind.Ok, P("✓ Esta Medusa já está conectada com esta chave" + Who(" — ") + ".")));
                FinishBlocks();
                return;
            }
            if (account.State == Account.Unreadable)
            {
                Add(CardOf(CardKind.Error, P(account.Detail + " Por segurança, não vou mexer nele."),
                    new Row(Btn("Conferir de novo", ButtonKind.Secondary, CheckAccount))));
                return;
            }

            if (connectResult != null && !connectResult.Ok)
                Add(CardOf(connectResult.Cancelled ? CardKind.Warn : CardKind.Error, P(connectResult.Message)));

            // Troca de uma conta que funciona (ou que não deu para conferir) por outra chave.
            bool replacing = drive.HasToken && !sameKey && account.State != Account.Expired && account.State != Account.KeyGone;
            if (replacing && !KnowsRequest)
            {
                Add(CardOf(CardKind.Info,
                    P("Esta Medusa já tem uma conta do Google Drive" + Who(" (") + (account.Email == null ? "" : ")") + ". Nesta versão, a troca de chave é feita por ela mesma, que junta os dados das duas:"),
                    Steps("Abra a Medusa → **Ajustes** → **Salvar no Drive**.",
                          "Em **Usar meu próprio Client ID do Google**, escolha o arquivo desta chave.",
                          "Autorize no navegador."),
                    new Row(Btn("Abrir a Medusa", ButtonKind.Primary, OpenMedusa))));
                LeftoverBlock(true);
                OtherPcBlock();
                return;
            }
            if (replacing)
                Add(CardOf(CardKind.Warn, Strong("Esta Medusa já tem uma conta" + Who(" — ")),
                    P("Ao conectar, a chave nova entra no lugar da atual. Os saves que a chave antiga enviou continuam no Drive, mas **a chave nova não os enxerga**: a Medusa volta a enviar os deste PC conforme você joga."),
                    Small("A conexão atual só é trocada depois que o Google confirmar a nova.")));

            Add(P("Ao clicar em **Conectar**, o navegador abre para você entrar na conta Google e permitir o acesso. Se a Medusa estiver aberta, ela fecha por um instante no final e abre de novo."));
            Add(CardOf(CardKind.Info, P("Se aparecer **O Google não verificou este app**, clique em **Avançado** e depois em **Acessar Medusa Saves**: o app é seu, criado por você nos passos anteriores.")));
            ModernButton connect = Btn(connectResult != null ? "Tentar de novo" : (replacing ? "Conectar e trocar a chave" : "Conectar ao Google Drive"), ButtonKind.Primary, Connect);
            connect.Enabled = verdict != KeyVerdict.Rejected && verdict != KeyVerdict.WrongType;
            Add(new Row(connect));
        }

        void FinishBlocks()
        {
            bool automatic = connectResult != null && connectResult.WillEnable;
            if (!automatic && (offline ? optionForTests : medusa.DriveOption()) != true)
                Add(CardOf(CardKind.Plain, Strong("Falta só um clique na Medusa"),
                    Steps("Abra a Medusa.", "Vá em **Ajustes** → **Salvar no Drive**.",
                          "Marque **Salvar no meu Google Drive** (se já estiver marcado, está tudo certo)."),
                    new Row(Btn("Abrir a Medusa", ButtonKind.Primary, OpenMedusa))));
            else if (!automatic || !connectResult.ClosedMedusa)
                Add(new Row(Btn("Abrir a Medusa", ButtonKind.Primary, OpenMedusa)));

            Add(CardOf(CardKind.Info, Strong("Cuide da pasta da Medusa"),
                P("A autorização do Google fica salva na pasta de dados da Medusa" + (medusa.Portable ? " (a pasta `dados`, ao lado do Medusa.exe)" : "") +
                  ". Quem copiar essa pasta consegue mexer nos saves da Medusa no seu Drive — e só neles: seus outros arquivos, e-mails e fotos continuam fora de alcance."),
                P(medusa.Portable
                    ? "Você usa a Medusa portátil. Se perder o pen drive ou o PC, remova o acesso pelo botão abaixo: a autorização salva para de funcionar na hora."
                    : "Se perder o PC ou desconfiar de algo, remova o acesso pelo botão abaixo: a autorização salva para de funcionar na hora."),
                new Row(Link("Gerenciar acesso no Google", Google.ManageAccess, ButtonKind.Secondary))));
            LeftoverBlock(false);
            OtherPcBlock();
        }

        void LeftoverBlock(bool afterPasting)
        {
            if (trashed)
            {
                Add(CardOf(CardKind.Ok, P("✓ O arquivo da chave foi para a Lixeira.")));
                return;
            }
            if (leftovers.Count == 0) return;
            Stack list = new Stack();
            list.Gap = U.S(4);
            foreach (string f in leftovers) { RichText r = Small("`" + f + "`"); r.Bullet = "•"; list.Controls.Add(r); }
            Add(CardOf(CardKind.Warn, Strong("Apague o arquivo da chave"),
                P((afterPasting ? "Depois de colar os dados na Medusa e conectar, o arquivo da chave nos Downloads não é mais necessário" :
                   "O arquivo que você baixou do Google ainda está no PC" + (leftovers.Count > 1 ? " (com cópias)" : "") + ". A Medusa já tem o que precisa, então ele não é mais necessário") +
                  " — e é melhor não deixá-lo solto por aí."),
                list,
                Small("Vai usar a Medusa em outro PC? Antes, clique em **Salvar a chave para outro PC**. O arquivo vai para a Lixeira, de onde pode ser restaurado."),
                new Row(Btn(leftovers.Count > 1 ? "Mover os arquivos para a Lixeira" : "Mover o arquivo para a Lixeira", ButtonKind.Danger, TrashLeftovers))));
        }

        void OtherPcBlock()
        {
            Add(CardOf(CardKind.Plain, Strong("Vai usar a Medusa em outro PC?"),
                P("Salve a chave num arquivo e, no outro PC, abra este assistente e escolha **Já tenho a chave**. Use sempre a mesma chave: com outra, a Medusa não enxerga os saves já enviados."),
                new Row(Btn("Salvar a chave para outro PC", ButtonKind.Secondary, delegate { ExportKey(key); })),
                Small("Não publique esse arquivo. Ele não dá acesso aos seus arquivos, mas identifica o seu app no Google.")));
        }

        static string ShortId(string id)
        {
            if (string.IsNullOrEmpty(id)) return "";
            int dot = id.IndexOf(".apps.");
            string head = dot > 0 ? id.Substring(0, dot) : id;
            return head.Length > 22 ? head.Substring(0, 12) + "…" + head.Substring(head.Length - 6) : head;
        }

        // ---- ações -------------------------------------------------------------------------------

        void UI(Action a)
        {
            if (IsDisposed) return;
            try { BeginInvoke(a); } catch { }
        }

        void Background(Action work)
        {
            ThreadPool.QueueUserWorkItem(delegate { try { work(); } catch { } });
        }

        // ---- a Medusa já tem conta? ----------------------------------------------------------------

        DateTime ConfStamp()
        {
            try { return medusa != null && File.Exists(medusa.Conf) ? File.GetLastWriteTimeUtc(medusa.Conf) : DateTime.MinValue; }
            catch { return DateTime.MinValue; }
        }

        /// <summary>Lê o arquivo na hora e, se houver autorização gravada, pergunta ao Google se ela ainda vale.</summary>
        void CheckAccount()
        {
            MedusaInstall m = medusa;
            int mine = ++accountCheck;
            confStamp = ConfStamp();
            drive = DriveState.Read(m);
            account = new AccountInfo();
            account.State = AccountCheck.FromFile(m, drive);
            account.Detail = drive.ReadProblem;
            checkingAccount = account.State == Account.Unchecked;
            if (checkingAccount)
                Background(delegate
                {
                    AccountInfo info = AccountCheck.Live(m);
                    UI(delegate
                    {
                        if (mine != accountCheck) return;
                        checkingAccount = false;
                        account = info;
                        if (step == 0 || (step == 7 && !connecting)) Refresh2();
                    });
                });
            if (step == 0 || (step == 7 && !connecting)) Refresh2();
        }

        /// <summary>Mesma chave que já está na Medusa: só falta autorizar de novo no navegador.</summary>
        void ConnectAgain()
        {
            try
            {
                SetKey(GoogleKey.FromFields(drive.ClientId, drive.ClientSecret));
                importMode = true;
                connectWhenVerified = true;
                GoTo(7);
            }
            catch (KeyException e)
            {
                MessageBox.Show(this, "A chave gravada na Medusa está com problema: " + e.Message, "Assistente do Google Drive", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }

        void EnableAndOpen()
        {
            // Com a Medusa aberta, ela só veria o pedido na próxima abertura: fecha (pelo caminho normal) e abre.
            MedusaInstall m = medusa;
            UseWaitCursor = true;
            Background(delegate
            {
                bool asked = m.AskToEnable();
                bool closed = asked && m.AskToQuit(25);
                UI(delegate
                {
                    UseWaitCursor = false;
                    if (closed) { OpenMedusa(); Close(); return; }
                    MessageBox.Show(this, asked ? "Feche a Medusa e abra de novo: ela liga a opção ao abrir." : "Não consegui avisar a Medusa. Marque a opção em Ajustes → Salvar no Drive.",
                        "Assistente do Google Drive", MessageBoxButtons.OK, MessageBoxIcon.Information);
                });
            });
        }

        // ---- progresso -----------------------------------------------------------------------------

        void LoadProgress()
        {
            SavedProgress p = SavedProgress.Load(SavedProgress.PathFor(medusa));
            if (p == null) return;
            saved = p;
            projectId = p.ProjectId;
            published = p.Published;
            if (!p.Done) for (int i = 1; i < p.Step; i++) sidebar.Done[i] = true;
        }

        /// <summary>Guarda o ID a partir do passo 1 (é quando a pessoa o copia para o Google).</summary>
        void SaveProgress()
        {
            if (offline || importMode || step < 1) return;
            if (saved == null) { saved = new SavedProgress(); saved.StartedUtc = DateTime.UtcNow; }
            saved.ProjectId = projectId;
            saved.Step = step;
            saved.Published = published;
            saved.Done = connectResult != null && connectResult.Ok;
            saved.Save(SavedProgress.PathFor(medusa));
        }

        /// <summary>Projeto novo, sempre com ID novo: o Google não aceita um ID que já foi usado, nem de
        /// projeto apagado, e outra conta Google não enxerga o projeto da anterior.</summary>
        void StartNew()
        {
            projectId = ProjectId.New();
            published = false;
            saved = null;
            key = null; verdict = null; connectResult = null;
            importMode = false;
            for (int i = 1; i < StepNames.Length; i++) sidebar.Done[i] = false;
            GoTo(1);
        }

        void CheckSite()
        {
            checkingSite = true;
            Background(delegate
            {
                bool ok = Google.PageOnline(Google.PrivacyPage) && Google.PageOnline(Google.HomePage);
                UI(delegate { checkingSite = false; siteOnline = ok; if (step == 4) Refresh2(); });
            });
        }

        void VerifyKey()
        {
            GoogleKey k = key;
            if (k == null) return;
            verifying = true;
            Background(delegate
            {
                string detail;
                KeyVerdict v = Google.Verify(k, out detail);
                UI(delegate
                {
                    if (key != k) return;
                    verifying = false; verdict = v; verdictDetail = detail;
                    bool go = connectWhenVerified && v == KeyVerdict.Accepted && step == 7;
                    connectWhenVerified = false;
                    if (go) Connect();
                    else if (step == 7) Refresh2();
                });
            });
        }

        internal void SetKey(GoogleKey k)
        {
            key = k;
            keyError = null;
            verdict = null;
            verdictDetail = null;
            verifying = false; // a conferência de uma chave anterior não vale para esta
            connectWhenVerified = false;
            connectResult = null;
            trashed = false;
            if (!string.IsNullOrEmpty(k.ProjectId) && ProjectId.IsValid(k.ProjectId)) projectId = k.ProjectId;
            leftovers = offline ? leftovers : KeyFiles.Leftovers(k, downloads);
            if (step == 6) Refresh2();
        }

        void WatchDownloads()
        {
            if (step != 6 || key != null) return;
            if (importMode) return;
            DateTime any = started.AddMinutes(-15);
            DateTime since = saved != null && saved.StartedUtc < any.ToUniversalTime() ? saved.StartedUtc : any.ToUniversalTime();
            GoogleKey k = KeyFiles.NewestDownloaded(downloads, since, projectId, any);
            if (k != null) SetKey(k);
        }

        void ChooseKeyFile()
        {
            using (OpenFileDialog d = new OpenFileDialog())
            {
                d.Title = "Escolha o arquivo da chave do Google";
                d.Filter = "Chave do Google (*.json)|*.json|Todos os arquivos|*.*";
                if (Directory.Exists(downloads)) d.InitialDirectory = downloads;
                if (d.ShowDialog(this) != DialogResult.OK) return;
                LoadKeyFile(d.FileName);
            }
        }

        void LoadKeyFile(string path)
        {
            try { SetKey(GoogleKey.FromFile(path)); if (step != 6 && step != 7) GoTo(6); }
            catch (KeyException e) { keyError = e.Message; if (step != 6) GoTo(6); else Refresh2(); }
        }

        void ChooseMedusa()
        {
            using (FolderBrowserDialog d = new FolderBrowserDialog())
            {
                d.Description = "Escolha a pasta onde está o Medusa.exe";
                if (medusa != null) d.SelectedPath = medusa.Folder;
                if (d.ShowDialog(this) != DialogResult.OK) return;
                MedusaInstall m = MedusaInstall.Find(d.SelectedPath);
                if (m == null)
                {
                    MessageBox.Show(this, "Não encontrei o Medusa.exe e o Rclone (resources\\libre\\rclone.exe) nessa pasta.", "Pasta da Medusa", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    return;
                }
                medusa = m;
                if (saved == null) LoadProgress(); else SaveProgress();
                CheckAccount();
            }
        }

        void Connect()
        {
            if (medusa == null || key == null || connecting) return;
            connecting = true;
            authLink = null;
            connectStatus = "Preparando…";
            connector = new Connector(medusa, key);
            connector.Progress = delegate(string s) { UI(delegate { connectStatus = s; if (step == 7) Refresh2(); }); };
            connector.AuthLink = delegate(string l) { UI(delegate { if (authLink == null) { authLink = l; if (step == 7) Refresh2(); } }); };
            Refresh2();
            Connector c = connector;
            Thread t = new Thread(delegate()
            {
                ConnectResult r = c.Run();
                UI(delegate
                {
                    connecting = false;
                    connectResult = r;
                    connector = null;
                    reopenMedusa = r.ClosedMedusa;
                    leftovers = KeyFiles.Leftovers(key, downloads);
                    if (r.Ok)
                    {
                        for (int i = 1; i < StepNames.Length; i++) sidebar.Done[i] = true;
                        // O Drive acabou de responder com esta conta: não precisa perguntar de novo.
                        accountCheck++;
                        checkingAccount = false;
                        changing = false;
                        drive = DriveState.Read(medusa);
                        account = new AccountInfo();
                        account.State = Account.Connected;
                        account.Email = r.Email;
                    }
                    confStamp = ConfStamp();
                    Refresh2();
                    if (r.ClosedMedusa) { reopenMedusa = false; OpenMedusa(); }
                    try { Activate(); } catch { }
                });
            });
            t.IsBackground = true;
            t.Start();
        }

        void TrashLeftovers()
        {
            List<string> failed = new List<string>();
            foreach (string f in leftovers)
            {
                try
                {
                    Microsoft.VisualBasic.FileIO.FileSystem.DeleteFile(f,
                        Microsoft.VisualBasic.FileIO.UIOption.OnlyErrorDialogs, Microsoft.VisualBasic.FileIO.RecycleOption.SendToRecycleBin);
                }
                catch (Exception e) { failed.Add(f + " (" + e.Message + ")"); }
            }
            if (failed.Count > 0)
                MessageBox.Show(this, "Não foi possível apagar:\n" + string.Join("\n", failed.ToArray()), "Apagar o arquivo da chave", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            leftovers = KeyFiles.Leftovers(key, downloads);
            trashed = leftovers.Count == 0;
            Refresh2();
        }

        void ExportFromConf()
        {
            if (drive == null || string.IsNullOrEmpty(drive.ClientId) || string.IsNullOrEmpty(drive.ClientSecret)) return;
            try { ExportKey(GoogleKey.FromFields(drive.ClientId, drive.ClientSecret)); }
            catch (KeyException e) { MessageBox.Show(this, e.Message, "Erro", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
        }

        void ExportKey(GoogleKey k)
        {
            if (k == null) return;
            using (SaveFileDialog d = new SaveFileDialog())
            {
                d.Title = "Salvar a chave para usar em outro PC";
                d.FileName = "medusa-chave-google.json";
                d.Filter = "Chave do Google (*.json)|*.json";
                if (d.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    File.WriteAllText(d.FileName, k.ToJson(), new System.Text.UTF8Encoding(false));
                    MessageBox.Show(this, "Chave salva. No outro PC, abra este assistente e escolha “Já tenho a chave”.", "Chave salva", MessageBoxButtons.OK, MessageBoxIcon.Information);
                }
                catch (Exception e) { MessageBox.Show(this, "Não foi possível salvar: " + e.Message, "Erro", MessageBoxButtons.OK, MessageBoxIcon.Error); }
            }
        }

        void OpenMedusa()
        {
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo(medusa.Exe);
                psi.WorkingDirectory = medusa.Folder;
                psi.UseShellExecute = true;
                Process.Start(psi);
            }
            catch (Exception e) { MessageBox.Show(this, "Não foi possível abrir a Medusa: " + e.Message, "Erro", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }

        void OpenUrl(string url)
        {
            if (!url.StartsWith("https://") && !url.StartsWith("http://127.0.0.1:53682/")) return;
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo(url);
                psi.UseShellExecute = true;
                Process.Start(psi);
            }
            catch (Exception e)
            {
                try { Clipboard.SetText(url); } catch { }
                MessageBox.Show(this, "Não consegui abrir o navegador (" + e.Message + "). O link foi copiado: cole no navegador.", "Assistente do Google Drive", MessageBoxButtons.OK, MessageBoxIcon.Information);
            }
        }

        // ---- arrastar o arquivo da chave -----------------------------------------------------------

        void EnableDrop(Control root)
        {
            foreach (Control c in root.Controls)
            {
                if (c is TextBox) continue;
                if (!c.AllowDrop)
                {
                    c.AllowDrop = true;
                    c.DragEnter += OnDragEnter;
                    c.DragDrop += OnDragDrop;
                }
                EnableDrop(c);
            }
        }

        void OnDragEnter(object sender, DragEventArgs e)
        {
            e.Effect = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        }

        void OnDragDrop(object sender, DragEventArgs e)
        {
            string[] files = e.Data.GetData(DataFormats.FileDrop) as string[];
            if (files == null || files.Length == 0) return;
            LoadKeyFile(files[0]);
        }

        // ---- capturas (testes) -------------------------------------------------------------------

        internal Bitmap Snapshot()
        {
            Relayout();
            scroll.AutoScrollPosition = new Point(0, 0);
            Application.DoEvents();
            Bitmap bmp = new Bitmap(Width, Height);
            DrawToBitmap(bmp, new Rectangle(0, 0, Width, Height));
            return bmp;
        }

        internal int ContentHeight { get { return content.Height; } }
        internal int ViewHeight { get { return scroll.ClientSize.Height; } }
        internal bool SidebarCompact { get { return sidebar.Compact; } }

        internal Bitmap CaptureFull()
        {
            // A página inteira (mesmo a parte que fica embaixo da rolagem), na largura atual.
            int w = content.Width, h = content.Height;
            Bitmap bmp = new Bitmap(Math.Max(1, w), Math.Max(1, h));
            using (Graphics g = Graphics.FromImage(bmp)) g.Clear(Theme.Bg);
            content.DrawToBitmap(bmp, new Rectangle(0, 0, w, h));
            return bmp;
        }
    }
}
