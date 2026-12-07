using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using Path = System.Windows.Shapes.Path;

namespace Kopfhoererpegel
{
    // The setup in the look of the card: dark, round, iOS colours. Flow as in all Hendrik4K installers:
    // check -> quick/customize -> run -> confirm it runs -> later change/repair/remove.
    class SetupWindow : Window
    {
        static readonly Color Bg = Color.FromRgb(0x1C, 0x1C, 0x1E);
        static readonly Color Raised = Color.FromRgb(0x2C, 0x2C, 0x2E);
        static readonly Color Muted = Color.FromRgb(0x9E, 0x9E, 0x9E);
        static readonly Color Line = Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF);
        static readonly Color Green = Popup.Green, Yellow = Popup.Yellow, Red = Popup.Red;
        static readonly FontFamily Font = new FontFamily("Segoe UI Variable Display, Segoe UI");
        const double ContentWidth = 500;

        string mode;                 // null = fresh start, "setup" = maintenance, "remove"
        SetupCheck check;
        SetupOptions opts = new SetupOptions();
        readonly Border host = new Border();
        readonly StackPanel flags = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Top };
        readonly TextBlock nameText = new TextBlock(), versionText = new TextBlock();
        Action redraw;               // rebuilds the current page (language switch)
        bool busy;
        string lastError;
        // --quiet: no questions, quick setup without the Stream Deck dialog (or remove, keeping settings); closes itself.
        public bool Quiet;
        public int ExitCode;

        public SetupWindow(string mode)
        {
            this.mode = mode;
            Title = L.T("name");
            WindowStyle = WindowStyle.None;
            AllowsTransparency = true;
            Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize;
            SizeToContent = SizeToContent.Height;
            Width = ContentWidth + 2 * 30 + 2 * 18 + 2; // + the 1 px card border on each side
            WindowStartupLocation = WindowStartupLocation.CenterScreen;
            FontFamily = Font;
            UseLayoutRounding = true;
            TextOptions.SetTextFormattingMode(this, TextFormattingMode.Display);
            try { Icon = Shots.ToSource(Shots.AppIcon(64)); } catch { }

            var root = new StackPanel { Margin = new Thickness(30, 22, 30, 24) };
            root.Children.Add(Header());
            host.Margin = new Thickness(0, 18, 0, 0);
            root.Children.Add(host);

            var card = new Border
            {
                Background = Brush(Bg),
                CornerRadius = new CornerRadius(26),
                BorderBrush = Brush(Color.FromArgb(0x38, 0xFF, 0xFF, 0xFF)),
                BorderThickness = new Thickness(1),
                Margin = new Thickness(18),
                Child = root,
                Effect = new DropShadowEffect { BlurRadius = 28, ShadowDepth = 6, Opacity = 0.55, Color = Colors.Black }
            };
            Content = card;
            MouseLeftButtonDown += (s, e) => { if (e.ButtonState == MouseButtonState.Pressed) try { DragMove(); } catch { } };
            KeyDown += (s, e) => { if (e.Key == Key.Escape && !busy) Close(); };
            Loaded += delegate { Start(); };
            Closing += (s, e) => { if (busy) e.Cancel = true; };
        }

        // ---- chrome ----

        UIElement Header()
        {
            var g = new Grid();
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition());
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var icon = new Image { Width = 52, Height = 52, Margin = new Thickness(0, 0, 14, 0), VerticalAlignment = VerticalAlignment.Top };
            try { icon.Source = Shots.ToSource(Shots.AppIcon(128)); } catch { }
            g.Children.Add(icon);
            var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            nameText.FontSize = 22; nameText.FontWeight = FontWeights.SemiBold; nameText.Foreground = Brushes.White;
            versionText.FontSize = 13.5; versionText.Foreground = Brush(Muted); versionText.Margin = new Thickness(0, 2, 0, 0);
            texts.Children.Add(nameText);
            texts.Children.Add(versionText);
            Grid.SetColumn(texts, 1);
            g.Children.Add(texts);

            // Flags and the close button, all the same height.
            flags.Margin = new Thickness(12, 2, 0, 0);
            Grid.SetColumn(flags, 2);
            g.Children.Add(flags);
            RefreshChrome();
            return g;
        }

        void RefreshChrome()
        {
            Title = L.T("name");
            nameText.Text = L.T("name");
            versionText.Text = L.F("version", SetupPaths.Format(SetupPaths.Version));
            flags.Children.Clear();
            flags.Children.Add(FlagButton(false));
            flags.Children.Add(FlagButton(true));
            flags.Children.Add(CloseButton());
        }

        // A circle as high as the flags with a red cross; on hover it turns red with a white cross.
        UIElement CloseButton()
        {
            var fill = new SolidColorBrush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF));
            var stroke = new SolidColorBrush(Red);
            var g = new Grid { Width = 18, Height = 18, Margin = new Thickness(2, 0, 0, 0), Cursor = Cursors.Hand, ToolTip = L.T("close"), VerticalAlignment = VerticalAlignment.Top };
            g.Children.Add(new Ellipse { Fill = fill });
            g.Children.Add(new Path
            {
                Data = Geometry.Parse("M6.2,6.2 L11.8,11.8 M11.8,6.2 L6.2,11.8"), Stroke = stroke, StrokeThickness = 1.9,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round
            });
            var d = TimeSpan.FromMilliseconds(150);
            g.MouseEnter += delegate
            {
                fill.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(Red, d));
                stroke.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(Colors.White, d));
            };
            g.MouseLeave += delegate
            {
                fill.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF), d));
                stroke.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(Red, d));
            };
            g.MouseLeftButtonDown += (s, e) => e.Handled = true;
            g.MouseLeftButtonUp += delegate { if (!busy) Close(); };
            return g;
        }

        UIElement FlagButton(bool en)
        {
            var canvas = new Canvas { Width = 24, Height = 16, ClipToBounds = true };
            if (en)
            {
                canvas.Children.Add(new Rectangle { Width = 24, Height = 16, Fill = Brush(Color.FromRgb(0x01, 0x21, 0x69)) });
                canvas.Children.Add(new Line { X1 = 0, Y1 = 0, X2 = 24, Y2 = 16, Stroke = Brushes.White, StrokeThickness = 3.2 });
                canvas.Children.Add(new Line { X1 = 24, Y1 = 0, X2 = 0, Y2 = 16, Stroke = Brushes.White, StrokeThickness = 3.2 });
                canvas.Children.Add(new Line { X1 = 0, Y1 = 0, X2 = 24, Y2 = 16, Stroke = Brush(Color.FromRgb(0xC8, 0x10, 0x2E)), StrokeThickness = 1.1 });
                canvas.Children.Add(new Line { X1 = 24, Y1 = 0, X2 = 0, Y2 = 16, Stroke = Brush(Color.FromRgb(0xC8, 0x10, 0x2E)), StrokeThickness = 1.1 });
                canvas.Children.Add(Rect(10, 0, 4, 16, Colors.White)); canvas.Children.Add(Rect(0, 6, 24, 4, Colors.White));
                canvas.Children.Add(Rect(10.8, 0, 2.4, 16, Color.FromRgb(0xC8, 0x10, 0x2E))); canvas.Children.Add(Rect(0, 6.8, 24, 2.4, Color.FromRgb(0xC8, 0x10, 0x2E)));
            }
            else
            {
                canvas.Children.Add(Rect(0, 0, 24, 5.4, Colors.Black));
                canvas.Children.Add(Rect(0, 5.3, 24, 5.4, Color.FromRgb(0xDD, 0x00, 0x00)));
                canvas.Children.Add(Rect(0, 10.6, 24, 5.4, Color.FromRgb(0xFF, 0xCE, 0x00)));
            }
            bool active = L.En == en;
            var b = new Border
            {
                Child = canvas, CornerRadius = new CornerRadius(3), Margin = new Thickness(0, 0, 8, 0),
                BorderBrush = Brush(active ? Color.FromArgb(0xCC, 0xFF, 0xFF, 0xFF) : Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF)),
                BorderThickness = new Thickness(1), Opacity = active ? 1 : 0.45, Cursor = Cursors.Hand,
                ToolTip = L.T(en ? "lang_en" : "lang_de")
            };
            canvas.Clip = new RectangleGeometry(new Rect(0, 0, 24, 16), 2.5, 2.5);
            b.MouseEnter += delegate { if (!active) b.Opacity = 0.8; };
            b.MouseLeave += delegate { if (!active) b.Opacity = 0.45; };
            b.MouseLeftButtonDown += (s, e) => e.Handled = true;
            b.MouseLeftButtonUp += delegate
            {
                if (busy || L.En == en) return;
                L.En = en;
                RefreshChrome();
                if (redraw != null) redraw();
            };
            return b;
        }

        static Rectangle Rect(double x, double y, double w, double h, Color c)
        {
            var r = new Rectangle { Width = w, Height = h, Fill = Brush(c) };
            Canvas.SetLeft(r, x); Canvas.SetTop(r, y);
            return r;
        }

        // Swaps the page with a short fade. The window keeps one size (FixHeight), so nothing grows or shrinks.
        void ShowPage(UIElement page, Action again)
        {
            if (measuring)
            {
                page.Measure(new Size(ContentWidth, double.PositiveInfinity));
                tallest = Math.Max(tallest, page.DesiredSize.Height);
                return;
            }
            redraw = again;
            host.Child = page;
            if (IsLoaded) page.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(200)));
        }

        bool measuring;
        double tallest;

        // Builds every page in both languages with the longest texts it can have and fixes the page area to the tallest.
        void FixHeight()
        {
            bool en = L.En, keepData = rmData, keepPlugin = rmPlugin;
            var keepCheck = check; var keepOpts = opts; var keepError = lastError;
            measuring = true;
            tallest = 0;
            try
            {
                foreach (var lang in new[] { false, true })
                {
                    L.En = lang;
                    var variants = new[]
                    {
                        new SetupCheck { StreamDeck = true, PluginInstalled = "1.0.0.0", PluginBundled = "99.0.0.0", RunningFrom = "x" },
                        new SetupCheck { AirPods = "AirPods Pro 3", StreamDeck = true, PluginInstalled = "1.0.0.0", PluginBundled = "99.0.0.0",
                                         Installed = true, InstalledVersion = new Version(1, 0, 0, 0), OldAutostart = "x" },
                    };
                    foreach (var c in variants)
                    {
                        check = c;
                        opts = new SetupOptions { StartMenu = true, Desktop = true, Autostart = true, Tray = true, Plugin = true };
                        InstallPage(false);
                        InstallPage(true);
                        MaintainPage();
                        ChangePage();
                        RemovePage();
                        DonePage(true);
                        var steps = new[] { "step_stop", "step_copy", "step_start", "step_desktop", "step_auto", "step_tray", "step_sd", "step_apps", "step_run", "step_check" };
                        ShowPage(StepsPage(L.F("update_to", "99.12.31.2"), steps.Select(k => L.T(k))), null);
                    }
                    lastError = L.F("failed_sub", L.T("step_check"), L.T("not_running"));
                    FailedPage();
                }
            }
            finally
            {
                measuring = false;
                L.En = en; check = keepCheck; opts = keepOpts; lastError = keepError; rmData = keepData; rmPlugin = keepPlugin;
            }
            host.Height = Math.Ceiling(tallest);
        }

        // A page: content at the top, the buttons at the bottom edge.
        static FrameworkElement Page(UIElement content, UIElement bottom)
        {
            var g = new Grid { Width = ContentWidth };
            g.RowDefinitions.Add(new RowDefinition());
            g.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            g.Children.Add(content);
            if (bottom != null) { Grid.SetRow(bottom, 1); g.Children.Add(bottom); }
            return g;
        }

        // Bottom row: the way back (or the quieter choice) on the left, the way forward on the right.
        static UIElement Bar(FrameworkElement left, FrameworkElement right)
        {
            // One cell, no columns: an Auto column rounds its width down and cuts the round end off the button.
            var g = new Grid { Margin = new Thickness(0, 20, 0, 0) };
            if (left != null) { left.HorizontalAlignment = HorizontalAlignment.Left; left.VerticalAlignment = VerticalAlignment.Top; g.Children.Add(left); }
            if (right != null) { right.HorizontalAlignment = HorizontalAlignment.Right; right.VerticalAlignment = VerticalAlignment.Top; g.Children.Add(right); }
            return g;
        }

        // --render-setup <dir>: every page as PNG with a made-up check (for the README and for checking the look).
        internal static void RenderPages(string dir)
        {
            Directory.CreateDirectory(dir);
            foreach (var en in new[] { false, true })
            {
                L.En = en;
                string lang = en ? "en" : "de";
                var w = new SetupWindow(null);
                w.RefreshChrome();
                w.FixHeight();
                w.check = new SetupCheck { AirPods = "AirPods Pro 3", StreamDeck = true, PluginBundled = "26.11.26.0", InstalledVersion = new Version(26, 11, 26, 0) };
                w.check.Mics = new List<string> { "Mikrofon (USB-Mikrofon)", "Mikrofon (Realtek Audio)" };
                w.opts.Plugin = true;
                var pages = new List<KeyValuePair<string, Action>>
                {
                    new KeyValuePair<string, Action>("1-pruefen", () => w.InstallPage(false)),
                    new KeyValuePair<string, Action>("2-anpassen", () => w.InstallPage(true)),
                    new KeyValuePair<string, Action>("3-fortschritt", () => w.ProgressPreview()),
                    new KeyValuePair<string, Action>("4-fertig", () => w.DonePage(true)),
                    new KeyValuePair<string, Action>("5-installiert", () => w.MaintainPage()),
                    new KeyValuePair<string, Action>("6-aendern", () => { w.opts.Room = w.check.Mics[0]; w.ChangePage(); }),
                    new KeyValuePair<string, Action>("7-entfernen", () => { w.check.Installed = true; w.RemovePage(); }),
                    new KeyValuePair<string, Action>("8-fehler", () => { w.lastError = L.F("failed_sub", L.T("step_check"), L.T("not_running")); w.FailedPage(); }),
                };
                foreach (var page in pages)
                {
                    page.Value();
                    var card = (FrameworkElement)w.Content;
                    card.Measure(new Size(w.Width, double.PositiveInfinity));
                    card.Arrange(new Rect(card.DesiredSize));
                    card.UpdateLayout();
                    const double scale = 1.5;
                    var bmp = new System.Windows.Media.Imaging.RenderTargetBitmap((int)(card.DesiredSize.Width * scale), (int)(card.DesiredSize.Height * scale), 96 * scale, 96 * scale, PixelFormats.Pbgra32);
                    bmp.Render(card);
                    var enc = new System.Windows.Media.Imaging.PngBitmapEncoder();
                    enc.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(bmp));
                    using (var f = File.Create(System.IO.Path.Combine(dir, page.Key + "-" + lang + ".png"))) enc.Save(f);
                }
            }
        }

        // The progress page half way through (only for the pictures).
        void ProgressPreview()
        {
            var p = new StackPanel { Width = ContentWidth };
            p.Children.Add(Heading(L.T("check_title")));
            var list = new StackPanel { Margin = new Thickness(0, 6, 0, 0) };
            foreach (var key in new[] { "step_stop", "step_copy", "step_start", "step_desktop", "step_auto", "step_tray", "step_sd" })
            {
                Grid slot; TextBlock note;
                var row = ProgressRow(L.T(key), out slot, out note);
                if (key != "step_sd") { slot.Children.Clear(); slot.Children.Add(StatusIcon("ok")); }
                list.Children.Add(row);
            }
            p.Children.Add(list);
            ShowPage(p, null);
        }

        // ---- start ----

        void Start()
        {
            FixHeight();
            ShowPage(Working(L.T("working")), null);
            var t = new Thread(() =>
            {
                SetupCheck c;
                try { c = SetupCheck.Run(); }
                catch (Exception e) { SetupLog.Write("Check failed: " + e); c = new SetupCheck(); }
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    check = c;
                    opts.Plugin = c.StreamDeck && !c.PluginUpToDate && c.PluginBundled != null;
                    if (Quiet)
                    {
                        // A quiet update (from the app's update line) keeps what the user chose: deleted icons stay away,
                        // and a Stream Deck plugin installed earlier gets its new version too. A fresh quiet install skips it.
                        if (c.Installed) opts = CurrentOptions();
                        else opts.Plugin = false;
                        if (mode == "remove") { rmData = false; rmPlugin = false; RunRemove(); }
                        else RunInstall(!c.Installed ? "install" : c.InstalledVersion != null && SetupPaths.Version > c.InstalledVersion ? "update" : "repair");
                        return;
                    }
                    if (mode == "remove") RemovePage();
                    else if (c.Installed) MaintainPage();
                    else InstallPage(false);
                }));
            });
            t.IsBackground = true;
            t.Start();
        }

        UIElement Working(string text)
        {
            var p = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 20, 0, 20) };
            p.Children.Add(StatusIcon("spin"));
            p.Children.Add(new TextBlock { Text = text, FontSize = 15, Foreground = Brush(Muted), Margin = new Thickness(12, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center });
            return p;
        }

        // ---- page: check + quick / customize ----

        void InstallPage(bool customize)
        {
            var p = new StackPanel { Width = ContentWidth };
            p.Children.Add(Heading(L.T("check_title")));
            foreach (var row in CheckRows()) p.Children.Add(row);

            var area = new Border { ClipToBounds = true, Margin = new Thickness(0, 16, 0, 0) };
            area.Child = customize ? Toggles() : HappenList();
            p.Children.Add(area);

            // Forward on the right, "Anpassen"/"Zurück" on the left; "Ohne Installation starten" only on the first page.
            // The link sits above "Anpassen", so the button row stays at the bottom edge like on every other page.
            var bar = Bar(Button(L.T(customize ? "back" : "custom"), "plain", () => InstallPage(!customize)),
                          Button(L.T(customize ? "install" : "quick"), "primary", () => RunInstall("install")));
            UIElement bottom = bar;
            if (!customize)
            {
                var stack = new StackPanel { Margin = new Thickness(0, 20, 0, 0) };
                var link = Link(L.T("portable"), RunPortable, new Thickness(4, 0, 0, 12));
                stack.Children.Add(link);
                ((FrameworkElement)bar).Margin = new Thickness(0);
                stack.Children.Add(bar);
                bottom = stack;
            }
            ShowPage(Page(p, bottom), () => InstallPage(customize));
        }

        IEnumerable<UIElement> CheckRows()
        {
            yield return CheckRow(check.AirPods != null ? "ok" : "hint",
                check.AirPods != null ? L.F("airpods_ok", check.AirPods) : L.T("airpods_off"));
            if (!check.StreamDeck) yield return CheckRow("hint", L.T("sd_off"));
            else if (check.PluginUpToDate) yield return CheckRow("ok", L.F("sd_have", check.PluginInstalled));
            else if (check.PluginInstalled != null && check.PluginBundled != null) yield return CheckRow("ok", L.F("sd_old", check.PluginInstalled, check.PluginBundled));
            else yield return CheckRow("ok", L.T("sd_ok"));
            if (check.RunningFrom != null && !check.Installed) yield return CheckRow("hint", L.T("running"));
            else if (check.OldAutostart != null) yield return CheckRow("hint", L.T("portable_found"));
        }

        UIElement HappenList()
        {
            var p = new StackPanel();
            p.Children.Add(new TextBlock { Text = L.T("happen"), FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Brushes.White, Margin = new Thickness(0, 0, 0, 6) });
            var items = new List<string> { L.F("opt_copy", SetupPaths.InstallDirShort) };
            if (opts.StartMenu) items.Add(L.T("opt_start"));
            if (opts.Desktop) items.Add(L.T("opt_desktop"));
            if (opts.Autostart) items.Add(L.T("opt_auto"));
            if (opts.Tray) items.Add(L.T("opt_tray"));
            if (opts.Room != null) items.Add(L.T("opt_room"));
            if (opts.Plugin) items.Add(L.T("opt_sd"));
            items.Add(L.T("opt_apps"));
            items.Add(L.T("opt_startapp"));
            foreach (var i in items)
            {
                var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(2, 3, 0, 3) };
                row.Children.Add(new Ellipse { Width = 6, Height = 6, Fill = Brush(Green), Margin = new Thickness(0, 0, 10, 0), VerticalAlignment = VerticalAlignment.Center });
                row.Children.Add(new TextBlock { Text = i, FontSize = 14, Foreground = Brush(Color.FromRgb(0xDD, 0xDD, 0xDD)), TextWrapping = TextWrapping.Wrap, MaxWidth = ContentWidth - 20 });
                p.Children.Add(row);
            }
            return p;
        }

        // Switches for every point. changing = the maintenance "Ändern" page (shows the current state).
        UIElement Toggles()
        {
            var p = new Border { Background = Brush(Raised), CornerRadius = new CornerRadius(16), Padding = new Thickness(16, 4, 16, 4) };
            var list = new StackPanel();
            p.Child = list;
            Action<string, string, Func<bool>, Action<bool>, bool> add = (title, sub, get, set, enabled) =>
            {
                if (list.Children.Count > 0) list.Children.Add(new Rectangle { Height = 1, Fill = Brush(Line), Margin = new Thickness(0, 2, 0, 2) });
                list.Children.Add(ToggleRow(title, sub, get(), enabled, set));
            };
            add(L.T("opt_start"), L.T("opt_start_sub"), () => opts.StartMenu, v => opts.StartMenu = v, true);
            add(L.T("opt_desktop"), null, () => opts.Desktop, v => opts.Desktop = v, true);
            add(L.T("opt_auto"), L.T("opt_auto_sub"), () => opts.Autostart, v => opts.Autostart = v, true);
            add(L.T("opt_tray"), L.T("opt_tray_sub"), () => opts.Tray, v => opts.Tray = v, true);
            if (check.Mics.Count > 0 || opts.Room != null)
            {
                // Room level: switch, and under it the microphone (a click picks the next one).
                var mics = check.Mics.ToList();
                if (opts.Room != null && !mics.Contains(opts.Room)) mics.Add(opts.Room);
                string chosen = opts.Room ?? mics[0];
                var pick = new TextBlock { FontSize = 12.5, Foreground = Brush(Green), Margin = new Thickness(0, -4, 0, 8), Cursor = mics.Count > 1 ? Cursors.Hand : null };
                Action show = () =>
                {
                    pick.Text = L.F("opt_room_mic", chosen) + (mics.Count > 1 ? "  ·  " + L.T("opt_room_next") : "");
                    pick.Visibility = opts.Room != null ? Visibility.Visible : Visibility.Collapsed;
                };
                add(L.T("opt_room"), L.T("opt_room_sub"), () => opts.Room != null, v => { opts.Room = v ? chosen : null; show(); }, true);
                if (mics.Count > 1)
                    pick.MouseLeftButtonUp += (s, e) =>
                    {
                        chosen = mics[(mics.IndexOf(chosen) + 1) % mics.Count];
                        if (opts.Room != null) opts.Room = chosen;
                        show();
                    };
                show();
                list.Children.Add(pick);
            }
            if (!check.StreamDeck) add(L.T("opt_sd"), L.T("opt_sd_off"), () => false, v => { }, false);
            else if (check.PluginUpToDate) add(L.T("opt_sd"), L.F("opt_sd_have", check.PluginInstalled), () => true, v => { }, false);
            else if (check.PluginBundled != null) add(L.T("opt_sd"), L.T("opt_sd_sub"), () => opts.Plugin, v => opts.Plugin = v, true);
            return p;
        }

        // ---- page: installed (maintenance) ----

        void MaintainPage()
        {
            var p = new StackPanel { Width = ContentWidth };
            // Title and place, with a square folder button as high as both lines together.
            var top = new Grid { Margin = new Thickness(0, 0, 0, 10) };
            top.ColumnDefinitions.Add(new ColumnDefinition());
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var texts = new StackPanel();
            var title = Heading(L.T("installed_title"));
            title.Margin = new Thickness(0, 0, 0, 3);
            texts.Children.Add(title);
            var place = Sub(L.F("installed_ver", SetupPaths.Format(check.InstalledVersion), SetupPaths.InstallDirShort));
            place.Margin = new Thickness(0);
            texts.Children.Add(place);
            top.Children.Add(texts);
            var folder = IconButton("\ue8b7", 20, L.T("open_folder"), OpenInstallFolder);
            folder.Margin = new Thickness(14, 0, 0, 0);
            folder.VerticalAlignment = VerticalAlignment.Stretch;
            texts.Measure(new Size(ContentWidth - 80, double.PositiveInfinity));
            folder.Width = Math.Round(texts.DesiredSize.Height);
            Grid.SetColumn(folder, 1);
            top.Children.Add(folder);
            p.Children.Add(top);
            bool newer = !SetupPaths.IsInstalledCopy && check.InstalledVersion != null && SetupPaths.Version > check.InstalledVersion;
            bool older = !SetupPaths.IsInstalledCopy && check.InstalledVersion != null && SetupPaths.Version < check.InstalledVersion;
            if (newer) p.Children.Add(CheckRow("ok", L.F("update_hint", SetupPaths.Format(SetupPaths.Version))));
            if (older) p.Children.Add(CheckRow("hint", L.F("older_hint", SetupPaths.Format(SetupPaths.Version))));
            foreach (var row in CheckRows()) p.Children.Add(row);

            // Entfernen · Ändern · Reparieren in one row, a newer version as a full-width bar underneath.
            var bottom = new StackPanel { Margin = new Thickness(0, 20, 0, 0) };
            var actions = new Grid();
            for (int i = 0; i < 3; i++) actions.ColumnDefinitions.Add(new ColumnDefinition());
            var remove = Button(L.T("remove"), "danger-soft", RemovePage);
            remove.Margin = new Thickness(0, 0, 5, 0);
            var change = Button(L.T("change"), newer ? "plain" : "primary", () => { opts = CurrentOptions(); ChangePage(); });
            change.Margin = new Thickness(5, 0, 5, 0);
            Grid.SetColumn(change, 1);
            var repair = Button(L.T("repair"), "plain", () => { opts = CurrentOptions(); RunInstall("repair"); });
            repair.ToolTip = L.T("repair_sub");
            repair.Margin = new Thickness(5, 0, 0, 0);
            Grid.SetColumn(repair, 2);
            actions.Children.Add(remove); actions.Children.Add(change); actions.Children.Add(repair);
            bottom.Children.Add(actions);
            if (newer)
            {
                var up = Button(L.F("update_to", SetupPaths.Format(SetupPaths.Version)), "primary", () => { opts = CurrentOptions(); RunInstall("update"); });
                up.Margin = new Thickness(0, 10, 0, 0);
                bottom.Children.Add(up);
            }
            ShowPage(Page(p, bottom), MaintainPage);
        }

        // What is set up right now; a deleted icon stays off (Ändern/Reparieren never bring it back unasked).
        SetupOptions CurrentOptions()
        {
            return new SetupOptions
            {
                StartMenu = File.Exists(SetupPaths.StartMenuLink),
                Desktop = File.Exists(SetupPaths.DesktopLink),
                Autostart = SetupOps.AutostartOn(),
                Tray = Journal.Has("tray"),
                Room = check.Room,
                // Any older copy of our plugin gets the new version, also one installed by double-click before the setup existed.
                Plugin = check.StreamDeck && check.PluginInstalled != null && !check.PluginUpToDate && check.PluginBundled != null,
            };
        }

        void ChangePage()
        {
            var p = new StackPanel { Width = ContentWidth };
            p.Children.Add(Heading(L.T("change_title")));
            p.Children.Add(Toggles());
            ShowPage(Page(p, Bar(Button(L.T("back"), "plain", MaintainPage), Button(L.T("apply"), "primary", () => RunInstall("change")))), ChangePage);
        }

        // ---- page: remove ----

        bool rmData, rmPlugin;

        void RemovePage()
        {
            bool pluginThere = measuring || Directory.Exists(SetupPaths.PluginDir);
            rmPlugin = pluginThere && Journal.Has("plugin");
            Action draw = null;
            draw = () =>
            {
                var p = new StackPanel { Width = ContentWidth };
                p.Children.Add(Heading(L.T("remove_title")));
                p.Children.Add(Sub(L.T("remove_list")));
                var box = new Border { Background = Brush(Raised), CornerRadius = new CornerRadius(16), Padding = new Thickness(16, 4, 16, 4), Margin = new Thickness(0, 14, 0, 0) };
                var list = new StackPanel();
                box.Child = list;
                list.Children.Add(ToggleRow(L.T("rm_data"), L.T("rm_data_sub"), rmData, true, v => rmData = v));
                if (pluginThere)
                {
                    list.Children.Add(new Rectangle { Height = 1, Fill = Brush(Line), Margin = new Thickness(0, 2, 0, 2) });
                    list.Children.Add(ToggleRow(L.T("rm_sd"), L.T("rm_sd_sub"), rmPlugin, true, v => rmPlugin = v));
                }
                p.Children.Add(box);
                var cancel = Button(L.T("cancel"), "plain", () => { if (check.Installed && mode != "remove") MaintainPage(); else Close(); });
                ShowPage(Page(p, Bar(cancel, Button(L.T("remove"), "danger", RunRemove))), draw);
            };
            draw();
        }

        // ---- running steps ----

        class Step
        {
            public string Label;
            public Func<string> Do;   // returns a short note ("übersprungen") or null
        }

        void RunInstall(string kind)
        {
            var o = opts.Clone();
            var c = check;
            var steps = new List<Step>();
            bool wasRunning = SetupOps.AppRunning;
            if (wasRunning) steps.Add(new Step { Label = L.T("step_stop"), Do = () => { SetupOps.StopApp(); return null; } });
            if (kind != "change") steps.Add(new Step { Label = L.T("step_copy"), Do = () => { SetupOps.CopySelf(); return null; } });
            // Shortcuts: on = (re)create; off = only remove ours, and only when the user switched it off here.
            Func<string, bool, bool, Func<string>> link = (file, on, wasOn) => () =>
            {
                if (on) { SetupOps.SetLink(file); return null; }
                if (wasOn && SetupOps.PointsToInstalled(file)) File.Delete(file);
                return null;
            };
            bool startWas = File.Exists(SetupPaths.StartMenuLink), deskWas = File.Exists(SetupPaths.DesktopLink);
            if (o.StartMenu || (kind == "change" && startWas)) steps.Add(new Step { Label = L.T("step_start"), Do = link(SetupPaths.StartMenuLink, o.StartMenu, startWas) });
            if (o.Desktop || (kind == "change" && deskWas)) steps.Add(new Step { Label = L.T("step_desktop"), Do = link(SetupPaths.DesktopLink, o.Desktop, deskWas) });
            if (o.Autostart) steps.Add(new Step { Label = L.T("step_auto"), Do = () => { SetupOps.SetAutostart(true); return null; } });
            else if (SetupOps.AutostartOn()) steps.Add(new Step { Label = L.T("step_noauto"), Do = () => { SetupOps.SetAutostart(false); return null; } });
            if (o.Tray) steps.Add(new Step { Label = L.T("step_tray"), Do = () => { SetupOps.SetTray(true); return null; } });
            else if (kind == "change" && Journal.Has("tray")) steps.Add(new Step { Label = L.T("step_tray"), Do = () => { SetupOps.SetTray(false); return null; } });
            if (o.Room != c.Room) steps.Add(new Step { Label = L.T("step_room"), Do = () => { SetupOps.SetRoom(o.Room); return null; } });
            bool plugin = o.Plugin && c.StreamDeck && !c.PluginUpToDate && c.PluginBundled != null;
            if (plugin) steps.Add(new Step { Label = L.T("step_sd"), Do = () => { SetupOps.InstallPlugin(); return null; } });
            steps.Add(new Step { Label = L.T("step_apps"), Do = () => { SetupOps.WriteUninstallEntry(); return null; } });
            steps.Add(new Step { Label = L.T("step_run"), Do = () => { if (!SetupOps.AppRunning) SetupOps.StartApp(); else SetupOps.ShowCard(); return null; } });
            steps.Add(new Step { Label = L.T("step_check"), Do = () => { if (!SetupOps.WaitUntilRunning(12000)) throw new Exception(L.T("not_running")); return null; } });

            SetupLog.Write("Setup " + kind + " " + SetupPaths.Format(SetupPaths.Version) + ": desktop=" + o.Desktop + " start=" + o.StartMenu
                + " auto=" + o.Autostart + " tray=" + o.Tray + " room=" + (o.Room != null) + " plugin=" + plugin + " airpods=" + (c.AirPods ?? "-"));
            RunSteps(kind == "update" ? L.F("update_to", SetupPaths.Format(SetupPaths.Version)) : L.T(kind == "install" ? "check_title" : kind), steps, ok =>
            {
                if (ok) { DonePage(plugin); return; }
                // A failed update must not leave the user without the app: start the copy that is there again.
                if (wasRunning && !SetupOps.AppRunning && File.Exists(SetupPaths.InstalledExe))
                    try { SetupOps.StartApp(); } catch (Exception e) { SetupLog.Write("Restart after failure: " + e.Message); }
                FailedPage();
            });
        }

        void RunRemove()
        {
            bool data = rmData, plugin = rmPlugin;
            var steps = new List<Step>();
            steps.Add(new Step { Label = L.T("step_stop"), Do = () => { if (!SetupOps.AppRunning) return L.T("skipped"); SetupOps.StopApp(); return null; } });
            steps.Add(new Step { Label = L.T("step_links"), Do = () => { SetupOps.RemoveLinks(); return null; } });
            steps.Add(new Step { Label = L.T("step_unreg"), Do = () => { SetupOps.RemoveRegistration(); return null; } });
            if (plugin) steps.Add(new Step { Label = L.T("step_rmsd"), Do = () => { SetupOps.RemovePlugin(); return null; } });
            bool complete = true;
            steps.Add(new Step { Label = L.T("step_files"), Do = () => { complete = SetupOps.RemoveFiles(); return null; } });
            steps.Add(new Step { Label = L.T(data ? "step_data" : "step_tidy"), Do = () => { SetupOps.RemoveData(data); return null; } });
            SetupLog.Write("Remove: settings=" + data + " plugin=" + plugin);
            RunSteps(L.T("remove"), steps, ok =>
            {
                if (!ok) { FailedPage(); return; }
                var p = new StackPanel { Width = ContentWidth };
                p.Children.Add(BigMark(true));
                p.Children.Add(Heading(L.T("removed"), HorizontalAlignment.Center));
                p.Children.Add(Sub(L.T("removed_sub"), true));
                if (!data) p.Children.Add(Sub(L.T("removed_kept"), true));
                if (!complete) p.Children.Add(Sub(L.T("removed_later"), true));
                var b = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 20, 0, 0) };
                b.Children.Add(Button(L.T("close"), "plain", Close));
                p.Children.Add(b);
                ShowPage(p, null);
            });
        }

        void RunSteps(string title, List<Step> steps, Action<bool> done)
        {
            busy = true;
            var p = StepsPage(title, new string[0]);
            var list = (StackPanel)p.Children[1];
            ShowPage(p, null);
            var t = new Thread(() =>
            {
                bool ok = true;
                foreach (var s in steps)
                {
                    Grid iconSlot = null; TextBlock note = null;
                    Dispatcher.Invoke(new Action(() =>
                    {
                        var row = ProgressRow(s.Label, out iconSlot, out note);
                        list.Children.Add(row);
                        row.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180)));
                    }));
                    string result = null; Exception error = null;
                    var started = DateTime.Now;
                    try { result = s.Do(); }
                    catch (Exception e) { error = e; }
                    var wait = 260 - (int)(DateTime.Now - started).TotalMilliseconds;
                    if (wait > 0) Thread.Sleep(wait);   // readable, not a blur
                    Dispatcher.Invoke(new Action(() =>
                    {
                        iconSlot.Children.Clear();
                        iconSlot.Children.Add(StatusIcon(error != null ? "fail" : result != null ? "skip" : "ok"));
                        if (error != null) { note.Text = error.Message; note.Foreground = Brush(Red); }
                        else if (result != null) note.Text = result;
                    }));
                    if (error != null)
                    {
                        lastError = L.F("failed_sub", s.Label, error.Message);
                        SetupLog.Write("Step failed: " + s.Label + ": " + error);
                        ok = false;
                        break;
                    }
                    SetupLog.Write("Step ok: " + s.Label + (result != null ? " (" + result + ")" : ""));
                }
                Thread.Sleep(350);
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    busy = false;
                    done(ok);
                    if (!ok) ExitCode = 1;
                    if (Quiet)
                    {
                        var close = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1500) };
                        close.Tick += delegate { close.Stop(); Close(); };
                        close.Start();
                    }
                }));
            });
            t.IsBackground = true;
            t.Start();
        }

        // Heading plus the list the steps appear in (labels: rows shown right away, for measuring).
        static StackPanel StepsPage(string title, IEnumerable<string> labels)
        {
            var p = new StackPanel { Width = ContentWidth };
            p.Children.Add(Heading(title));
            var list = new StackPanel { Margin = new Thickness(0, 6, 0, 0) };
            foreach (var label in labels) { Grid slot; TextBlock note; list.Children.Add(ProgressRow(label, out slot, out note)); }
            p.Children.Add(list);
            return p;
        }

        // ---- page: done / failed ----

        void DonePage(bool plugin)
        {
            Action draw = null;
            draw = () =>
            {
                var p = new StackPanel { Width = ContentWidth };
                p.Children.Add(BigMark(true));
                p.Children.Add(Heading(L.F("up_ver", SetupPaths.Format(SetupPaths.Version)), HorizontalAlignment.Center));
                p.Children.Add(Sub(L.T("done_card"), true));
                p.Children.Add(Sub(L.T(check.AirPods != null ? "done_airpods" : "done_noairpods"), true));
                if (plugin) p.Children.Add(Sub(L.T("done_sd"), true));
                p.Children.Add(Sub(L.T("done_settings"), true));
                // "App öffnen" on the right; left of it the round warning button, whose label slides out to the left on hover.
                // Closing is the X at the top.
                var b = new StackPanel { Orientation = Orientation.Horizontal };
                b.Children.Add(ReportButton());
                var open = Button(L.T("open_app"), "primary", SetupOps.ShowCard);
                open.Margin = new Thickness(10, 0, 0, 0);
                b.Children.Add(open);
                ShowPage(Page(p, Bar(null, b)), draw);
            };
            draw();
        }

        void FailedPage()
        {
            Action draw = null;
            draw = () =>
            {
                var p = new StackPanel { Width = ContentWidth };
                p.Children.Add(BigMark(false));
                p.Children.Add(Heading(L.T("failed"), HorizontalAlignment.Center));
                if (lastError != null) p.Children.Add(Sub(lastError, true));
                var b = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 22, 0, 0) };
                var report = Button(L.T("report"), "primary", Report);
                report.Margin = new Thickness(0, 0, 10, 0);
                b.Children.Add(report);
                b.Children.Add(Button(L.T("close"), "plain", Close));
                p.Children.Add(b);
                ShowPage(p, draw);
            };
            draw();
        }

        // Opens a new GitHub issue with version, Windows and the end of the logs (user folder hidden).
        void Report()
        {
            var body = new System.Text.StringBuilder();
            body.AppendLine(L.En ? "**What happened?**" : "**Was ist passiert?**");
            body.AppendLine();
            body.AppendLine();
            body.AppendLine("---");
            body.AppendLine("Version: " + SetupPaths.Format(SetupPaths.Version));
            body.AppendLine("Windows: " + Environment.OSVersion.Version);
            if (check != null)
                body.AppendLine("AirPods: " + (check.AirPods ?? "-") + " · Stream Deck: " + (check.StreamDeck ? "ja/yes" : "-") + " · Plugin: " + (check.PluginInstalled ?? "-"));
            if (lastError != null) body.AppendLine("Fehler/Error: " + SetupLog.Anonymize(lastError));
            body.AppendLine();
            body.AppendLine("```");
            body.AppendLine(SetupLog.Tail(25));
            body.AppendLine("```");
            string text = body.ToString();
            if (text.Length > 5500) text = text.Substring(0, 5500) + "\n…\n```";
            string url = "https://github.com/" + SetupPaths.Repo + "/issues/new?title=" + Uri.EscapeDataString("Setup: ")
                + "&body=" + Uri.EscapeDataString(text);
            try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); } catch { }
        }

        void RunPortable()
        {
            try { Process.Start(new ProcessStartInfo(SetupPaths.Self, "--app") { UseShellExecute = false }); } catch { }
            Close();
        }

        // ---- building blocks ----

        static SolidColorBrush Brush(Color c) { var b = new SolidColorBrush(c); b.Freeze(); return b; }

        static TextBlock Heading(string text, HorizontalAlignment align = HorizontalAlignment.Left)
        {
            return new TextBlock { Text = text, FontSize = 19, FontWeight = FontWeights.SemiBold, Foreground = Brushes.White, Margin = new Thickness(0, 0, 0, 10), HorizontalAlignment = align };
        }

        static TextBlock Sub(string text, bool center = false)
        {
            return new TextBlock
            {
                Text = text, FontSize = 14, Foreground = Brush(Color.FromRgb(0xC8, 0xC8, 0xC8)), TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 6), TextAlignment = center ? TextAlignment.Center : TextAlignment.Left,
                HorizontalAlignment = center ? HorizontalAlignment.Center : HorizontalAlignment.Left, MaxWidth = ContentWidth
            };
        }

        static UIElement CheckRow(string kind, string text)
        {
            var g = new Grid { Margin = new Thickness(0, 4, 0, 4) };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(32) });
            g.ColumnDefinitions.Add(new ColumnDefinition());
            var icon = StatusIcon(kind);
            ((FrameworkElement)icon).VerticalAlignment = VerticalAlignment.Top;
            ((FrameworkElement)icon).Margin = new Thickness(0, 1, 0, 0);
            g.Children.Add(icon);
            var t = new TextBlock { Text = text, FontSize = 14.5, Foreground = Brushes.White, TextWrapping = TextWrapping.Wrap };
            Grid.SetColumn(t, 1);
            g.Children.Add(t);
            return g;
        }

        static UIElement ProgressRow(string text, out Grid iconSlot, out TextBlock note)
        {
            var g = new Grid { Margin = new Thickness(0, 5, 0, 5) };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(32) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            g.ColumnDefinitions.Add(new ColumnDefinition());
            iconSlot = new Grid { Width = 22, Height = 22, HorizontalAlignment = HorizontalAlignment.Left };
            iconSlot.Children.Add(StatusIcon("spin"));
            g.Children.Add(iconSlot);
            var t = new TextBlock { Text = text, FontSize = 14.5, Foreground = Brushes.White, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(t, 1);
            g.Children.Add(t);
            note = new TextBlock { FontSize = 13, Foreground = Brush(Muted), Margin = new Thickness(10, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.Wrap };
            Grid.SetColumn(note, 2);
            g.Children.Add(note);
            return g;
        }

        // ok = green check, hint = yellow !, fail = red cross, skip = grey dash, spin = turning arc.
        static UIElement StatusIcon(string kind)
        {
            var g = new Grid { Width = 22, Height = 22 };
            if (kind == "spin")
            {
                var arc = new Path
                {
                    Data = Geometry.Parse("M11,2 A9,9 0 1 1 2,11"), Stroke = Brush(Muted), StrokeThickness = 2.2,
                    StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
                    RenderTransformOrigin = new Point(0.5, 0.5), Width = 22, Height = 22
                };
                var rot = new RotateTransform();
                arc.RenderTransform = rot;
                // Turns only while it is on screen: a replaced spinner would otherwise keep the window redrawing.
                arc.Loaded += delegate { rot.BeginAnimation(RotateTransform.AngleProperty, new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(900)) { RepeatBehavior = RepeatBehavior.Forever }); };
                arc.Unloaded += delegate { rot.BeginAnimation(RotateTransform.AngleProperty, null); };
                g.Children.Add(arc);
                return g;
            }
            Color c = kind == "ok" ? Green : kind == "hint" ? Yellow : kind == "fail" ? Red : Color.FromRgb(0x63, 0x63, 0x66);
            g.Children.Add(new Ellipse { Fill = Brush(c) });
            var dark = Brush(Color.FromRgb(0x1C, 0x1C, 0x1C));
            if (kind == "ok")
                g.Children.Add(new Path { Data = Geometry.Parse("M6.3,11.4 L9.6,14.6 L15.8,7.8"), Stroke = dark, StrokeThickness = 2.3, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round });
            else if (kind == "hint")
            {
                g.Children.Add(new Path { Data = Geometry.Parse("M11,5.6 L11,12.4"), Stroke = dark, StrokeThickness = 2.4, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
                g.Children.Add(new Ellipse { Width = 3, Height = 3, Fill = dark, Margin = new Thickness(0, 9.5, 0, 0) });
            }
            else if (kind == "fail")
                g.Children.Add(new Path { Data = Geometry.Parse("M7.3,7.3 L14.7,14.7 M14.7,7.3 L7.3,14.7"), Stroke = dark, StrokeThickness = 2.3, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
            else
                g.Children.Add(new Path { Data = Geometry.Parse("M7,11 L15,11"), Stroke = dark, StrokeThickness = 2.3, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
            return g;
        }

        static UIElement BigMark(bool ok)
        {
            var g = new Grid { Width = 72, Height = 72, Margin = new Thickness(0, 6, 0, 14), HorizontalAlignment = HorizontalAlignment.Center };
            g.Children.Add(new Ellipse { Fill = Brush(ok ? Green : Red) });
            g.Children.Add(new Path
            {
                Data = Geometry.Parse(ok ? "M21,37 L31.5,47.5 L52,25" : "M25,25 L47,47 M47,25 L25,47"),
                Stroke = Brush(Color.FromRgb(0x1C, 0x1C, 0x1C)), StrokeThickness = 6.5,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
            });
            var scale = new ScaleTransform(0.6, 0.6, 36, 36);
            g.RenderTransform = scale;
            var pop = new DoubleAnimation(0.6, 1, TimeSpan.FromMilliseconds(260)) { EasingFunction = new BackEase { Amplitude = 0.4, EasingMode = EasingMode.EaseOut } };
            scale.BeginAnimation(ScaleTransform.ScaleXProperty, pop);
            scale.BeginAnimation(ScaleTransform.ScaleYProperty, pop);
            return g;
        }

        // primary = green (the recommended way), plain = quiet, danger = red, danger-soft = red text only.
        static FrameworkElement Button(string text, string kind, Action click)
        {
            Color bg, hover, fg;
            switch (kind)
            {
                case "primary": bg = Green; hover = Color.FromRgb(0x4C, 0xDD, 0x70); fg = Color.FromRgb(0x0B, 0x0B, 0x0B); break;
                case "danger": bg = Red; hover = Color.FromRgb(0xFF, 0x63, 0x5A); fg = Colors.White; break;
                case "danger-soft": bg = Color.FromArgb(0x2E, 0xFF, 0x45, 0x3A); hover = Color.FromArgb(0x5C, 0xFF, 0x45, 0x3A); fg = Color.FromRgb(0xFF, 0x8A, 0x82); break;
                default: bg = Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF); hover = Color.FromArgb(0x3A, 0xFF, 0xFF, 0xFF); fg = Colors.White; break;
            }
            var brush = new SolidColorBrush(bg);
            var b = new Border
            {
                Background = brush, CornerRadius = new CornerRadius(23), Height = 46, Padding = new Thickness(22, 0, 22, 0),
                Cursor = Cursors.Hand,
                Child = new TextBlock { Text = text, FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Brush(fg), VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center }
            };
            b.MouseEnter += delegate { brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(hover, TimeSpan.FromMilliseconds(150))); };
            b.MouseLeave += delegate { brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(bg, TimeSpan.FromMilliseconds(150))); };
            b.MouseLeftButtonDown += (s, e) => e.Handled = true;
            b.MouseLeftButtonUp += (s, e) => { e.Handled = true; click(); };
            return b;
        }

        // Round button with a warning triangle; on hover a bar with "Problem melden" slides out to the left.
        FrameworkElement ReportButton()
        {
            Color rest = Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF), lit = Color.FromArgb(0x3A, 0xFF, 0xFF, 0xFF);
            var brush = new SolidColorBrush(rest);
            var label = new TextBlock
            {
                Text = L.T("report"), FontSize = 15, FontWeight = FontWeights.SemiBold, Foreground = Brushes.White,
                VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(20, 0, 0, 0)
            };
            label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            double full = Math.Ceiling(label.DesiredSize.Width);
            label.Width = full - 20;
            var slide = new Border { Width = 0, ClipToBounds = true, Child = label };
            var icon = new Canvas { Width = 46, Height = 46 };
            var white = Brush(Color.FromRgb(0xF2, 0xF2, 0xF2));
            icon.Children.Add(new Path
            {
                Data = Geometry.Parse("M23,13.2 L33.6,31.8 L12.4,31.8 Z"), Stroke = white, StrokeThickness = 2,
                StrokeLineJoin = PenLineJoin.Round
            });
            icon.Children.Add(new Path { Data = Geometry.Parse("M23,19.6 L23,25.2"), Stroke = white, StrokeThickness = 2.2, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round });
            var dot = new Ellipse { Width = 2.8, Height = 2.8, Fill = white };
            Canvas.SetLeft(dot, 21.6); Canvas.SetTop(dot, 27.4);
            icon.Children.Add(dot);
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            row.Children.Add(slide);
            row.Children.Add(icon);
            var b = new Border { Background = brush, CornerRadius = new CornerRadius(23), Height = 46, Child = row, Cursor = Cursors.Hand, HorizontalAlignment = HorizontalAlignment.Right };
            var d = TimeSpan.FromMilliseconds(240);
            b.MouseEnter += delegate
            {
                slide.BeginAnimation(WidthProperty, new DoubleAnimation(full, d) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
                brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(lit, TimeSpan.FromMilliseconds(150)));
            };
            b.MouseLeave += delegate
            {
                slide.BeginAnimation(WidthProperty, new DoubleAnimation(0, d) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
                brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(rest, TimeSpan.FromMilliseconds(150)));
            };
            b.MouseLeftButtonDown += (s, e) => e.Handled = true;
            b.MouseLeftButtonUp += (s, e) => { e.Handled = true; Report(); };
            return b;
        }

        // Square button with a single icon (Segoe Fluent Icons).
        static FrameworkElement IconButton(string glyph, double size, string tip, Action click)
        {
            Color rest = Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF), lit = Color.FromArgb(0x3A, 0xFF, 0xFF, 0xFF);
            var brush = new SolidColorBrush(rest);
            var b = new Border
            {
                Background = brush, CornerRadius = new CornerRadius(12), Cursor = Cursors.Hand, ToolTip = tip,
                Child = new TextBlock
                {
                    Text = glyph, FontFamily = new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets"), FontSize = size, Foreground = Brushes.White,
                    HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center
                }
            };
            b.MouseEnter += delegate { brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(lit, TimeSpan.FromMilliseconds(150))); };
            b.MouseLeave += delegate { brush.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(rest, TimeSpan.FromMilliseconds(150))); };
            b.MouseLeftButtonDown += (s, e) => e.Handled = true;
            b.MouseLeftButtonUp += (s, e) => { e.Handled = true; click(); };
            return b;
        }

        static void OpenInstallFolder()
        {
            try { Process.Start(new ProcessStartInfo("explorer.exe", "\"" + SetupPaths.InstallDir + "\"") { UseShellExecute = true }); } catch { }
        }

        static FrameworkElement Link(string text, Action click, Thickness margin)
        {
            var t = new TextBlock
            {
                Text = text, FontSize = 13.5, Foreground = Brush(Muted), Margin = margin, Cursor = Cursors.Hand,
                HorizontalAlignment = HorizontalAlignment.Left, Background = Brushes.Transparent
            };
            t.MouseEnter += delegate { t.Foreground = Brushes.White; t.TextDecorations = TextDecorations.Underline; };
            t.MouseLeave += delegate { t.Foreground = Brush(Muted); t.TextDecorations = null; };
            t.MouseLeftButtonDown += (s, e) => e.Handled = true;
            t.MouseLeftButtonUp += (s, e) => { e.Handled = true; click(); };
            return t;
        }

        static UIElement ToggleRow(string title, string sub, bool on, bool enabled, Action<bool> set)
        {
            var g = new Grid { Margin = new Thickness(0, 8, 0, 8), Background = Brushes.Transparent, Opacity = enabled ? 1 : 0.5 };
            g.ColumnDefinitions.Add(new ColumnDefinition());
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(new TextBlock { Text = title, FontSize = 15, Foreground = Brushes.White, TextWrapping = TextWrapping.Wrap });
            if (sub != null) texts.Children.Add(new TextBlock { Text = sub, FontSize = 12.5, Foreground = Brush(Muted), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 2, 12, 0) });
            g.Children.Add(texts);

            var track = new SolidColorBrush(on ? Green : Color.FromArgb(0x48, 0xFF, 0xFF, 0xFF));
            var knob = new Ellipse { Width = 23, Height = 23, Fill = Brushes.White, HorizontalAlignment = HorizontalAlignment.Left, Effect = new DropShadowEffect { BlurRadius = 4, ShadowDepth = 1, Opacity = 0.3 } };
            var move = new TranslateTransform(on ? 20 : 0, 0);
            knob.RenderTransform = move;
            var sw = new Border { Width = 47, Height = 27, CornerRadius = new CornerRadius(13.5), Background = track, Padding = new Thickness(2), Child = knob, VerticalAlignment = VerticalAlignment.Center };
            Grid.SetColumn(sw, 1);
            g.Children.Add(sw);
            if (!enabled) return g;
            g.Cursor = Cursors.Hand;
            bool state = on;
            g.MouseLeftButtonDown += (s, e) => e.Handled = true;
            g.MouseLeftButtonUp += (s, e) =>
            {
                e.Handled = true;
                state = !state;
                var d = TimeSpan.FromMilliseconds(180);
                move.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(state ? 20 : 0, d) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
                track.BeginAnimation(SolidColorBrush.ColorProperty, new ColorAnimation(state ? Green : Color.FromArgb(0x48, 0xFF, 0xFF, 0xFF), d));
                set(state);
            };
            return g;
        }
    }
}
