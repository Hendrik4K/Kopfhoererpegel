using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Interop;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using System.Runtime.InteropServices;

namespace Kopfhoererpegel
{
    public enum Status { Off, Idle, Ok, Loud, VeryLoud }

    // The hover card above the tray icon in the style of the iPhone's "Kopfhörerpegel": title, status with icon,
    // dB value and a bar of 18 segments (5 dB each, 20–110 dB) that light up softly. Never takes the focus.
    public class Popup : Window
    {
        static readonly Color Text = Colors.White;
        static readonly Color Muted = Color.FromRgb(0x9E, 0x9E, 0x9E);
        static readonly Color Dark = Color.FromRgb(0x1C, 0x1C, 0x1C);
        static readonly Color Unlit = Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF);
        public static readonly Color Green = Color.FromRgb(0x30, 0xD1, 0x58);   // iOS system colours (dark)
        public static readonly Color Yellow = Color.FromRgb(0xFF, 0xD6, 0x0A);
        public static readonly Color Red = Color.FromRgb(0xFF, 0x45, 0x3A);
        static readonly FontFamily DisplayFont = new FontFamily("Segoe UI Variable Display, Segoe UI");

        public const double LoudFrom = 80, VeryLoudFrom = 90;
        const double Corner = 49;  // corner radius in DIPs (the user's choice from the Feintuning round)

        readonly Border rim = new Border();
        public const double ScaleMin = 20, ScaleMax = 110;
        const int Segments = 18;                                       // 5 dB each
        const double SegWidth = 10, SegGap = 8, SegHeight = 26, MarkHeight = 34;
        const double BarWidth = Segments * SegWidth + (Segments - 1) * SegGap;
        static readonly int MarkIndex = (int)((LoudFrom - ScaleMin) / 5);  // the taller segment starts at 80 dB

        readonly TextBlock status = new TextBlock(), range = new TextBlock(), number = new TextBlock(), unit = new TextBlock();
        readonly SmoothText statusText, rangeText;
        readonly TextBlock titleLabel, minLabel;
        readonly Rectangle foldLine = new Rectangle();
        readonly ScaleTransform numberFold = new ScaleTransform();
        readonly SolidColorBrush valueBrush = new SolidColorBrush(Text), dotBrush = new SolidColorBrush(Muted);
        FrameworkElement statusRow;
        readonly Canvas viewport = new Canvas();
        double viewHeight;

        // Start notice: "Kopfhörerpegel läuft" in the title, so a start without AirPods is still visible.
        bool running, room;
        public void ShowRunning(bool on)
        {
            running = on;
            UpdateTitle();
            if (on && introT > TitleHold) StartIntro();
        }

        // "Raumpegel" while the room microphone measures (local add-on, no AirPods connected).
        void UpdateTitle()
        {
            var t = (room ? "Raumpegel" : "Kopfhörerpegel") + (running ? " läuft" : "");
            if (titleLabel.Text != t) titleLabel.Text = t;
        }

        public void SetRoom(bool on)
        {
            if (room == on) return;
            room = on;
            UpdateTitle();
            ApplyRoomContent();
            if (room && expandTarget > 0.5) StartSlider();
            ApplyExpand();
            if (SettingsShown) { RefreshSettings(); SyncHeight(true); }
        }
        readonly Ellipse statusDot = new Ellipse(), bangDot = new Ellipse();
        readonly Path statusMark = new Path();
        readonly Rectangle[] segments = new Rectangle[Segments];
        double shownLevel = ScaleMin;  // animated level for the segments
        public bool Pinned;
        public bool FadingOut;

        public static Status StatusOf(Reading r)
        {
            if (!r.Connected) return Status.Off;
            if (double.IsNaN(r.Level)) return Status.Idle;
            return r.Level >= VeryLoudFrom ? Status.VeryLoud : r.Level >= LoudFrom ? Status.Loud : Status.Ok;
        }

        public static Color ColorOf(Status s)
        {
            return s == Status.VeryLoud ? Red : s == Status.Loud ? Yellow : s == Status.Ok ? Green : Muted;
        }

        public Popup()
        {
            WindowStyle = WindowStyle.None;
            AllowsTransparency = true;
            Background = Brushes.Transparent;
            ResizeMode = ResizeMode.NoResize;
            ShowInTaskbar = false;
            ShowActivated = false;
            Topmost = true;
            Focusable = false;
            IsHitTestVisible = false;
            SizeToContent = SizeToContent.WidthAndHeight;
            FontFamily = DisplayFont;

            // Status: round icon (check / exclamation mark / dash, morphing into each other), text, and on hover the normal
            // range of that status; the dB value on the right, whose number folds into a line when nothing plays.
            statusDot.Width = statusDot.Height = 22;
            statusDot.Fill = dotBrush;
            statusMark.StrokeThickness = 2.2;
            statusMark.StrokeStartLineCap = statusMark.StrokeEndLineCap = PenLineCap.Round;
            statusMark.StrokeLineJoin = PenLineJoin.Round;
            statusMark.Stroke = new SolidColorBrush(Dark);
            bangDot.Width = bangDot.Height = 2.8;
            bangDot.Fill = new SolidColorBrush(Dark);
            bangDot.HorizontalAlignment = HorizontalAlignment.Left; bangDot.VerticalAlignment = VerticalAlignment.Top;
            bangDot.Margin = new Thickness(11 - 1.4, 16.1 - 1.4, 0, 0);
            var icon = new Grid { Width = 22, Height = 22, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 1, 9, 0) };
            icon.Children.Add(statusDot);
            icon.Children.Add(statusMark);
            icon.Children.Add(bangDot);
            status.FontSize = 21; status.FontWeight = FontWeights.SemiBold; status.Foreground = new SolidColorBrush(Text);
            range.FontSize = 15; range.Foreground = new SolidColorBrush(Muted); range.VerticalAlignment = VerticalAlignment.Center; range.Margin = new Thickness(10, 3, 0, 0);
            statusText = new SmoothText(status);
            rangeText = new SmoothText(range);
            var left = new StackPanel { Orientation = Orientation.Horizontal };
            left.Children.Add(icon);
            left.Children.Add(status);
            left.Children.Add(range);
            number.FontSize = 21; number.FontWeight = FontWeights.SemiBold; number.Foreground = valueBrush;
            number.RenderTransform = numberFold; number.RenderTransformOrigin = new Point(0.5, 0.56);
            foldLine.Height = 2.6; foldLine.RadiusX = foldLine.RadiusY = 1.3; foldLine.Fill = valueBrush; foldLine.Opacity = 0;
            foldLine.VerticalAlignment = VerticalAlignment.Center; foldLine.Margin = new Thickness(1, 3, 1, 0);
            var numberHost = new Grid();
            numberHost.Children.Add(number);
            numberHost.Children.Add(foldLine);
            unit.Text = "dB"; unit.FontSize = 21; unit.FontWeight = FontWeights.SemiBold; unit.Foreground = valueBrush; unit.Margin = new Thickness(5, 0, 0, 0);
            var valueBox = new StackPanel { Orientation = Orientation.Horizontal };
            valueBox.Children.Add(numberHost);
            valueBox.Children.Add(unit);
            var row = new DockPanel { LastChildFill = false, Margin = new Thickness(0, 0, 0, 12), Background = Brushes.Transparent };
            DockPanel.SetDock(valueBox, Dock.Right);
            row.Children.Add(valueBox);
            row.Children.Add(left);
            statusRow = row;

            var bar = new Canvas { Width = BarWidth, Height = MarkHeight };
            for (int i = 0; i < Segments; i++)
            {
                var h = i == MarkIndex ? MarkHeight : SegHeight;
                segments[i] = new Rectangle { Width = SegWidth, Height = h, RadiusX = 2, RadiusY = 2, Fill = new SolidColorBrush(Unlit) };
                Canvas.SetLeft(segments[i], i * (SegWidth + SegGap));
                Canvas.SetTop(segments[i], (MarkHeight - h) / 2);
                bar.Children.Add(segments[i]);
            }

            // Fixed labels under the bar
            var markCenter = MarkIndex * (SegWidth + SegGap) + SegWidth / 2;
            var labels = new Canvas { Width = BarWidth, Height = 18, Margin = new Thickness(0, 6, 0, 0) };
            // Bottom left: "Kopfhörerpegel" writes itself in when the card appears, and after a while makes room for the "20".
            minLabel = Label(ScaleMin.ToString("0"), 0, false);
            labels.Children.Add(minLabel);
            titleLabel = Label("Kopfhörerpegel", 0, false);
            titleLabel.FontWeight = FontWeights.SemiBold;
            titleLabel.Opacity = 0;
            var mask = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
            mask.GradientStops.Add(revealA);
            mask.GradientStops.Add(revealB);
            revealMask = mask;
            labels.Children.Add(titleLabel);
            labels.Children.Add(Label(LoudFrom.ToString("0"), markCenter, true));
            var max = Label(ScaleMax.ToString("0"), 0, false);
            max.Width = 40; max.TextAlignment = TextAlignment.Right;
            Canvas.SetLeft(max, BarWidth - 40);
            labels.Children.Add(max);

