// A Medusa — Assistente do Google Drive: tema e controles desenhados (interface moderna).
//
// Tudo é desenhado pelo próprio programa (sem bibliotecas extras) e se ajusta à largura da
// janela: os textos quebram linha, as fileiras de botões descem para a linha de baixo e a barra
// lateral encolhe quando a janela fica estreita. As medidas passam por U.S() (escala do Windows).

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Windows.Forms;

namespace MedusaAssistente
{
    public static class U
    {
        public static float Scale = 1f;
        public static int S(float v) { return (int)Math.Round(v * Scale); }

        [DllImport("dwmapi.dll")]
        static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int value, int size);
        [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)]
        static extern int SetWindowTheme(IntPtr hwnd, string app, string idList);

        /// <summary>Barra de título escura (Windows 10 20H1+ e 11) e cantos arredondados no 11.</summary>
        public static void DarkTitleBar(IntPtr hwnd)
        {
            try
            {
                int on = 1;
                if (DwmSetWindowAttribute(hwnd, 20, ref on, 4) != 0) DwmSetWindowAttribute(hwnd, 19, ref on, 4);
                int caption = ColorTranslator.ToWin32(Theme.Sidebar);
                DwmSetWindowAttribute(hwnd, 35, ref caption, 4);
            }
            catch { }
        }

        /// <summary>Barras de rolagem escuras.</summary>
        public static void DarkScroll(IntPtr hwnd)
        {
            try { SetWindowTheme(hwnd, "DarkMode_Explorer", null); } catch { }
        }

        public static GraphicsPath Round(Rectangle r, int radius)
        {
            GraphicsPath p = new GraphicsPath();
            int d = Math.Max(1, Math.Min(radius * 2, Math.Min(r.Width, r.Height)));
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }
    }

    public static class Theme
    {
        public static readonly Color Bg = Color.FromArgb(10, 15, 13);
        public static readonly Color Sidebar = Color.FromArgb(13, 20, 17);
        public static readonly Color Card = Color.FromArgb(18, 28, 24);
        public static readonly Color CardHover = Color.FromArgb(22, 35, 30);
        public static readonly Color Input = Color.FromArgb(8, 12, 11);
        public static readonly Color Line = Color.FromArgb(36, 54, 47);
        public static readonly Color Text = Color.FromArgb(232, 243, 239);
        public static readonly Color Muted = Color.FromArgb(150, 172, 164);
        public static readonly Color Faint = Color.FromArgb(98, 120, 112);
        public static readonly Color Accent = Color.FromArgb(47, 211, 154);
        public static readonly Color AccentHover = Color.FromArgb(76, 228, 175);
        public static readonly Color AccentText = Color.FromArgb(4, 22, 16);
        public static readonly Color Warn = Color.FromArgb(243, 196, 92);
        public static readonly Color Error = Color.FromArgb(244, 120, 120);
        public static readonly Color Info = Color.FromArgb(110, 180, 245);

        static readonly Dictionary<string, Font> fonts = new Dictionary<string, Font>();
        static string family;

        public static string Family
        {
            get
            {
                if (family != null) return family;
                family = "Segoe UI";
                try
                {
                    using (Font f = new Font("Segoe UI Variable Text", 10f))
                        if (f.Name == "Segoe UI Variable Text") family = f.Name;
                }
                catch { }
                return family;
            }
        }

        public static Font Font(float size, FontStyle style)
        {
            return Font(Family, size, style);
        }

        public static Font Font(string name, float size, FontStyle style)
        {
            string k = name + "|" + size + "|" + (int)style;
            Font f;
            if (!fonts.TryGetValue(k, out f))
            {
                f = new Font(name, size, style, GraphicsUnit.Point);
                fonts[k] = f;
            }
            return f;
        }

        public static Font Mono(float size) { return Font("Consolas", size, FontStyle.Regular); }
    }

    /// <summary>Controles que sabem a própria altura para uma largura (os textos quebram linha).</summary>
    public interface IAutoHeight
    {
        int HeightFor(int width);
    }

    // ------------------------------------------------------------------------------------------
    // Texto com **negrito** e `código`, quebra de linha e marcador opcional (número em círculo)
    // ------------------------------------------------------------------------------------------

    public class RichText : Control, IAutoHeight
    {
        class Run { public string Text; public int Style; }
        class Frag { public string Text; public int X, Y; public int Style; public float W, XF; }

        string markup = "";
        float size = 10.5f;
        int cachedWidth = -1;
        int cachedHeight;
        List<Frag> frags = new List<Frag>();
        public string Bullet;               // "1", "2"… ou "•"
        public Color BulletColor = Theme.Accent;
        public bool Strong;                 // texto todo em negrito (títulos)
        public float LineSpacing = 1.38f;

        public RichText(string markup, float size, Color color)
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
            SetStyle(ControlStyles.Selectable, false);
            BackColor = Color.Transparent;
            ForeColor = color;
            this.size = size;
            Markup = markup;
        }

        public string Markup
        {
            get { return markup; }
            set { markup = value ?? ""; cachedWidth = -1; if (Parent != null) Parent.PerformLayout(); Invalidate(); }
        }

        int Indent { get { return Bullet == null ? 0 : U.S(34); } }

        Font FontOf(int style)
        {
            if (style == 2) return Theme.Mono(size - 0.5f);
            return Theme.Font(size, style == 1 || Strong ? FontStyle.Bold : FontStyle.Regular);
        }

        int LineHeight { get { return (int)Math.Ceiling(Theme.Font(size, FontStyle.Regular).GetHeight() * LineSpacing); } }

        List<Run> Parse()
        {
            List<Run> runs = new List<Run>();
            int style = 0;
            int i = 0;
            System.Text.StringBuilder cur = new System.Text.StringBuilder();
            while (i < markup.Length)
            {
                if (markup[i] == '*' && i + 1 < markup.Length && markup[i + 1] == '*' && style != 2)
                {
                    if (cur.Length > 0) { runs.Add(new Run { Text = cur.ToString(), Style = style }); cur.Length = 0; }
                    style = style == 1 ? 0 : 1; i += 2; continue;
                }
                if (markup[i] == '`')
                {
                    if (cur.Length > 0) { runs.Add(new Run { Text = cur.ToString(), Style = style }); cur.Length = 0; }
                    style = style == 2 ? 0 : 2; i++; continue;
                }
                cur.Append(markup[i]); i++;
            }
            if (cur.Length > 0) runs.Add(new Run { Text = cur.ToString(), Style = style });
            return runs;
        }

        static readonly Regex Tokens = new Regex(@"\n|[ \t]+|[^\s]+");
        // Medição tipográfica (GDI+): a largura de cada pedaço bate com o que é desenhado, então as
        // palavras ficam com o espaçamento normal mesmo misturando negrito e código.
        static readonly StringFormat Typo = MakeFormat();
        static Graphics measure;
        static readonly Dictionary<Font, float> spaces = new Dictionary<Font, float>();

        static StringFormat MakeFormat()
        {
            StringFormat f = (StringFormat)StringFormat.GenericTypographic.Clone();
            f.FormatFlags |= StringFormatFlags.MeasureTrailingSpaces | StringFormatFlags.NoWrap;
            return f;
        }

        static float Measure(string text, Font f)
        {
            if (measure == null)
            {
                measure = Graphics.FromHwnd(IntPtr.Zero);
                measure.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
            }
            return measure.MeasureString(text, f, PointF.Empty, Typo).Width;
        }

        static float SpaceWidth(Font f)
        {
            float w;
            if (!spaces.TryGetValue(f, out w)) { w = Math.Max(1f, Measure("a a", f) - Measure("aa", f)); spaces[f] = w; }
            return w;
        }

        void LayoutFor(int width)
        {
            if (width == cachedWidth) return;
            frags = new List<Frag>();
            float avail = Math.Max(U.S(40), width - Indent);
            int lh = LineHeight;
            float x = 0;
            int y = 0;
            foreach (Run run in Parse())
            {
                Font f = FontOf(run.Style);
                foreach (Match m in Tokens.Matches(run.Text))
                {
                    string t = m.Value;
                    if (t == "\n") { x = 0; y += lh; continue; }
                    bool space = t.Trim().Length == 0;
                    if (space && x == 0) continue;
                    float w = space ? SpaceWidth(f) * t.Replace("\t", "    ").Length : Measure(t, f);
                    if (x + w > avail && x > 0)
                    {
                        x = 0; y += lh;
                        if (space) continue;
                    }
                    if (w > avail && !space)
                    {
                        // palavra comprida (links, caminhos): quebra por caracteres
                        string rest = t;
                        while (rest.Length > 0)
                        {
                            int n = rest.Length;
                            while (n > 1 && Measure(rest.Substring(0, n), f) > avail - x) n--;
                            string piece = rest.Substring(0, n);
                            frags.Add(new Frag { Text = piece, X = (int)x, Y = y, Style = run.Style, W = Measure(piece, f), XF = x });
                            rest = rest.Substring(n);
                            if (rest.Length > 0) { x = 0; y += lh; }
                            else x += Measure(piece, f);
                        }
                        continue;
                    }
                    if (!space) frags.Add(new Frag { Text = t, X = (int)x, Y = y, Style = run.Style, W = w, XF = x });
                    x += w;
                }
            }
            cachedHeight = y + lh;
            cachedWidth = width;
        }

        public int HeightFor(int width)
        {
            LayoutFor(width);
            return cachedHeight;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            LayoutFor(Width);
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            int lh = LineHeight;
            if (Bullet != null)
            {
                int d = U.S(24);
                Rectangle c = new Rectangle(0, Math.Max(0, (lh - d) / 2), d, d);
                if (Bullet == "•")
                {
                    int dot = U.S(6);
                    using (SolidBrush b = new SolidBrush(BulletColor))
                        g.FillEllipse(b, c.X + (d - dot) / 2, c.Y + (d - dot) / 2, dot, dot);
                }
                else
                {
                    using (SolidBrush b = new SolidBrush(Color.FromArgb(34, BulletColor))) g.FillEllipse(b, c);
                    using (Pen p = new Pen(Color.FromArgb(150, BulletColor), Math.Max(1f, U.Scale))) g.DrawEllipse(p, c);
                    TextRenderer.DrawText(g, Bullet, Theme.Font(9f, FontStyle.Bold), c, BulletColor,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
                }
            }
            int ix = Indent;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
            foreach (Frag f in frags)
            {
                Font font = FontOf(f.Style);
                float h = font.GetHeight(g);
                float top = f.Y + (lh - h) / 2f;
                Color c = f.Style == 2 ? Theme.Accent : (f.Style == 1 ? Theme.Text : ForeColor);
                if (f.Style == 1 && ForeColor != Theme.Muted && ForeColor != Theme.Faint) c = ForeColor;
                using (SolidBrush b = new SolidBrush(c)) g.DrawString(f.Text, font, b, ix + f.XF, top, Typo);
            }
        }
    }

    // ------------------------------------------------------------------------------------------
    // Pilha vertical (as páginas e os cartões)
    // ------------------------------------------------------------------------------------------

    public class Stack : Panel, IAutoHeight
    {
        public int Gap = U.S(12);

        public Stack()
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
            BackColor = Color.Transparent;
        }

        protected virtual Padding Inner { get { return Padding; } }

        static int ChildHeight(Control c, int width)
        {
            IAutoHeight a = c as IAutoHeight;
            return a != null ? a.HeightFor(width) : c.Height;
        }

        public int HeightFor(int width)
        {
            Padding p = Inner;
            int inner = Math.Max(1, width - p.Horizontal);
            int y = p.Top;
            bool any = false;
            foreach (Control c in Controls)
            {
                if (c.Tag as string == "hidden") continue;
                y += ChildHeight(c, inner) + Gap;
                any = true;
            }
            if (any) y -= Gap;
            return y + p.Bottom;
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            Padding p = Inner;
            int inner = Math.Max(1, Width - p.Horizontal);
            int y = p.Top;
            foreach (Control c in Controls)
            {
                if (c.Tag as string == "hidden") { c.Visible = false; continue; }
                int h = ChildHeight(c, inner);
                c.SetBounds(p.Left, y, inner, h);
                y += h + Gap;
            }
        }
    }

    public enum CardKind { Plain, Info, Ok, Warn, Error }

    /// <summary>Cartão com borda arredondada e, se for aviso, uma faixa colorida à esquerda.</summary>
    public class Card : Stack
    {
        public CardKind Kind;

        public Card(CardKind kind)
        {
            Kind = kind;
            Padding = new Padding(U.S(kind == CardKind.Plain ? 18 : 22), U.S(16), U.S(18), U.S(16));
            Gap = U.S(10);
        }

        public Color Stripe
        {
            get
            {
                switch (Kind)
                {
                    case CardKind.Info: return Theme.Info;
                    case CardKind.Ok: return Theme.Accent;
                    case CardKind.Warn: return Theme.Warn;
                    case CardKind.Error: return Theme.Error;
                    default: return Theme.Line;
                }
            }
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            Color parent = Parent != null ? EffectiveBack(Parent) : Theme.Bg;
            e.Graphics.Clear(parent);
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            Rectangle r = new Rectangle(0, 0, Width - 1, Height - 1);
            Color fill = Fill;
            using (GraphicsPath path = U.Round(r, U.S(12)))
            {
                using (SolidBrush b = new SolidBrush(fill)) e.Graphics.FillPath(b, path);
                using (Pen pen = new Pen(Kind == CardKind.Plain ? Theme.Line : Color.FromArgb(90, Stripe))) e.Graphics.DrawPath(pen, path);
                if (Kind != CardKind.Plain)
                {
                    e.Graphics.SetClip(path);
                    using (SolidBrush s = new SolidBrush(Stripe)) e.Graphics.FillRectangle(s, 0, 0, U.S(4), Height);
                    e.Graphics.ResetClip();
                }
            }
        }

        public Color Fill { get { return Kind == CardKind.Plain ? Theme.Card : Blend(Theme.Card, Stripe, 0.07f); } }

        /// <summary>Cor de fundo de verdade atrás de um controle transparente (inclui o fundo dos cartões).</summary>
        public static Color EffectiveBack(Control c)
        {
            while (c != null)
            {
                Card card = c as Card;
                if (card != null) return card.Fill;
                if (c.BackColor.A == 255) return c.BackColor;
                c = c.Parent;
            }
            return Theme.Bg;
        }

        public static Color Blend(Color a, Color b, float t)
        {
            return Color.FromArgb((int)(a.R + (b.R - a.R) * t), (int)(a.G + (b.G - a.G) * t), (int)(a.B + (b.B - a.B) * t));
        }
    }

    // ------------------------------------------------------------------------------------------
    // Botões
    // ------------------------------------------------------------------------------------------

    public enum ButtonKind { Primary, Secondary, Ghost, Danger }

    public class ModernButton : Button
    {
        public ButtonKind Kind;
        bool hover, down;

        public ModernButton(string text, ButtonKind kind)
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.SupportsTransparentBackColor, true);
            Kind = kind;
            FlatStyle = FlatStyle.Flat;
            FlatAppearance.BorderSize = 0;
            BackColor = Color.Transparent;
            Cursor = Cursors.Hand;
            Font = Theme.Font(10f, kind == ButtonKind.Primary ? FontStyle.Bold : FontStyle.Regular);
            Text = text;
            Height = U.S(40);
            Fit();
        }

        public int Natural;

        public void Fit()
        {
            Natural = TextRenderer.MeasureText(Text, Font).Width + U.S(36);
            Width = Natural;
        }

        public static int NaturalWidth(Control c)
        {
            ModernButton b = c as ModernButton;
            return b != null && b.Natural > 0 ? b.Natural : c.Width;
        }

        protected override void OnTextChanged(EventArgs e) { base.OnTextChanged(e); Fit(); if (Parent != null) Parent.PerformLayout(); }
        protected override void OnMouseEnter(EventArgs e) { hover = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hover = false; down = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { down = true; Invalidate(); base.OnMouseDown(e); }
        protected override void OnMouseUp(MouseEventArgs e) { down = false; Invalidate(); base.OnMouseUp(e); }
        protected override void OnEnabledChanged(EventArgs e) { Invalidate(); base.OnEnabledChanged(e); }
        protected override bool ShowFocusCues { get { return false; } }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.Clear(Card.EffectiveBack(Parent ?? this));
            g.SmoothingMode = SmoothingMode.AntiAlias;
            Rectangle r = new Rectangle(0, 0, Width - 1, Height - 1);
            Color fill, border, text;
            switch (Kind)
            {
                case ButtonKind.Primary:
                    fill = !Enabled ? Color.FromArgb(32, 64, 54) : (down ? Theme.Accent : (hover ? Theme.AccentHover : Theme.Accent));
                    border = fill;
                    text = Enabled ? Theme.AccentText : Theme.Faint;
                    break;
                case ButtonKind.Danger:
                    fill = hover ? Color.FromArgb(70, 28, 28) : Color.FromArgb(48, 22, 22);
                    border = Color.FromArgb(120, Theme.Error);
                    text = Enabled ? Theme.Error : Theme.Faint;
                    break;
                case ButtonKind.Ghost:
                    fill = hover ? Color.FromArgb(24, 255, 255, 255) : Color.FromArgb(0, 0, 0, 0);
                    border = Color.FromArgb(0, 0, 0, 0);
                    text = Enabled ? Theme.Accent : Theme.Faint;
                    break;
                default:
                    fill = down ? Theme.Line : (hover ? Theme.CardHover : Color.FromArgb(20, 31, 27));
                    border = hover ? Color.FromArgb(70, 110, 95) : Theme.Line;
                    text = Enabled ? Theme.Text : Theme.Faint;
                    break;
            }
            using (GraphicsPath p = U.Round(r, U.S(9)))
            {
                using (SolidBrush b = new SolidBrush(fill)) g.FillPath(b, p);
                if (border.A > 0) using (Pen pen = new Pen(border)) g.DrawPath(pen, p);
                if (Focused && Kind != ButtonKind.Primary)
                    using (Pen pen = new Pen(Color.FromArgb(160, Theme.Accent), Math.Max(1f, U.Scale))) g.DrawPath(pen, p);
            }
            TextRenderer.DrawText(g, Text, Font, r, text, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
        }
    }

    /// <summary>Fileira de botões que desce para a linha de baixo quando falta espaço.</summary>
    public class Row : Panel, IAutoHeight
    {
        public int Gap = U.S(10);
        public bool AlignRight;

        public Row()
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.OptimizedDoubleBuffer, true);
            BackColor = Color.Transparent;
        }

        public Row(params Control[] items) : this()
        {
            foreach (Control c in items) if (c != null) Controls.Add(c);
        }

        List<List<Control>> Lines(int width)
        {
            List<List<Control>> lines = new List<List<Control>>();
            List<Control> line = new List<Control>();
            int x = 0;
            foreach (Control c in Controls)
            {
                if (c.Tag as string == "hidden") continue;
                int w = Math.Min(ModernButton.NaturalWidth(c), width);
                if (line.Count > 0 && x + w > width) { lines.Add(line); line = new List<Control>(); x = 0; }
                line.Add(c);
                x += w + Gap;
            }
            if (line.Count > 0) lines.Add(line);
            return lines;
        }

        public int HeightFor(int width)
        {
            int y = 0;
            foreach (List<Control> line in Lines(width))
            {
                int h = 0;
                foreach (Control c in line) h = Math.Max(h, c.Height);
                y += h + Gap;
            }
            return Math.Max(0, y - Gap);
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            int y = 0;
            foreach (List<Control> line in Lines(Width))
            {
                int h = 0, total = 0;
                foreach (Control c in line) { h = Math.Max(h, c.Height); total += Math.Min(ModernButton.NaturalWidth(c), Width) + Gap; }
                total -= Gap;
                int x = AlignRight ? Width - total : 0;
                foreach (Control c in line)
                {
                    int w = Math.Min(ModernButton.NaturalWidth(c), Width);
                    c.SetBounds(x, y + (h - c.Height) / 2, w, c.Height);
                    x += w + Gap;
                }
                y += h + Gap;
            }
            foreach (Control c in Controls) if (c.Tag as string == "hidden") c.Visible = false;
        }
    }

    // ------------------------------------------------------------------------------------------
    // Campo com valor para copiar (ou digitar)
    // ------------------------------------------------------------------------------------------

    public class Field : Panel, IAutoHeight
    {
        public readonly TextBox Box;
        public readonly ModernButton Copy;
        public ModernButton Extra;
        readonly RichText caption;
        readonly bool secret;

        public Field(string label, string value, bool editable, bool secret)
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
            BackColor = Color.Transparent;
            this.secret = secret;
            caption = new RichText(label, 9f, Theme.Muted);
            caption.Strong = true;
            Box = new TextBox();
            Box.BorderStyle = BorderStyle.None;
            Box.BackColor = Theme.Input;
            Box.ForeColor = Theme.Text;
            Box.Font = Theme.Mono(11f);
            Box.ReadOnly = !editable;
            Box.Text = value ?? "";
            if (secret) Box.UseSystemPasswordChar = !editable;
            Copy = new ModernButton("Copiar", ButtonKind.Secondary);
            Copy.Click += delegate
            {
                string text = Box.Text;
                bool ok = false;
                try { if (text.Length > 0) { Clipboard.SetText(text); ok = true; } } catch { }
                Copy.Text = ok ? "Copiado ✓" : "Falhou";
                Timer t = new Timer();
                t.Interval = 1600;
                t.Tick += delegate { t.Stop(); t.Dispose(); if (!Copy.IsDisposed) Copy.Text = "Copiar"; };
                t.Start();
            };
            Controls.Add(caption);
            Controls.Add(Box);
            Controls.Add(Copy);
            Box.GotFocus += delegate { Invalidate(); };
            Box.LostFocus += delegate { Invalidate(); };
        }

        public void AddExtra(ModernButton b) { Extra = b; Controls.Add(b); PerformLayout(); }

        int BoxHeight { get { return U.S(42); } }

        bool CopyShown { get { return Copy.Tag as string != "hidden"; } }

        int Buttons(int width)
        {
            int w = (CopyShown ? Copy.Natural : 0) + (Extra != null ? Extra.Natural + U.S(8) : 0);
            return w == 0 ? 0 : w + U.S(10);
        }

        bool Stacked(int width) { return Buttons(width) > 0 && width - Buttons(width) < U.S(220); }

        public int HeightFor(int width)
        {
            int h = caption.HeightFor(width) + U.S(6) + BoxHeight;
            if (Stacked(width)) h += U.S(8) + Copy.Height;
            return h;
        }

        protected override void OnLayout(LayoutEventArgs e)
        {
            int ch = caption.HeightFor(Width);
            caption.SetBounds(0, 0, Width, ch);
            int top = ch + U.S(6);
            bool stacked = Stacked(Width);
            int boxW = stacked ? Width : Width - Buttons(Width);
            int th = Box.PreferredHeight;
            Box.SetBounds(U.S(12), top + (BoxHeight - th) / 2, boxW - U.S(24), th);
            int bx = stacked ? 0 : boxW + U.S(10);
            int by = stacked ? top + BoxHeight + U.S(8) : top + (BoxHeight - Copy.Height) / 2;
            Copy.Visible = CopyShown;
            Copy.SetBounds(bx, by, Copy.Natural, Copy.Height);
            int ex = CopyShown ? bx + Copy.Natural + U.S(8) : bx;
            if (Extra != null) Extra.SetBounds(ex, by, Extra.Natural, Extra.Height);
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            Rectangle r = new Rectangle(0, Box.Top - (BoxHeight - Box.Height) / 2, Box.Width + U.S(24), BoxHeight - 1);
            using (GraphicsPath p = U.Round(r, U.S(9)))
            {
                using (SolidBrush b = new SolidBrush(Theme.Input)) g.FillPath(b, p);
                Color line = Box.Focused ? Theme.Accent : (Box.ReadOnly ? Theme.Line : Color.FromArgb(60, 92, 80));
                using (Pen pen = new Pen(line, Box.Focused ? Math.Max(1.5f, U.Scale) : 1f)) g.DrawPath(pen, p);
            }
        }
    }

    // ------------------------------------------------------------------------------------------
    // Indicador de "trabalhando"
    // ------------------------------------------------------------------------------------------

    public class Busy : Control, IAutoHeight
    {
        readonly Timer timer = new Timer();
        float angle;
        public string Label;

        public Busy(string label)
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.SupportsTransparentBackColor, true);
            BackColor = Color.Transparent;
            Label = label;
            timer.Interval = 33;
            timer.Tick += delegate { angle = (angle + 12) % 360; Invalidate(); };
            timer.Start();
        }

        public int HeightFor(int width) { return U.S(30); }

        protected override void Dispose(bool disposing) { if (disposing) timer.Dispose(); base.Dispose(disposing); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.Clear(Card.EffectiveBack(Parent ?? this));
            g.SmoothingMode = SmoothingMode.AntiAlias;
            int d = U.S(20);
            Rectangle r = new Rectangle(U.S(2), (Height - d) / 2, d, d);
            using (Pen bg = new Pen(Theme.Line, U.S(3))) g.DrawEllipse(bg, r);
            using (Pen fg = new Pen(Theme.Accent, U.S(3)))
            {
                fg.StartCap = fg.EndCap = LineCap.Round;
                g.DrawArc(fg, r, angle, 100);
            }
            TextRenderer.DrawText(g, Label ?? "", Theme.Font(10f, FontStyle.Regular), new Point(d + U.S(14), (Height - Theme.Font(10f, FontStyle.Regular).Height) / 2), Theme.Muted);
        }
    }

    // ------------------------------------------------------------------------------------------
    // Barra lateral com os passos
    // ------------------------------------------------------------------------------------------

    public class Sidebar : Control
    {
        public string[] Items;
        public int Current;
        public bool[] Done;
        public bool Compact;
        public Image Logo;
        public event Action<int> StepClicked = delegate { };
        int hover = -1;

        public Sidebar(string[] items)
        {
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint |
                     ControlStyles.ResizeRedraw, true);
            Items = items;
            Done = new bool[items.Length];
            BackColor = Theme.Sidebar;
            Cursor = Cursors.Hand;
        }

        int Top0 { get { return Compact ? U.S(84) : U.S(112); } }
        int ItemH { get { return U.S(44); } }

        int HitTest(Point p)
        {
            int i = (p.Y - Top0) / ItemH;
            if (p.Y < Top0 || i < 0 || i >= Items.Length) return -1;
            return i;
        }

        protected override void OnMouseMove(MouseEventArgs e) { int h = HitTest(e.Location); if (h != hover) { hover = h; Invalidate(); } }
        protected override void OnMouseLeave(EventArgs e) { hover = -1; Invalidate(); }
        protected override void OnMouseClick(MouseEventArgs e) { int h = HitTest(e.Location); if (h >= 0) StepClicked(h); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            int pad = Compact ? U.S(12) : U.S(20);
            int logo = Logo != null ? U.S(Compact ? 40 : 44) : 0;
            if (Logo != null) g.DrawImage(Logo, new Rectangle(pad, U.S(22), logo, logo));
            int tx = pad + (Logo != null ? logo + U.S(12) : U.S(4));
            if (!Compact)
            {
                TextRenderer.DrawText(g, "Medusa", Theme.Font(13f, FontStyle.Bold), new Point(tx, U.S(22)), Theme.Text);
                TextRenderer.DrawText(g, "Assistente do Google Drive", Theme.Font(8.5f, FontStyle.Regular), new Point(tx, U.S(46)), Theme.Muted);
            }
            else if (Logo == null)
            {
                TextRenderer.DrawText(g, "M", Theme.Font(15f, FontStyle.Bold), new Rectangle(0, U.S(22), Width, U.S(36)), Theme.Accent,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
            using (Pen sep = new Pen(Theme.Line)) g.DrawLine(sep, pad, Top0 - U.S(16), Width - pad, Top0 - U.S(16));

            for (int i = 0; i < Items.Length; i++)
            {
                Rectangle r = new Rectangle(U.S(10), Top0 + i * ItemH + U.S(3), Width - U.S(20), ItemH - U.S(6));
                bool cur = i == Current;
                if (cur || i == hover)
                    using (GraphicsPath p = U.Round(r, U.S(9)))
                    using (SolidBrush b = new SolidBrush(cur ? Color.FromArgb(28, 47, 40) : Color.FromArgb(18, 30, 26)))
                        g.FillPath(b, p);
                if (cur)
                    using (SolidBrush b = new SolidBrush(Theme.Accent))
                        g.FillRectangle(b, r.X, r.Y + U.S(10), U.S(3), r.Height - U.S(20));

                int d = U.S(26);
                Rectangle c = new Rectangle(r.X + (Compact ? (r.Width - d) / 2 : U.S(12)), r.Y + (r.Height - d) / 2, d, d);
                bool done = Done[i] && !cur;
                Color ring = cur ? Theme.Accent : (done ? Color.FromArgb(150, Theme.Accent) : Theme.Line);
                using (SolidBrush b = new SolidBrush(done ? Color.FromArgb(40, Theme.Accent) : (cur ? Color.FromArgb(36, Theme.Accent) : Theme.Sidebar))) g.FillEllipse(b, c);
                using (Pen p = new Pen(ring, Math.Max(1.2f, U.Scale * 1.2f))) g.DrawEllipse(p, c);
                if (done)
                {
                    using (Pen p = new Pen(Theme.Accent, Math.Max(2f, U.Scale * 2f)))
                    {
                        p.StartCap = p.EndCap = LineCap.Round;
                        g.DrawLines(p, new Point[] {
                            new Point(c.X + d * 28 / 100, c.Y + d * 52 / 100),
                            new Point(c.X + d * 44 / 100, c.Y + d * 67 / 100),
                            new Point(c.X + d * 72 / 100, c.Y + d * 36 / 100) });
                    }
                }
                else
                {
                    string n = i == 0 ? "★" : i.ToString();
                    TextRenderer.DrawText(g, n, Theme.Font(9f, FontStyle.Bold), c, cur ? Theme.Accent : Theme.Muted,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
                }
                if (!Compact)
                {
                    string label = Items[i];
                    int dot = label.IndexOf(". ");
                    if (dot > 0 && dot < 3) label = label.Substring(dot + 2);
                    TextRenderer.DrawText(g, label, Theme.Font(10f, cur ? FontStyle.Bold : FontStyle.Regular),
                        new Rectangle(c.Right + U.S(12), r.Y, r.Right - c.Right - U.S(14), r.Height),
                        cur ? Theme.Text : (done ? Theme.Muted : Color.FromArgb(170, 190, 182)),
                        TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
                }
            }

            if (!Compact)
            {
                int total = Items.Length - 1, finished = 0;
                for (int i = 1; i < Items.Length; i++) if (Done[i]) finished++;
                int y = Height - U.S(46);
                TextRenderer.DrawText(g, finished + " de " + total + " passos concluídos", Theme.Font(8.5f, FontStyle.Regular), new Point(pad, y - U.S(20)), Theme.Faint);
                Rectangle bar = new Rectangle(pad, y, Width - pad * 2, U.S(6));
                using (GraphicsPath p = U.Round(bar, U.S(3))) using (SolidBrush b = new SolidBrush(Theme.Line)) g.FillPath(b, p);
                if (finished > 0)
                {
                    Rectangle fillR = new Rectangle(bar.X, bar.Y, Math.Max(bar.Height, bar.Width * finished / total), bar.Height);
                    using (GraphicsPath p = U.Round(fillR, U.S(3))) using (SolidBrush b = new SolidBrush(Theme.Accent)) g.FillPath(b, p);
                }
            }
        }
    }
}