            var stack = levelView;
            stack.Margin = new Thickness(28, 18, 28, 16);
            stack.Children.Add(row);
            stack.Children.Add(bar);
            stack.Children.Add(labels);
            // Both views share one cell. The card keeps its bottom edge: the views hang from the bottom of a canvas whose
            // height follows the visible view smoothly, so switching views or unfolding the calibration grows it upwards.
            views.Children.Add(levelView);
            views.Children.Add(BuildSettings());
            views.Width = BarWidth + 56;
            Canvas.SetBottom(views, 0);
            viewport.Width = views.Width;
            viewport.Children.Add(views);
            SourceInitialized += delegate { NoActivate(); };
            // Frosted card with big iOS-like corners: a blurred picture of what lies behind the card (taken when it opens), a dark tint,
            // a thin light rim, then the content, all clipped to a rounded rectangle (anti-aliased, unlike a window region).
            backdrop.Stretch = Stretch.Fill;
            backdrop.Effect = new BlurEffect { Radius = BlurRadius, KernelType = KernelType.Gaussian, RenderingBias = RenderingBias.Performance };
            var canvas = new Canvas();
            canvas.Children.Add(backdrop);
            card.Children.Add(canvas);
            card.Children.Add(new Border { Background = new SolidColorBrush(Color.FromArgb(0xB4, 0x1C, 0x1C, 0x1E)) });
            rim.BorderThickness = new Thickness(1);
            rim.BorderBrush = new SolidColorBrush(Color.FromArgb(0x38, 0xFF, 0xFF, 0xFF));
            card.Children.Add(rim);
            card.Children.Add(viewport);
            card.SizeChanged += delegate { SetCorner(); KeepBackdrop(); };
            card.VerticalAlignment = VerticalAlignment.Bottom;
            // The window is as tall as the tallest view; the transparent part above the card lets clicks through.
            var host = new Grid();
            host.Children.Add(card);
            levelView.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            double levelHeight = levelView.DesiredSize.Height;
            settingsView.Visibility = Visibility.Visible;
            expand = 1; ApplyExpand();
            settingsView.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            double settingsHeight = settingsView.DesiredSize.Height;
            // The room bubble (slider) may be taller than the one with −1 / +1.
            room = true; ApplyRoomContent(); ApplyExpand();
            settingsView.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            settingsHeight = Math.Max(settingsHeight, settingsView.DesiredSize.Height);
            room = false; ApplyRoomContent();
            expand = 0; ApplyExpand();
            settingsView.Visibility = Visibility.Collapsed;
            host.Height = Math.Ceiling(Math.Max(levelHeight, settingsHeight)) + 24;  // a little room to spare above the tallest view
            viewHeight = levelHeight;
            viewport.Height = viewHeight;
            Content = host;
            fade.Tick += delegate { FadeStep(); };
        }

        // Never rounder than half the card height (a full pill).
        // One clip geometry, updated in place (the card resizes every frame while its height animates).
        readonly RectangleGeometry cardClip = new RectangleGeometry();

        void SetCorner()
        {
            var r = Math.Min(Corner, card.ActualHeight / 2);
            rim.CornerRadius = new CornerRadius(r);
            cardClip.Rect = new Rect(0, 0, card.ActualWidth, card.ActualHeight);
            cardClip.RadiusX = cardClip.RadiusY = r;
            if (card.Clip != cardClip) card.Clip = cardClip;
        }

        const double BlurRadius = 36;
        const double GrowRoom = 120;   // the background picture reaches this far above the card, which can grow upwards
        double backdropTop, backdropCardHeight;

        // The card grows and shrinks at its top edge, so the picture behind it moves along with the card's top.
        void KeepBackdrop() { Canvas.SetTop(backdrop, backdropTop + (card.ActualHeight - backdropCardHeight)); }
        readonly Grid card = new Grid();
        readonly Image backdrop = new Image();
        readonly DispatcherTimer fade = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(15) };
        // A clock that never jumps: set back by a time sync in the middle of a fade, the time of day would hold the card half faded.
        readonly System.Diagnostics.Stopwatch fadeClock = new System.Diagnostics.Stopwatch();
        double fadeFrom, fadeTo, fadeMs;

        [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr handle);

        // Screenshot of the area behind the card plus a margin for the blur.
        void CaptureBehind()
        {
            if (!IsVisible || card.ActualWidth < 1) return;
            try
            {
                var source = PresentationSource.FromVisual(this);
                var scale = source != null ? source.CompositionTarget.TransformToDevice.M11 : 1.0;
                var origin = card.PointToScreen(new Point(0, 0));
                int pad = (int)Math.Ceiling(BlurRadius * scale), above = (int)Math.Ceiling(GrowRoom * scale);
                int w = (int)Math.Ceiling(card.ActualWidth * scale) + 2 * pad, h = (int)Math.Ceiling(card.ActualHeight * scale) + 2 * pad + above;
                using (var bmp = new System.Drawing.Bitmap(w, h))
                {
                    using (var g = System.Drawing.Graphics.FromImage(bmp))
                        g.CopyFromScreen((int)origin.X - pad, (int)origin.Y - pad - above, 0, 0, bmp.Size);
                    var hb = bmp.GetHbitmap();
                    try { backdrop.Source = Imaging.CreateBitmapSourceFromHBitmap(hb, IntPtr.Zero, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions()); }
                    finally { DeleteObject(hb); }
                }
                backdrop.Width = w / scale; backdrop.Height = h / scale;
                Canvas.SetLeft(backdrop, -pad / scale);
                backdropTop = -(pad + above) / scale; backdropCardHeight = card.ActualHeight;
                KeepBackdrop();
            }
            catch { }
        }

        void FadeTo(double to, double ms)
        {
            fadeFrom = Opacity; fadeTo = to; fadeMs = ms; fadeClock.Restart();
            fade.Start();
            FadeStep();
        }

        void FadeStep()
        {
            var t = Math.Min(1, fadeClock.Elapsed.TotalMilliseconds / fadeMs);
            var eased = fadeTo > fadeFrom ? 1 - Math.Pow(1 - t, 3) : t * t * t;  // ease out when showing, ease in when hiding
            Opacity = fadeFrom + (fadeTo - fadeFrom) * eased;
            if (t < 1) return;
            fade.Stop();
            if (FadingOut) { Hide(); FadingOut = false; ShowView(false, true); ShowRunning(false); }
        }

        static TextBlock Label(string text, double x, bool centered)
        {
            var t = new TextBlock { Text = text, FontSize = 13, Foreground = new SolidColorBrush(Muted) };
            if (centered) { t.Width = 40; t.TextAlignment = TextAlignment.Center; x -= 20; }
            Canvas.SetLeft(t, x);
            return t;
        }

        // ---- texts, icon and value (all eased, so fast play/pause never jumps or piles up) ---------------------------

        const double IdleAfter = 5, FoldAfter = 6.2;  // seconds of silence until "Keine Wiedergabe" / until the 0 folds
        double clock;                // seconds, 30 steps per second (Observe)
        double lastSound = -100;     // clock when something was last heard
        Status lastPlay = Status.Ok;
        Reading current = new Reading();
        double shownNumber, numberTarget, fold = 1;
        int numberFrame;
        Color dotColor = Muted, valueColor = Text;
        static readonly Point[] CheckMark = { new Point(6.4, 11.4), new Point(9.6, 14.4), new Point(15.6, 7.8) };
        static readonly Point[] BangMark = { new Point(11, 5.8), new Point(11, 9), new Point(11, 12.2) };
        static readonly Point[] DashMark = { new Point(7, 11), new Point(11, 11), new Point(15, 11) };
        readonly Point[] markNow = { new Point(7, 11), new Point(11, 11), new Point(15, 11) };
        double bangNow;
        int numberShown = -1;

        // One frame of the visible card (Animate, Shots).
        public void Observe(Reading r) { Observe(r, 1 / 30.0); }

        // Called every tick, also while the card is hidden, so it knows how long the music has been quiet.
        // dt: seconds since the last call (the app ticks slower while nothing is shown).
        public void Observe(Reading r, double dt)
        {
            if (r == null) return;
            clock += dt;
            current = r;
            if (r.Connected && !double.IsNaN(r.Level)) { lastSound = clock; lastPlay = StatusOf(r); }
        }

        public void Render(Reading r)
        {
            if (r != null) current = r;
            if (room && SettingsShown && expandTarget > 0.5) { UpdateRoomBase(); ShowRoomLevel(); }
        }

        // Screenshot renderer: the state the card would open with (the app does this in ShowAtTray).
        public void Snap(Reading r) { if (r != null) current = r; AnimateTexts(current, true); SyncHeight(true); }

        public static string StatusText(Status s, bool muted)
        {
            return s == Status.Off ? "Nicht verbunden" : s == Status.Idle ? (muted ? "Stumm" : "Keine Wiedergabe")
                 : s == Status.Ok ? "OK" : s == Status.Loud ? "Laut" : "Sehr laut";
        }

        static string RangeOf(Status s)
        {
            return s == Status.Ok ? "20–79 dB" : s == Status.Loud ? "80–89 dB" : s == Status.VeryLoud ? "ab 90 dB" : "";
        }

        public bool? RangeHoverForRender;    // the screenshot renderer has no real mouse

        bool RangeHovered()
        {
            if (RangeHoverForRender.HasValue) return RangeHoverForRender.Value;
            if (!IsVisible || statusRow == null || PresentationSource.FromVisual(statusRow) == null) return false;
            try
            {
                var p = System.Windows.Forms.Cursor.Position;
                var local = statusRow.PointFromScreen(new Point(p.X, p.Y));
                return local.X >= -14 && local.X < statusRow.ActualWidth * 0.62 && local.Y >= -10 && local.Y < statusRow.ActualHeight + 4;
            }
            catch { return false; }
        }

        void AnimateTexts(Reading r, bool instant)
        {
            var s = StatusOf(r);
            bool playing = s == Status.Ok || s == Status.Loud || s == Status.VeryLoud;
            double quiet = clock - lastSound;
            // Music stopped: first the number drops to 0 and the status stays; after a few seconds "Keine Wiedergabe".
            bool pausing = !playing && r.Connected && quiet < IdleAfter;
            var shown = playing ? s : pausing ? lastPlay : s;
            statusText.Set(StatusText(shown, r.Muted), instant);
            rangeText.Set(RangeHovered() && (playing || pausing) ? RangeOf(shown) : "", instant);
            statusText.Step();
            rangeText.Step();

            // The mark inside the circle morphs: check, exclamation mark and dash share three points.
            var target = shown == Status.Ok ? CheckMark : shown == Status.Loud || shown == Status.VeryLoud ? BangMark : DashMark;
            double k = instant ? 1 : 0.2;
            bool moved = statusMark.Data == null;
            for (int i = 0; i < markNow.Length; i++)
            {
                var dx = target[i].X - markNow[i].X;
                var dy = target[i].Y - markNow[i].Y;
                if (dx == 0 && dy == 0) continue;
                // Snaps the last bit, so the mark settles and is no longer rebuilt every frame.
                markNow[i] = Math.Abs(dx) + Math.Abs(dy) < 0.01 ? target[i] : new Point(markNow[i].X + dx * k, markNow[i].Y + dy * k);
                moved = true;
            }
            var bangTarget = target == BangMark ? 1.0 : 0.0;
            bangNow = Math.Abs(bangTarget - bangNow) < 0.002 ? bangTarget : bangNow + (bangTarget - bangNow) * k;
            if (moved)
            {
                var g = new StreamGeometry();
                using (var c = g.Open())
                {
                    c.BeginFigure(markNow[0], false, false);
                    c.PolyLineTo(new[] { markNow[1], markNow[2] }, true, true);
                }
                g.Freeze();
                statusMark.Data = g;
            }
            bangDot.Opacity = Smooth01(bangNow);
            dotColor = Blend(dotColor, ColorOf(shown), instant ? 1 : 0.16);
            dotBrush.Color = dotColor;

            // The number: live 4x per second while playing, counts down to 0 when it stops, then folds into a line.
            if (playing && (instant || numberFrame++ % 8 == 0)) numberTarget = r.Level;
            if (!playing) numberTarget = 0;
            shownNumber = instant || Math.Abs(numberTarget - shownNumber) < 1.5 ? numberTarget : shownNumber + (numberTarget - shownNumber) * 0.18;
            var digits = (int)Math.Max(0, Math.Round(shownNumber));
            if (digits != numberShown) { numberShown = digits; number.Text = digits.ToString(); }
            double foldTarget = !r.Connected || (!playing && quiet >= FoldAfter) ? 1 : 0;
            if (instant) fold = foldTarget;
            else fold += Math.Sign(foldTarget - fold) * Math.Min(Math.Abs(foldTarget - fold), 1 / (0.45 * 30));
            numberFold.ScaleY = Math.Max(0.001, 1 - Smooth01(fold / 0.8));
            number.Opacity = 1 - Smooth01((fold - 0.7) / 0.3);
            foldLine.Opacity = Smooth01((fold - 0.5) / 0.5);
            valueColor = Blend(valueColor, playing && (s == Status.Loud || s == Status.VeryLoud) ? ColorOf(s) : Text, instant ? 1 : 0.2);
            valueBrush.Color = valueColor;
        }

        // "Kopfhörerpegel" writes itself in from left to right, stays a moment, then the "20" fades in instead.
        const double TitleHold = 4.0;
        double introT = 99;
        readonly GradientStop revealA = new GradientStop(Colors.Black, 0), revealB = new GradientStop(Colors.Transparent, 0);
        readonly Brush revealMask;

        public void StartIntro()
        {
            introT = 0;
            titleLabel.OpacityMask = revealMask;
            AnimateIntro(0);
        }

        void AnimateIntro(double dt)
        {
            if (introT > 90) return;
            introT += dt;
            if (running && introT > TitleHold) introT = TitleHold;
            var a = Smooth01((introT - 0.3) / 0.9) * 1.2 - 0.2;
            revealA.Offset = a; revealB.Offset = a + 0.2;
            titleLabel.Opacity = 1 - Smooth01((introT - TitleHold) / 0.4);
            minLabel.Opacity = Smooth01((introT - TitleHold - 0.25) / 0.45);
            if (introT > TitleHold + 1) { introT = 99; titleLabel.OpacityMask = null; titleLabel.Opacity = 0; minLabel.Opacity = 1; }
        }

        static double Smooth01(double t) { t = Math.Max(0, Math.Min(1, t)); return t * t * (3 - 2 * t); }

        // The card's height follows the visible view (switch, calibration unfolding) without jumps.
        public void SyncHeight(bool instant)
        {
            // A full layout pass: measuring only "views" would keep the old size of rows that changed inside it.
            UpdateLayout();
            views.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var want = views.DesiredSize.Height;
            viewHeight = instant || Math.Abs(want - viewHeight) < 0.3 ? want : viewHeight + (want - viewHeight) * 0.32;
            if (viewport.Height != viewHeight) viewport.Height = viewHeight;
        }

        // Segment animation, called ~30x per second. The bar fills segment by segment with the 1-second level (calm,
        // with a little hysteresis so it does not flip between two segments). Only the two front segments live with
        // the beat: their saturation follows the 125 ms level against the average, the outermost strongly, the one
        // behind it gently; everything further left stays fully lit and still.
        int front = -1;            // index of the outermost lit segment, -1 = none
        double beat = 0.5;         // 0 = quieter than average, 1 = on a beat
        readonly double[] on = new double[Segments];  // per segment 0..1, so segments switch on/off softly

        public void Animate(Reading r)
        {
            Observe(r);
            bool instant = !IsVisible || Opacity < 0.05;
            AnimateTexts(r, instant);
            AnimateIntro(1 / 30.0);
            SyncHeight(instant);
            var s = StatusOf(r);
            var playing = s != Status.Off && s != Status.Idle;
            var target = playing ? r.Level : ScaleMin - 10;
            shownLevel += (target - shownLevel) * (target > shownLevel ? 0.25 : 0.10);

            if (!playing && shownLevel < ScaleMin) front = -1;
            else
            {
                front = Math.Max(front, 0);
                while (front < Segments - 1 && shownLevel > ScaleMin + (front + 1) * 5 + 1) front++;
                while (front > 0 && shownLevel < ScaleMin + front * 5 - 1) front--;
            }

            var deviation = playing && !double.IsNaN(r.Fast) ? r.Fast - r.Level : -4;
            var k = Math.Max(0, Math.Min(1, 0.5 + deviation / 8));
            beat += (k - beat) * (k > beat ? 0.9 : 0.45);  // quick, the steps below give the look

            var c = ColorOf(playing ? s : Status.Ok);
            for (int i = 0; i < Segments; i++)
            {
                var want = i <= front ? 1.0 : 0.0;
                on[i] += (want - on[i]) * 0.3;
                // Stepped, not smooth: each of the two segments jumps between a fixed number of brightness levels.
                var intensity = i == front ? 0.30 + 0.70 * Step(beat, FrontLevels) : i == front - 1 ? 0.72 + 0.28 * Step(beat, BackLevels) : 1.0;
                ((SolidColorBrush)segments[i].Fill).Color = Blend(Unlit, Saturate(c, intensity), on[i]);
            }
        }

        // Brightness levels of the two pulsing segments (2 = only dim/full); tuned by the user by eye.
        const int FrontLevels = 4, BackLevels = 5;

        static double Step(double v, int levels)
        {
            var steps = Math.Max(1, levels - 1);
            return Math.Round(v * steps) / steps;
        }

        // intensity 1 = the full colour, lower = less saturated and a little darker.
        static Color Saturate(Color c, double intensity)
        {
            var lum = (byte)Math.Round((0.299 * c.R + 0.587 * c.G + 0.114 * c.B) * 0.6);
            return Blend(Color.FromRgb(lum, lum, lum), c, intensity);
        }

        static Color Blend(Color a, Color b, double t)
        {
            return Color.FromArgb(Mix(a.A, b.A, t), Mix(a.R, b.R, t), Mix(a.G, b.G, t), Mix(a.B, b.B, t));
        }

        static byte Mix(byte x, byte y, double t) { return (byte)Math.Round(x + (y - x) * t); }

        // ---- settings view (right click on the tray icon) ----------------------------------------------------------
        // Left, from the bottom: "Mit Windows starten" with the round status icon as its tick, above it "Kalibrierung".
        // A click on it lets a bubble with a short explanation and the buttons rise above it (the card grows at its top).
        // Right: a big "Beenden", "Neu starten" below.

        public Action Quit, Restart;
        public Func<bool> AutostartOn;
        public Action<bool> SetAutostart;
        public Func<double> GetCalibration;
        public Action<double> SetCalibration;
        public Func<double> ResetCalibration;
        public Action<double> SetCalibrationLive;   // room slider: while dragging
        public Action CommitCalibration;            // room slider: let go (saves)
        public Func<List<string>> ListMicrophones;  // room: active microphones for the picker
        public Func<string> GetRoomDevice;
        public Action<string> SetRoomDevice;
        public Func<Version> CheckUpdate;           // update line: latest release (background thread), null = unknown
        public Action InstallUpdate;                // download, verify and hand over to the quiet setup (background thread)
        public string VersionText = "";
        public const double DefaultCalibration = 106;
        public bool SettingsShown { get; private set; }

        readonly StackPanel levelView = new StackPanel();
        readonly Grid views = new Grid();
        readonly StackPanel settingsView = new StackPanel();
        readonly Ellipse check = new Ellipse();
        readonly Path checkMark = new Path();
        readonly TextBlock calibValue = new TextBlock();
        readonly StackPanel calibOptions = new StackPanel { Orientation = Orientation.Horizontal };
        readonly Border optionsWrap = new Border(), bubble = new Border();
        readonly ScaleTransform bubbleScale = new ScaleTransform();
        Path calibChevron;
        bool calibHover;
        readonly RotateTransform chevronTurn = new RotateTransform();
        readonly Border quit = new Border();
        readonly TextBlock restart = new TextBlock();
        FrameworkElement calibRow, autostartRow;
        readonly DispatcherTimer anim = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(15) };
        double expand, expandTarget;       // 0 = calibration buttons folded away, 1 = unfolded
        double viewMix = 1;                // fade-in of the view that just became visible
        double optionsHeight = 40;     // bubble plus gap, measured once

        static SolidColorBrush Brush(Color c) { return new SolidColorBrush(c); }
        static Color Alpha(Color c, byte a) { return Color.FromArgb(a, c.R, c.G, c.B); }

        FrameworkElement BuildSettings()
        {
            var v = settingsView;
            v.Margin = new Thickness(28, 18, 28, 16);
            v.Width = BarWidth;

            // Tick in the form of the status icon: a ring when off, green with the dark check when on.
            var box = new Grid { Width = 22, Height = 22, VerticalAlignment = VerticalAlignment.Center };
            check.Width = check.Height = 22;
            check.StrokeThickness = 1.6;
            checkMark.Data = Geometry.Parse("M6.4,11.4 L9.6,14.4 L15.6,7.8");
            checkMark.Stroke = Brush(Dark);
            checkMark.StrokeThickness = 2.2;
            checkMark.StrokeStartLineCap = checkMark.StrokeEndLineCap = PenLineCap.Round;
            checkMark.StrokeLineJoin = PenLineJoin.Round;
            box.Children.Add(check);
            box.Children.Add(checkMark);
            var autoText = new TextBlock { Text = "Mit Windows starten", FontSize = 16, Foreground = Brush(Text), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(9, 0, 0, 1) };
            var auto = new StackPanel { Orientation = Orientation.Horizontal, Background = Brushes.Transparent, Cursor = System.Windows.Input.Cursors.Hand, Margin = new Thickness(0, 12, 0, 0) };
            auto.Children.Add(box);
            auto.Children.Add(autoText);
            auto.MouseEnter += delegate { HoverAutostart(true); };
            auto.MouseLeave += delegate { HoverAutostart(false); };
            auto.MouseLeftButtonUp += delegate { if (SetAutostart != null) SetAutostart(!AutostartOn()); RefreshSettings(); };
            autostartRow = auto;

            // "Kalibrierung  106 dB ˄": a click opens the bubble above it, another click closes it.
            var chevron = new Path
            {
                Data = Geometry.Parse("M0,5 L5,0 L10,5"), Stroke = Brush(Muted), StrokeThickness = 1.8, Width = 10, Height = 5,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round,
                VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(9, 2, 0, 0),
                RenderTransform = chevronTurn, RenderTransformOrigin = new Point(0.5, 0.5)
            };
            calibValue.FontSize = 16; calibValue.Foreground = Brush(Muted); calibValue.Margin = new Thickness(8, 0, 0, 0);
            var calib = new StackPanel { Orientation = Orientation.Horizontal, Background = Brushes.Transparent, Margin = new Thickness(1, 0, 0, 0), Cursor = System.Windows.Input.Cursors.Hand };
            calib.Children.Add(new TextBlock { Text = "Kalibrierung", FontSize = 16, Foreground = Brush(Text) });
            calib.Children.Add(calibValue);
            calib.Children.Add(chevron);
            calib.MouseLeftButtonUp += delegate { Unfold(expandTarget < 0.5); };
            calib.MouseEnter += delegate { calibHover = true; RefreshSettings(); };
            calib.MouseLeave += delegate { calibHover = false; RefreshSettings(); };
            calibChevron = chevron;
            calibRow = calib;

            // The bubble sits in a box over the whole width that opens upwards, so it rises out from behind the rows below.
            calibOptions.Background = Brushes.Transparent;
            calibOptions.Margin = new Thickness(0, 10, 0, 0);
            calibOptions.Children.Add(Pill("−1 dB", () => GetCalibration() - 1));
            calibOptions.Children.Add(Pill("+1 dB", () => GetCalibration() + 1));
            var reset = Pill("", () => ResetCalibration != null ? ResetCalibration() : DefaultCalibration);  // Segoe "Refresh"
            ((TextBlock)reset.Child).FontFamily = new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets");
            ((TextBlock)reset.Child).FontSize = 13;
            reset.Width = 30; reset.Padding = new Thickness(0, 1, 0, 0);
            ((TextBlock)reset.Child).HorizontalAlignment = HorizontalAlignment.Center;
            calibOptions.Children.Add(reset);
            var explain = explainText = new TextBlock
            {
                Text = HeadphoneExplain,
                FontSize = 13, Foreground = Brush(Color.FromRgb(0xC8, 0xC8, 0xC8)), TextWrapping = TextWrapping.Wrap, LineHeight = 18
            };
            var inner = new StackPanel();
            inner.Children.Add(explain);
            inner.Children.Add(calibOptions);
            inner.Children.Add(BuildRoomSlider());
            // Room: the microphone list takes the place of the bubble's content (same size), see OpenMicList.
            bubbleMain = inner;
            var stage = new Grid();
            stage.Children.Add(inner);
            stage.Children.Add(BuildMicScroll());
            bubble.Child = stage;
            bubble.Background = Brush(Color.FromArgb(0x1E, 0xFF, 0xFF, 0xFF));
            bubble.BorderBrush = Brush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF));
            bubble.BorderThickness = new Thickness(1);
            bubble.CornerRadius = new CornerRadius(18);
            bubble.Padding = new Thickness(14, 11, 12, 12);
            bubble.VerticalAlignment = VerticalAlignment.Top;
            bubble.RenderTransform = bubbleScale;
            bubble.RenderTransformOrigin = new Point(0.2, 1);
            optionsWrap.ClipToBounds = true;
            optionsWrap.Background = Brushes.Transparent;
            optionsWrap.Child = bubble;
            MeasureBubble();
            var left = new StackPanel { VerticalAlignment = VerticalAlignment.Bottom };
            left.Children.Add(calib);
            left.Children.Add(auto);

            // Big "Beenden" on the right, "Neu starten" as a link under it.
            quit.Width = 112; quit.Height = 50;
            quit.CornerRadius = new CornerRadius(25);
            quit.Cursor = System.Windows.Input.Cursors.Hand;
            quit.Child = new TextBlock { Text = "Beenden", FontSize = 18, FontWeight = FontWeights.SemiBold, Foreground = Brush(Red), HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 0, 2) };
            quit.MouseEnter += delegate { HoverQuit(true); };
            quit.MouseLeave += delegate { HoverQuit(false); };
            quit.MouseLeftButtonUp += delegate { if (Quit != null) Quit(); };
            HoverQuit(false);
            restart.Text = "Neu starten"; restart.FontSize = 14; restart.HorizontalAlignment = HorizontalAlignment.Center;
            restart.Cursor = System.Windows.Input.Cursors.Hand;
            restart.Background = Brushes.Transparent; restart.Padding = new Thickness(6, 0, 6, 0);
            restart.MouseEnter += delegate { HoverRestart(true); };
            restart.MouseLeave += delegate { HoverRestart(false); };
            restart.MouseLeftButtonUp += delegate { if (Restart != null) Restart(); };
            HoverRestart(false);
            quitPart.Children.Add(quit);
            var top = new Grid();
            top.Children.Add(quitPart);
            top.Children.Add(BuildMicPicker());
            // Under it: "Neu starten"; with the calibration open the update line takes its place.
            var bottom = new Grid { Margin = new Thickness(0, 6, 0, 0) };
            bottom.Children.Add(restart);
            bottom.Children.Add(BuildUpdateLine());
            var right = new StackPanel { Margin = new Thickness(12, 0, 0, 0), VerticalAlignment = VerticalAlignment.Bottom };
            right.Children.Add(top);
            right.Children.Add(bottom);

            v.Children.Add(optionsWrap);
            var grid = new Grid();
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(right, 1);
            grid.Children.Add(left);
            grid.Children.Add(right);
            v.Children.Add(grid);

            anim.Tick += delegate { AnimStep(); };
            ApplyExpand();
            return v;
        }

        void MeasureBubble()
        {
            bubble.Measure(new Size(BarWidth, double.PositiveInfinity));
            optionsHeight = Math.Ceiling(bubble.DesiredSize.Height) + 12;
        }

        // ---- room level (local add-on): a slider as wide as the bubble instead of −1 / +1 ----
        // Right = higher, left = lower, ±15 dB around the value it was opened with; the mouse wheel moves 0.5 dB.
        // Above it the live level, so it can be matched to a phone app lying next to the microphone.
        const string HeadphoneExplain = "Der Pegel wird aus dem Ton berechnet, nicht im Ohr gemessen. Zeigt die Karte mehr oder weniger als dein iPhone, gleichst du das hier Schritt für Schritt an.";
        const string RoomExplain = "Halte dein Handy mit einer Dezibel-Mess-App\nan dein Mikrofon.";
        const double SliderSpan = 15, SliderStep = 0.5, ThumbSize = 22;
        TextBlock explainText;
        const double RoomCalibLift = 6;
        readonly StackPanel roomPanel = new StackPanel { Margin = new Thickness(0, 10, 0, 0), Background = Brushes.Transparent };
        readonly TextBlock roomLevel = new TextBlock(), roomOffset = new TextBlock();
        readonly Canvas sliderTrack = new Canvas();
        readonly Rectangle sliderFill = new Rectangle();
        readonly Ellipse sliderThumb = new Ellipse();
        double sliderStart, sliderValue, sliderWidth;
        bool sliderDrag;

        FrameworkElement BuildRoomSlider()
        {
            sliderWidth = BarWidth - 28;
            roomLevel.FontSize = 20; roomLevel.FontWeight = FontWeights.SemiBold; roomLevel.Foreground = Brush(Text);
            roomOffset.FontSize = 13; roomOffset.Foreground = Brush(Muted); roomOffset.VerticalAlignment = VerticalAlignment.Bottom; roomOffset.Margin = new Thickness(0, 0, 0, 3);
            var head = new DockPanel { LastChildFill = false, Margin = new Thickness(0, 0, 0, 6) };
            DockPanel.SetDock(roomOffset, Dock.Right);
            head.Children.Add(roomOffset);
            head.Children.Add(roomLevel);

            var rail = new Rectangle { Width = sliderWidth - ThumbSize, Height = 6, RadiusX = 3, RadiusY = 3, Fill = Brush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF)) };
            sliderFill.Height = 6; sliderFill.RadiusX = sliderFill.RadiusY = 3; sliderFill.Fill = Brush(Green);
            sliderThumb.Width = sliderThumb.Height = ThumbSize; sliderThumb.Fill = Brush(Text);
            sliderThumb.Effect = new DropShadowEffect { BlurRadius = 8, ShadowDepth = 1, Opacity = 0.45 };
            sliderTrack.Width = sliderWidth; sliderTrack.Height = ThumbSize + 14;
            sliderTrack.Background = Brushes.Transparent;
            sliderTrack.Cursor = System.Windows.Input.Cursors.SizeWE;
            double railTop = (sliderTrack.Height - 6) / 2;
            Canvas.SetLeft(rail, ThumbSize / 2); Canvas.SetTop(rail, railTop);
            Canvas.SetTop(sliderFill, railTop);
            Canvas.SetTop(sliderThumb, (sliderTrack.Height - ThumbSize) / 2);
            sliderTrack.Children.Add(rail);
            // Ticks every 5 dB, the middle one (the value it was opened with) a bit taller.
            for (int i = -3; i <= 3; i++)
            {
                var x = ThumbSize / 2 + (i * 5 + SliderSpan) / (2 * SliderSpan) * (sliderWidth - ThumbSize);
                var t = new Rectangle { Width = 1.5, Height = i == 0 ? 10 : 6, Fill = Brush(Color.FromArgb(0x60, 0xFF, 0xFF, 0xFF)) };
                Canvas.SetLeft(t, x - 0.75); Canvas.SetTop(t, sliderTrack.Height - (i == 0 ? 10 : 6));
                sliderTrack.Children.Add(t);
            }
            sliderTrack.Children.Add(sliderFill);
            sliderTrack.Children.Add(sliderThumb);
            sliderTrack.MouseLeftButtonDown += (s, e) => { sliderDrag = true; sliderTrack.CaptureMouse(); SlideTo(e.GetPosition(sliderTrack).X); e.Handled = true; };
            sliderTrack.MouseMove += (s, e) => { if (sliderDrag) SlideTo(e.GetPosition(sliderTrack).X); };
            sliderTrack.MouseLeftButtonUp += (s, e) =>
            {
                sliderDrag = false; sliderTrack.ReleaseMouseCapture();
                if (CommitCalibration != null) CommitCalibration();
                RefreshSettings();
            };
            roomPanel.MouseWheel += (s, e) =>
            {
                SetSlider(sliderValue + (e.Delta > 0 ? SliderStep : -SliderStep));
                if (CommitCalibration != null) CommitCalibration();
                RefreshSettings();
            };
            roomPanel.Children.Add(head);
            roomPanel.Children.Add(sliderTrack);
            roomPanel.Visibility = Visibility.Collapsed;
            return roomPanel;
        }

        void StartSlider()
        {
            sliderStart = sliderValue = GetCalibration != null ? GetCalibration() : Meter.DefaultRoomCalibration;
            ShowSlider();
            ShowRoomLevel();
            ShowMicLabel(null);
        }

        void SlideTo(double x)
        {
            var t = Math.Max(0, Math.Min(1, (x - ThumbSize / 2) / (sliderWidth - ThumbSize)));
            SetSlider(sliderStart - SliderSpan + t * 2 * SliderSpan);
        }

        void SetSlider(double v)
        {
            v = Math.Round(Math.Max(sliderStart - SliderSpan, Math.Min(sliderStart + SliderSpan, v)) / SliderStep) * SliderStep;
            if (v == sliderValue) return;
            sliderValue = v;
            if (SetCalibrationLive != null) SetCalibrationLive(v);
            ShowSlider();
            ShowRoomLevel();
            FlashCalib(v);
        }

        // ---- room: microphone picker in the place of "Beenden" (only while the calibration is open) ----
        readonly StackPanel quitPart = new StackPanel();
        readonly Border micButton = new Border();
        readonly ScrollViewer micScroll = new ScrollViewer();
        FrameworkElement bubbleMain;
        bool micOpen;
        readonly TextBlock micName = new TextBlock();
        readonly StackPanel micRows = new StackPanel();

        FrameworkElement BuildMicPicker()
        {
            // A bit wider than "Beenden" (to the left), on a canvas so it does not widen the column.
            micButton.Height = 50; micButton.Width = 140;
            micButton.CornerRadius = new CornerRadius(25);
            micButton.Padding = new Thickness(14, 0, 11, 0);
            micButton.Background = Brush(Color.FromArgb(0x1E, 0xFF, 0xFF, 0xFF));
            micButton.BorderBrush = Brush(Color.FromArgb(0x26, 0xFF, 0xFF, 0xFF));
            micButton.BorderThickness = new Thickness(1);
            micButton.Cursor = System.Windows.Input.Cursors.Hand;
            var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(new TextBlock { Text = "Mikrofon", FontSize = 11.5, Foreground = Brush(Muted) });
            micName.FontSize = 14; micName.FontWeight = FontWeights.SemiBold; micName.Foreground = Brush(Text);
            micName.TextTrimming = TextTrimming.CharacterEllipsis;
            texts.Children.Add(micName);
            var chevron = new Path
            {
                Data = Geometry.Parse("M0,0 L4.5,4.5 L9,0"), Stroke = Brush(Muted), StrokeThickness = 1.7, Width = 9, Height = 5,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round,
                VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(5, 12, 0, 0)
            };
            var dock = new DockPanel();
            DockPanel.SetDock(chevron, Dock.Right);
            dock.Children.Add(chevron);
            dock.Children.Add(texts);
            micButton.Child = dock;
            micButton.MouseEnter += delegate { micButton.Background = Brush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF)); };
            micButton.MouseLeave += delegate { micButton.Background = Brush(Color.FromArgb(0x1E, 0xFF, 0xFF, 0xFF)); };
            micButton.MouseLeftButtonUp += delegate { if (micOpen) CloseMicList(); else OpenMicList(); };
            micButton.Opacity = 0; micButton.IsHitTestVisible = false;

            var host = new Canvas { Width = 112, Height = 50, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top };
            Canvas.SetRight(micButton, 0); Canvas.SetTop(micButton, 0);
            host.Children.Add(micButton);
            var g = new Grid { HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top };
            g.Children.Add(host);
            return g;
        }

        // Scrolling list inside the bubble; rows fade out softly at the top and bottom edge.
        FrameworkElement BuildMicScroll()
        {
            micScroll.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
            micScroll.HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled;
            micScroll.CanContentScroll = false;
            micScroll.Content = micRows;
            micRows.Margin = new Thickness(0, 14, 0, 14);
            micScroll.Margin = new Thickness(0, -11, 0, -12);  // up to the bubble edge, over its padding
            var mask = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
            mask.GradientStops.Add(new GradientStop(Colors.Transparent, 0));
            mask.GradientStops.Add(new GradientStop(Colors.Black, 0.09));
            mask.GradientStops.Add(new GradientStop(Colors.Black, 0.91));
            mask.GradientStops.Add(new GradientStop(Colors.Transparent, 1));
            micScroll.OpacityMask = mask;
            micScroll.Visibility = Visibility.Collapsed;
            micScroll.Opacity = 0;
            return micScroll;
        }

        void FadeTo(UIElement e, double to)
        {
            e.BeginAnimation(OpacityProperty, new DoubleAnimation(to, TimeSpan.FromMilliseconds(200)) { EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut } });
        }

        void CloseMicList()
        {
            if (!micOpen) return;
            micOpen = false;
            bubbleMain.IsHitTestVisible = true;
            micScroll.IsHitTestVisible = false;
            FadeTo(bubbleMain, 1);
            var a = new DoubleAnimation(0, TimeSpan.FromMilliseconds(160));
            a.Completed += delegate { if (!micOpen) micScroll.Visibility = Visibility.Collapsed; };
            micScroll.BeginAnimation(OpacityProperty, a);
        }

        // "Mikrofon (Wave 3 Mic)" → "Wave 3 Mic", "Wave 3 Mic (Elgato Wave:3)" → "Wave 3 Mic".
        static string ShortMic(string name)
        {
            int open = name.IndexOf(" (");
            if (open < 0 || !name.EndsWith(")")) return name;
            string outer = name.Substring(0, open), inner = name.Substring(open + 2, name.Length - open - 3);
            return GenericMicNames.Any(w => w.Equals(outer, StringComparison.OrdinalIgnoreCase)) ? inner : outer;
        }

        static readonly string[] GenericMicNames = { "Mikrofon", "Microphone", "Mikrofonarray", "Microphone Array", "Headset", "Line", "Line In", "Eingang", "Input" };

        static bool IsMic(string name, string setting)
        {
            return setting != null && name.IndexOf(setting, StringComparison.OrdinalIgnoreCase) >= 0;
        }

        void ShowMicLabel(List<string> mics)
        {
            var setting = GetRoomDevice != null ? GetRoomDevice() : null;
            var match = mics == null ? null : mics.FirstOrDefault(n => IsMic(n, setting));
            micName.Text = ShortMic(match ?? setting ?? "–");
        }

        internal void OpenMicList(bool instant = false)
        {
            var mics = ListMicrophones != null ? ListMicrophones() : new List<string>();
            var setting = GetRoomDevice != null ? GetRoomDevice() : null;
            ShowMicLabel(mics);
            micRows.Children.Clear();
            if (mics.Count == 0) micRows.Children.Add(new TextBlock { Text = "Kein Mikrofon gefunden", FontSize = 14, Foreground = Brush(Muted), Margin = new Thickness(10, 8, 10, 8) });
            foreach (var name in mics)
            {
                var n = name;
                bool on = IsMic(n, setting);
                var row = new Border { CornerRadius = new CornerRadius(10), Padding = new Thickness(8, 6, 8, 6), Margin = new Thickness(-8, 0, -6, 0), Background = Brushes.Transparent, Cursor = System.Windows.Input.Cursors.Hand };
                var line = new DockPanel();
                var tick = new Path
                {
                    Data = Geometry.Parse("M0,5 L4,9 L12,0"), Stroke = Brush(Green), StrokeThickness = 2, Width = 12, Height = 9,
                    StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round,
                    VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(10, 0, 0, 0), Visibility = on ? Visibility.Visible : Visibility.Hidden
                };
                DockPanel.SetDock(tick, Dock.Right);
                line.Children.Add(tick);
                var texts = new StackPanel();
                texts.Children.Add(new TextBlock { Text = ShortMic(n), FontSize = 14.5, Foreground = Brush(on ? Green : Text), TextTrimming = TextTrimming.CharacterEllipsis });
                if (ShortMic(n) != n) texts.Children.Add(new TextBlock { Text = n, FontSize = 11.5, Foreground = Brush(Muted), TextTrimming = TextTrimming.CharacterEllipsis });
                line.Children.Add(texts);
                row.Child = line;
                row.MouseEnter += delegate { row.Background = Brush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)); };
                row.MouseLeave += delegate { row.Background = Brushes.Transparent; };
                row.MouseLeftButtonUp += (s, e) =>
                {
                    e.Handled = true;
                    if (!on && SetRoomDevice != null) SetRoomDevice(n);
                    CloseMicList();
                    micName.Text = ShortMic(n);
                };
                micRows.Children.Add(row);
            }
            // Exactly as high as the content it replaces, so the bubble keeps its size.
            micScroll.Height = Math.Max(60, bubbleMain.ActualHeight) + 23;
            micScroll.ScrollToTop();
            micScroll.Visibility = Visibility.Visible;
            micScroll.IsHitTestVisible = true;
            bubbleMain.IsHitTestVisible = false;
            micOpen = true;
            if (instant) { bubbleMain.Opacity = 0; micScroll.Opacity = 1; return; }
            FadeTo(bubbleMain, 0);
            FadeTo(micScroll, 1);
        }

        // Room: half steps are visible ("102,5 dB"); with AirPods whole dB as before.
        string CalibText(double v) { return v.ToString(room ? "0.0" : "0") + " dB"; }

        // The new calibration shows up in the row below at once and glows green briefly, then fades back to grey.
        void FlashCalib(double v)
        {
            calibValue.Text = CalibText(v);
            var brush = new SolidColorBrush(Green);
            calibValue.Foreground = brush;
            brush.BeginAnimation(SolidColorBrush.ColorProperty,
                new ColorAnimation(Green, Muted, TimeSpan.FromMilliseconds(900)) { BeginTime = TimeSpan.FromMilliseconds(250), EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseIn } });
        }

        void ShowSlider()
        {
            var x = ThumbSize / 2 + (sliderValue - sliderStart + SliderSpan) / (2 * SliderSpan) * (sliderWidth - ThumbSize);
            Canvas.SetLeft(sliderThumb, x - ThumbSize / 2);
            var mid = ThumbSize / 2 + (sliderWidth - ThumbSize) / 2;
            Canvas.SetLeft(sliderFill, Math.Min(mid, x)); sliderFill.Width = Math.Abs(x - mid);
            var d = sliderValue - sliderStart;
            roomOffset.Text = "Abgleich " + (d > 0 ? "+" : d < 0 ? "−" : "±") + Math.Abs(d).ToString("0.0") + " dB";
        }

        // Microphone level without calibration (dBFS), averaged over about 1 s so the number holds still
        // while calibrating. Shown as roomBase + slider value: the number follows the slider at once, 1:1.
        double roomPower = double.NaN;

        void UpdateRoomBase()
        {
            var r = current;
            if (r == null || r.Muted || double.IsInfinity(r.Raw) || double.IsNaN(r.Raw)) return;
            var p = Math.Pow(10, (r.Raw - r.RawCalibration) / 10);
            roomPower = double.IsNaN(roomPower) ? p : roomPower * 0.7 + p * 0.3;  // ~4 updates per second: about 1 s
        }

        void ShowRoomLevel()
        {
            // Never just a dash while calibrating: muted mic is named, a gap in the music keeps the last value.
            string t;
            if (current != null && current.Muted) t = "Mikro stumm";
            else if (!double.IsNaN(roomPower)) t = "Live " + Math.Round(10 * Math.Log10(roomPower) + sliderValue).ToString("0") + " dB";
            else t = "Kein Ton am Mikro";
            if (roomLevel.Text != t) roomLevel.Text = t;
        }

        // Which content the bubble has: −1 / +1 (AirPods) or the slider (room).
        void ApplyRoomContent()
        {
            explainText.Text = room ? RoomExplain : HeadphoneExplain;
            calibOptions.Visibility = room ? Visibility.Collapsed : Visibility.Visible;
            roomPanel.Visibility = room ? Visibility.Visible : Visibility.Collapsed;
            // Room: "Kalibrierung" moves up to the height of "Beenden" (with AirPods it stays above "Mit Windows starten").
            calibRow.Margin = new Thickness(1, 0, 0, room ? RoomCalibLift : 0);
            MeasureBubble();
        }

        Border Pill(string text, Func<double> value)
        {
            var b = new Border
            {
                Height = 30, CornerRadius = new CornerRadius(15), Padding = new Thickness(12, 0, 12, 1), Margin = new Thickness(0, 0, 7, 0),
                Background = Brush(Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF)), Cursor = System.Windows.Input.Cursors.Hand,
                Child = new TextBlock { Text = text, FontSize = 14, Foreground = Brush(Text), VerticalAlignment = VerticalAlignment.Center }
            };
            b.MouseEnter += delegate { HoverPill(b, true); };
            b.MouseLeave += delegate { HoverPill(b, false); };
            b.MouseLeftButtonUp += delegate { if (SetCalibration != null) SetCalibration(value()); RefreshSettings(); };
            return b;
        }

        // Hover looks, public so the screenshot renderer can show them too.
        public void HoverPill(int index, bool on) { HoverPill((Border)calibOptions.Children[index], on); }
        static void HoverPill(Border b, bool on) { b.Background = Brush(Color.FromArgb(on ? (byte)0x48 : (byte)0x24, 0xFF, 0xFF, 0xFF)); }
        public void HoverQuit(bool on) { quit.Background = Brush(Alpha(Red, on ? (byte)0x5C : (byte)0x2E)); }
        public void HoverRestart(bool on)
        {
            restart.Foreground = Brush(on ? Text : Muted);
            restart.TextDecorations = on ? TextDecorations.Underline : null;
        }
        // ---- Update line: "Updates suchen" -> "Suche Updates …" -> green version, or "Update X" to install ----
        public enum UpdateState { Idle, Checking, Current, Available, Installing, CheckFailed, InstallFailed }
        UpdateState updateState = UpdateState.Idle;
        Version updateVersion;
        DateTime updateChecked = DateTime.MinValue;
        readonly Canvas updatePart = new Canvas { Width = 112, Height = 19 };
        readonly TextBlock updateText = new TextBlock();
        bool updateHover;
        static readonly Color Blue = Color.FromRgb(0x0A, 0x84, 0xFF);

        FrameworkElement BuildUpdateLine()
        {
            // The canvas keeps the column as narrow as "Beenden"; the text may stick out a bit on both sides.
            updateText.FontSize = 14; updateText.Width = 170; updateText.TextAlignment = TextAlignment.Center;
            updateText.Background = Brushes.Transparent;
            Canvas.SetLeft(updateText, (112 - 170) / 2.0);
            updatePart.Children.Add(updateText);
            updateText.MouseEnter += delegate { updateHover = true; ShowUpdate(); };
            updateText.MouseLeave += delegate { updateHover = false; ShowUpdate(); };
            updateText.MouseLeftButtonUp += delegate { ClickUpdate(); };
            updatePart.Opacity = 0; updatePart.IsHitTestVisible = false;
            ShowUpdate();
            return updatePart;
        }

        bool UpdateClickable { get { return updateState != UpdateState.Checking && updateState != UpdateState.Installing; } }

        void ShowUpdate()
        {
            string t; Color c = Muted;
            switch (updateState)
            {
                case UpdateState.Checking: t = "Suche Updates …"; break;
                case UpdateState.Current: t = "Version " + VersionText; c = Green; break;
                case UpdateState.Available: t = "Update " + SetupPaths.Format(updateVersion); c = Blue; break;
                case UpdateState.Installing: t = "Lade Update …"; break;
                case UpdateState.CheckFailed: t = "Erneut suchen"; break;
                case UpdateState.InstallFailed: t = "Update fehlgeschlagen"; c = Red; break;
                default: t = "Updates suchen"; break;
            }
            var hover = updateHover && UpdateClickable;
            updateText.Text = t;
            updateText.Foreground = Brush(hover && c == Muted ? Text : c);
            updateText.TextDecorations = hover ? TextDecorations.Underline : null;
            updateText.Cursor = UpdateClickable ? System.Windows.Input.Cursors.Hand : null;
        }

        // For the screenshot renderer.
        public void SetUpdateState(UpdateState state, Version v = null) { updateState = state; updateVersion = v; ShowUpdate(); }

        void AutoCheckUpdate()
        {
            if (updateState == UpdateState.Idle || updateState == UpdateState.CheckFailed
                || ((updateState == UpdateState.Current || updateState == UpdateState.Available) && DateTime.Now - updateChecked > TimeSpan.FromMinutes(10)))
                StartUpdateCheck();
        }

        void ClickUpdate()
        {
            if (!UpdateClickable) return;
            if (updateState == UpdateState.Available || updateState == UpdateState.InstallFailed) StartUpdateInstall();
            else StartUpdateCheck();
        }

        void StartUpdateCheck()
        {
            if (CheckUpdate == null) return;
            var check = CheckUpdate;
            SetUpdateState(UpdateState.Checking);
            new System.Threading.Thread(() =>
            {
                Version latest = null; bool ok = true;
                try { latest = check(); } catch { ok = false; }
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    updateChecked = DateTime.Now;
                    if (!ok || latest == null) SetUpdateState(UpdateState.CheckFailed);
                    else if (latest > SetupPaths.Version) SetUpdateState(UpdateState.Available, latest);
                    else SetUpdateState(UpdateState.Current);
                }));
            }) { IsBackground = true }.Start();
        }

        void StartUpdateInstall()
        {
            if (InstallUpdate == null) return;
            var install = InstallUpdate;
            var v = updateVersion;
            SetUpdateState(UpdateState.Installing, v);
            new System.Threading.Thread(() =>
            {
                bool ok = true;
                try { install(); } catch { ok = false; }
                // On success the setup stops this app shortly; until then the line keeps saying "Lade Update …".
                // Still here after 90 s: the setup did not get that far, so the line offers the update again.
                if (ok) System.Threading.Thread.Sleep(90000);
                Dispatcher.BeginInvoke(new Action(() => { if (updateState == UpdateState.Installing) SetUpdateState(UpdateState.InstallFailed, v); }));
            }) { IsBackground = true }.Start();
        }

        bool autostartHover;
        void HoverAutostart(bool on) { autostartHover = on; RefreshSettings(); }

        public void RefreshSettings()
        {
            var auto = AutostartOn != null && AutostartOn();
            check.Fill = auto ? Brush(Green) : Brushes.Transparent;
            check.Stroke = auto ? null : Brush(Color.FromArgb(autostartHover ? (byte)0xB0 : (byte)0x70, 0xFF, 0xFF, 0xFF));
            check.Width = check.Height = auto ? 22 : 20.4;
            checkMark.Visibility = auto ? Visibility.Visible : Visibility.Hidden;
            calibValue.Text = GetCalibration != null ? CalibText(GetCalibration()) : "";
            if (calibChevron != null) calibChevron.Stroke = Brush(calibHover || expandTarget > 0.5 ? Text : Muted);
        }

        public void Unfold(bool open, bool instant = false)
        {
            if (open && expandTarget < 0.5) AutoCheckUpdate();
            if (open && room && expandTarget < 0.5) StartSlider();
            expandTarget = open ? 1 : 0;
            RefreshSettings();
            if (instant) { expand = expandTarget; ApplyExpand(); SyncHeight(true); }
            else anim.Start();
        }

        void AnimStep()
        {
            // Fixed pace with an eased curve: opening takes ~380 ms, closing ~300 ms; a click midway just turns around.
            var rate = 0.015 / (expandTarget > expand ? 0.38 : 0.3);
            expand += Math.Sign(expandTarget - expand) * Math.Min(Math.Abs(expandTarget - expand), rate);
            viewMix = Math.Min(1, viewMix + 0.12);
            ApplyExpand();
            if (SettingsShown && viewMix >= 1) SyncHeight(true);   // the card follows the bubble exactly
            if (expand == expandTarget && viewMix >= 1) anim.Stop();
        }

        void ApplyExpand()
        {
            var e = Smooth01(expand);
            optionsWrap.Height = optionsHeight * e;
            bubble.Opacity = Smooth01((expand - 0.15) / 0.75);
            bubbleScale.ScaleX = bubbleScale.ScaleY = 0.94 + 0.06 * e;
            chevronTurn.Angle = 180 * e;
            bubble.IsHitTestVisible = expand > 0.5;
            // Room: while the calibration is open, the microphone picker takes the place of "Beenden".
            var m = room ? Smooth01((expand - 0.2) / 0.6) : 0;
            quitPart.Opacity = 1 - m;
            quitPart.IsHitTestVisible = m < 0.5;
            micButton.Opacity = m;
            micButton.IsHitTestVisible = m >= 0.5;
            if (m < 0.5 && micOpen) CloseMicList();
            // With the calibration open, "Neu starten" makes room for the update line.
            var u = Smooth01((expand - 0.2) / 0.6);
            restart.Opacity = 1 - u;
            restart.IsHitTestVisible = u < 0.5;
            updatePart.Opacity = u;
            updatePart.IsHitTestVisible = u >= 0.5;
            var eased = 1 - Math.Pow(1 - viewMix, 3);
            (SettingsShown ? (UIElement)settingsView : levelView).Opacity = eased;
        }

        // Switches between the level and the settings; the new view fades in quickly.
        public void ShowView(bool settings, bool instant = false)
        {
            if (settings == SettingsShown && !instant) return;
            SettingsShown = settings;
            IsHitTestVisible = settings;
            if (settings) RefreshSettings();
            Unfold(false, true);
            HoverQuit(false); HoverRestart(false);
            settingsView.Visibility = settings ? Visibility.Visible : Visibility.Collapsed;
            levelView.Visibility = settings ? Visibility.Collapsed : Visibility.Visible;
            if (instant) SyncHeight(true);
            viewMix = instant ? 1 : 0;
            ApplyExpand();
            if (!instant) anim.Start();
        }

        [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr hWnd, int index);
        [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr hWnd, int index, int value);

        // Clicks on the card never take the focus away from the window you are working in.
        void NoActivate()
        {
            var h = new WindowInteropHelper(this).Handle;
            SetWindowLong(h, -20, GetWindowLong(h, -20) | 0x08000000 | 0x80);  // WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
        }

        // Is the mouse on the card (screen pixels)?
        public bool CursorOnCard()
        {
            if (!IsVisible) return false;
            if (PresentationSource.FromVisual(card) == null) return false;
            var a = card.PointToScreen(new Point(0, 0));
            var b = card.PointToScreen(new Point(card.ActualWidth, card.ActualHeight));
            var p = System.Windows.Forms.Cursor.Position;
            return p.X >= a.X && p.X < b.X && p.Y >= a.Y && p.Y < b.Y;
        }

        // ---- screenshot renderer (Shots.cs) ----

        public FrameworkElement Card { get { return card; } }

        public void SetMixForRender(double mix, double unfold)
        {
            viewMix = mix; expand = unfold; ApplyExpand();
            SyncHeight(true);
        }

        // Background picture from a given image (scene pixels) instead of the screen.
        public void UseBackdrop(BitmapSource picture, double xDip, double yDip, double pxPerDip)
        {
            int pad = (int)Math.Ceiling(BlurRadius * pxPerDip);
            int x0 = Math.Max(0, (int)(xDip * pxPerDip) - pad), y0 = Math.Max(0, (int)((yDip - GrowRoom) * pxPerDip) - pad);
            int x1 = Math.Min(picture.PixelWidth, (int)Math.Ceiling((xDip + card.ActualWidth) * pxPerDip) + pad);
            int y1 = Math.Min(picture.PixelHeight, (int)Math.Ceiling((yDip + card.ActualHeight) * pxPerDip) + pad);
            backdrop.Source = new CroppedBitmap(picture, new Int32Rect(x0, y0, x1 - x0, y1 - y0));
            backdrop.Width = (x1 - x0) / pxPerDip; backdrop.Height = (y1 - y0) / pxPerDip;
            Canvas.SetLeft(backdrop, x0 / pxPerDip - xDip);
            backdropTop = y0 / pxPerDip - yDip; backdropCardHeight = card.ActualHeight;
            KeepBackdrop();
        }

        // Position of an element of the settings view on the card (for the mouse pointer in the GIFs).
        public Point Where(string name)
        {
            FrameworkElement e = name == "auto" ? autostartRow : name == "calib" ? calibRow : name == "quit" ? quit
                               : name == "restart" ? (FrameworkElement)restart : (FrameworkElement)calibOptions.Children[int.Parse(name)];
            var p = e.TranslatePoint(new Point(0, 0), card);
            return new Point(p.X + e.ActualWidth / 2, p.Y + e.ActualHeight / 2);
        }

        // trayLeft/Right/Top: tray icon rectangle in device pixels.
        public void ShowAtTray(double trayLeft, double trayRight, double trayTop)
        {
            FadingOut = false;
            var fresh = !IsVisible || Opacity < 0.05;
            if (!IsVisible)
            {
                Opacity = 0;
                // Opens in the current state, without transitions; they only play while the card is visible.
                AnimateTexts(current, true);
                SyncHeight(true);
                base.Show();
                UpdateLayout();
            }
            var source = PresentationSource.FromVisual(this);
            var scale = source != null ? source.CompositionTarget.TransformFromDevice.M11 : 1.0;
            var area = SystemParameters.WorkArea;
            var center = (trayLeft + trayRight) / 2 * scale;
            Left = Math.Max(area.Left + 8, Math.Min(area.Right - ActualWidth - 8, center - ActualWidth / 2));
            // Normally 12 px above the taskbar; icons in the overflow menu get the card above the icon itself.
            Top = Math.Min(area.Bottom, trayTop * scale) - ActualHeight - 12;
            UpdateLayout();
            // The background picture is taken while the card is still invisible: Windows screen copies include layered
            // windows, so a live refresh would blur the card into itself.
            if (fresh) { CaptureBehind(); StartIntro(); }
            FadeTo(1, 420);
        }

        // Fades out slowly (never abruptly).
        public void FadeOut()
        {
            if (!IsVisible || FadingOut) return;
            FadingOut = true;
            Pinned = false;
            FadeTo(0, 450);
        }
    }

    // A text that changes by fading out and in again. Asked for a new text while it fades, it only changes its goal:
    // nothing piles up, nothing is cut off, and it always settles on the latest text.
    class SmoothText
    {
        readonly TextBlock block;
        string target = "";
        double level = 1;    // 0..1, eased into the opacity
        public SmoothText(TextBlock b) { block = b; block.Text = ""; }

        public void Set(string text, bool instant)
        {
            target = text ?? "";
            if (instant) { block.Text = target; level = 1; block.Opacity = 1; }
        }

        // One frame (30 per second): ~200 ms out, ~260 ms in.
        public void Step()
        {
            if (block.Text != target)
            {
                level = Math.Max(0, level - 1 / (0.2 * 30));
                if (level <= 0) block.Text = target;
            }
            else level = Math.Min(1, level + 1 / (0.26 * 30));
            double t = level;
            block.Opacity = t * t * (3 - 2 * t);
        }
    }
}
