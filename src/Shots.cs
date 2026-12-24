using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Drawing = System.Drawing;

namespace Kopfhoererpegel
{
    // Pictures for the README: the card on a tidy desktop (own wallpaper, a plain taskbar with the tray icon) and the
    // frames of two GIFs with a mouse pointer (hover → live level, right click → settings). tools\gifs.py makes the GIFs.
    // Also the app icon (ear with the green check and the three dots on a dark tile).
    static class Shots
    {
        const double W = 1100, H = 620, Bar = 44;    // scene in DIPs
        const double S = 1800 / W;                    // pixels per DIP (1800 x 1014 pictures, the GIFs are scaled to half)
        const int Fps = 20;
        static readonly FontFamily Ui = new FontFamily("Segoe UI Variable Text, Segoe UI");
        static readonly FontFamily Glyphs = new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets");

        // ---- app icon ----

        public static void SaveIcon(string file)
        {
            var sizes = new[] { 16, 20, 24, 32, 40, 48, 64, 128, 256 };
            var pngs = sizes.Select(size =>
            {
                using (var bmp = AppIcon(size))
                using (var ms = new MemoryStream()) { bmp.Save(ms, Drawing.Imaging.ImageFormat.Png); return ms.ToArray(); }
            }).ToArray();
            using (var w = new BinaryWriter(File.Create(file)))
            {
                w.Write((short)0); w.Write((short)1); w.Write((short)sizes.Length);
                int offset = 6 + 16 * sizes.Length;
                for (int i = 0; i < sizes.Length; i++)
                {
                    w.Write((byte)(sizes[i] >= 256 ? 0 : sizes[i])); w.Write((byte)(sizes[i] >= 256 ? 0 : sizes[i]));
                    w.Write((byte)0); w.Write((byte)0); w.Write((short)1); w.Write((short)32);
                    w.Write(pngs[i].Length); w.Write(offset);
                    offset += pngs[i].Length;
                }
                foreach (var p in pngs) w.Write(p);
            }
            // Preview next to it
            using (var bmp = AppIcon(256)) bmp.Save(Path.ChangeExtension(file, ".png"), Drawing.Imaging.ImageFormat.Png);
        }

        // Dark rounded tile with the tray symbol (white ear, green check, green dots): readable on light and dark backgrounds.
        public static Drawing.Bitmap AppIcon(int size)
        {
            var bmp = new Drawing.Bitmap(size, size);
            using (var g = Drawing.Graphics.FromImage(bmp))
            {
                g.SmoothingMode = Drawing.Drawing2D.SmoothingMode.AntiAlias;
                g.InterpolationMode = Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
                float m = size <= 20 ? 0 : size * 0.03f, r = size * 0.22f, d = size - 2 * m;
                using (var path = new Drawing.Drawing2D.GraphicsPath())
                {
                    path.AddArc(m, m, 2 * r, 2 * r, 180, 90);
                    path.AddArc(m + d - 2 * r, m, 2 * r, 2 * r, 270, 90);
                    path.AddArc(m + d - 2 * r, m + d - 2 * r, 2 * r, 2 * r, 0, 90);
                    path.AddArc(m, m + d - 2 * r, 2 * r, 2 * r, 90, 90);
                    path.CloseFigure();
                    using (var fill = new Drawing.Drawing2D.LinearGradientBrush(new Drawing.RectangleF(0, 0, size, size),
                        Drawing.Color.FromArgb(0x3A, 0x3A, 0x3E), Drawing.Color.FromArgb(0x16, 0x16, 0x18), 90f))
                        g.FillPath(fill, path);
                    if (size >= 32)
                        using (var rim = new Drawing.Pen(Drawing.Color.FromArgb(0x40, 0xFF, 0xFF, 0xFF), Math.Max(1f, size / 128f))) g.DrawPath(rim, path);
                }
                var inner = (int)Math.Round(size * (size <= 20 ? 0.9 : 0.76));
                using (var sym = Program.RenderTray(inner * 2, Status.Ok, new[] { 1.0, 1.0, 0.35 }, false))
                    g.DrawImage(sym, (size - inner) / 2f, (size - inner) / 2f + size * 0.01f, inner, inner);
            }
            return bmp;
        }

        // ---- scene ----

        static BitmapSource wallpaper;
        static ImageSource trayIcon;

        // --render-raum <file>: the whole card window with the room calibration bubble open (checks that nothing is cut off).
        public static void RenderRoom(string file)
        {
            var popup = new Popup { Left = -30000, Top = -30000, ShowActivated = false };
            popup.AutostartOn = () => true;
            popup.GetCalibration = () => 100;
            popup.GetRoomDevice = () => "USB-Mikrofon";
            popup.ListMicrophones = () => new System.Collections.Generic.List<string> { "Mikrofon (USB-Mikrofon)", "Mikrofon (Realtek Audio)", "Headset-Mikrofon (Kamera)", "Line In (Realtek Audio)" };
            popup.Show();
            popup.SetRoom(true);
            popup.Render(new Reading { Connected = true, Room = true, Level = 72 });
            popup.ShowView(true, true);
            popup.Unfold(true, true);
            popup.Render(new Reading { Connected = true, Room = true, Level = 72 });
            popup.UpdateLayout();
            SaveRoom(popup, file);
            popup.VersionText = "26.12.05.4";
            popup.SetUpdateState(Popup.UpdateState.Current);
            popup.UpdateLayout();
            SaveRoom(popup, file.Replace(".png", "-version.png"));
            popup.SetUpdateState(Popup.UpdateState.Available, new Version(26, 12, 5, 5));
            popup.UpdateLayout();
            SaveRoom(popup, file.Replace(".png", "-update.png"));
            popup.SetUpdateState(Popup.UpdateState.Idle);
            popup.OpenMicList(true);
            popup.UpdateLayout();
            SaveRoom(popup, file.Replace(".png", "-liste.png"));
            popup.Close();
        }

        static void SaveRoom(Popup popup, string file)
        {
            var root = (FrameworkElement)popup.Content;
            var rtb = new RenderTargetBitmap((int)Math.Ceiling(root.ActualWidth * S), (int)Math.Ceiling(root.ActualHeight * S), 96 * S, 96 * S, PixelFormats.Pbgra32);
            var dv = new DrawingVisual();
            using (var dc = dv.RenderOpen())
            {
                dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0x50, 0x60, 0x70)), null, new Rect(0, 0, root.ActualWidth, root.ActualHeight));
                dc.DrawRectangle(new VisualBrush(root), null, new Rect(0, 0, root.ActualWidth, root.ActualHeight));
            }
            rtb.Render(dv);
            Save(rtb, file);
        }

        public static void Render(string dir, string wallpaperFile, string recordFile)
        {
            // Optional picture for the record label of the music player (not in the repo); without it a sunset label.
            if (recordFile != null && File.Exists(recordFile))
            {
                var pic = new BitmapImage(new Uri(Path.GetFullPath(recordFile)));
                int side = Math.Min(pic.PixelWidth, pic.PixelHeight) * 63 / 100;
                int x = Math.Max(0, Math.Min(pic.PixelWidth - side, pic.PixelWidth * 49 / 100 - side / 2));
                int y = Math.Max(0, Math.Min(pic.PixelHeight - side, pic.PixelHeight * 48 / 100 - side / 2));
                recordPicture = new CroppedBitmap(pic, new Int32Rect(x, y, side, side));
                recordPicture.Freeze();
            }
            Directory.CreateDirectory(dir);
            wallpaper = new BitmapImage(new Uri(Path.GetFullPath(wallpaperFile)));
            using (var ic = Program.RenderTray((int)Math.Round(22 * S), Status.Ok, new[] { 0.8, 1.0, 0.0 }, false)) trayIcon = ToSource(ic);

            var popup = new Popup { Left = -30000, Top = -30000, ShowActivated = false };
            double calibration = 106;
            popup.AutostartOn = () => true;
            popup.GetCalibration = () => calibration;
            popup.RangeHoverForRender = false;
            popup.Show();
            popup.ShowView(false, true);
            popup.UpdateLayout();
            double cw = popup.Card.ActualWidth, ch = popup.Card.ActualHeight;
            var icon = IconCenter();
            var cardPos = new Point(Math.Min(W - 8 - cw, icon.X - cw / 2), H - Bar - 12 - ch);
            var background = Scene(null);
            popup.UseBackdrop(background, cardPos.X, cardPos.Y, S);

            Func<double, Reading> reading = t => new Reading
            {
                Connected = true, Level = t,
                Fast = t - 3 + 9 * Math.Pow(Math.Max(0, Math.Sin(t * 7.3)), 6), History = new double[0]
            };
            Action<Reading, int> settle = (r, n) => { popup.Render(r); for (int i = 0; i < n; i++) popup.Animate(r); };
            // The card animates 30 steps per second; at 20 frames per second that is 2, 1, 2, 1 … steps per frame.
            Action<Reading, int> step = (r, f) => { popup.Render(r); popup.Animate(r); if (f % 2 == 0) popup.Animate(r); };

            // Still pictures
            popup.StartIntro();
            settle(reading(68), 60);
            Save(Compose(background, popup, cardPos, 1, 0, null, 0, null), Path.Combine(dir, "titelbild.png"));
            popup.ShowView(true, true);
            popup.Unfold(true, true);
            popup.HoverPill(1, true);
            popup.UpdateLayout();
            var plus = popup.Where("1");
            Save(Compose(background, popup, cardPos, 1, 0, new Point(cardPos.X + plus.X + 14, Anchor(popup, cardPos).Y + plus.Y + 9), 0, null), Path.Combine(dir, "einstellungen.png"));
            popup.HoverPill(1, false);

            // GIF 1: hover over the icon, the level climbs through all three colours, mouse away, the card fades.
            var frames = Path.Combine(dir, "frames-pegel");
            Fresh(frames);
            popup.ShowView(false, true);
            settle(reading(20), 80);
            var start = new Point(600, 300);
            var away = new Point(560, 250);
            double tShow = 1.6, tLeave = 8.4, tEnd = 10;
            int frameCount = (int)(tEnd * Fps);
            for (int f = 0; f < frameCount; f++)
            {
                double t = f / (double)Fps;
                var cursor = t < 0.6 ? start : t < tShow ? Lerp(start, icon, Ease((t - 0.6) / (tShow - 0.6)))
                           : t < tLeave ? icon : Lerp(icon, away, Ease(Math.Min(1, (t - tLeave) / 0.9)));
                double level = 64 + 30 * Smooth((t - tShow - 0.6) / 5.6) + 2.5 * Math.Sin(t * 1.9);
                var r = reading(level);
                r.Fast = level - 3 + 9 * Math.Pow(Math.Max(0, Math.Sin(t * Math.PI * 2.1)), 6);
                if (t >= tShow && t - 1.0 / Fps < tShow) { popup.Snap(r); popup.StartIntro(); }
                if (t >= tShow) step(r, f);
                var opacity = CardOpacity(t, tShow, tLeave + 0.3);
                var hover = Near(cursor, icon) ? 1 : 0;
                Save(Compose(background, popup, cardPos, opacity, 0, cursor, hover, null), Path.Combine(frames, f.ToString("000") + ".png"));
            }

            // GIF 2: right click → settings, unfold "Kalibrierung", +1 dB, hover "Beenden" and "Neu starten", mouse away.
            frames = Path.Combine(dir, "frames-einstellungen");
            Fresh(frames);
            popup.ShowView(true, true);
            popup.Unfold(true, true);   // positions with the buttons open (everything hangs from the bottom edge)
            popup.UpdateLayout();
            Func<string, Point> at = n => { var p = popup.Where(n); var a = Anchor(popup, cardPos); return new Point(a.X + p.X, a.Y + p.Y); };
            var calibPt = at("calib"); calibPt.X -= 40;
            var plusPt = at("1"); plusPt.X += 14; plusPt.Y += 9;
            var quitPt = at("quit"); quitPt.X += 10;
            var restartPt = at("restart"); restartPt.X += 8; restartPt.Y += 2;
            popup.Unfold(false, true);
            popup.ShowView(false, true);
            settle(reading(70), 80);
            start = new Point(640, 330);
            away = new Point(520, 230);
            // (time, position) keys of the pointer
            var keys = new[]
            {
                Tuple.Create(0.0, start), Tuple.Create(0.4, start), Tuple.Create(1.4, icon), Tuple.Create(2.6, icon),
                Tuple.Create(3.4, calibPt), Tuple.Create(4.0, calibPt), Tuple.Create(4.5, plusPt), Tuple.Create(5.4, plusPt),
                Tuple.Create(6.0, quitPt), Tuple.Create(6.8, quitPt), Tuple.Create(7.2, restartPt), Tuple.Create(8.0, restartPt),
                Tuple.Create(8.9, away), Tuple.Create(11.0, away)
            };
            double tRight = 2.0, tCalib = 3.6, tPlus = 4.9, tGone = 8.9;
            tShow = 1.4; tEnd = 10.4;
            frameCount = (int)(tEnd * Fps);
            double mix = 0, unfold = 0;
            for (int f = 0; f < frameCount; f++)
            {
                double t = f / (double)Fps;
                var cursor = Path2(keys, t);
                var r = reading(70 + 2 * Math.Sin(t * 1.3));
                r.Fast = r.Level - 3 + 9 * Math.Pow(Math.Max(0, Math.Sin(t * Math.PI * 2.1)), 6);
                calibration = t >= tPlus ? 107 : 106;
                if (t >= tShow && t - 1.0 / Fps < tShow) popup.StartIntro();
                if (t < tRight) step(r, f);
                else
                {
                    if (!popup.SettingsShown) { popup.ShowView(true, true); mix = 0; }
                    popup.RefreshSettings();
                    mix = Math.Min(1, mix + 0.25);
                    bool open = t >= tCalib;   // clicked open, stays open
                    unfold = Math.Min(1, unfold + (open ? 1 / (0.38 * Fps) : 0));
                    popup.SetMixForRender(mix, unfold);
                    popup.HoverPill(1, t >= 4.45 && t < 5.6);
                    popup.HoverQuit(t >= 5.9 && t < 6.95);
                    popup.HoverRestart(t >= 7.15 && t < 8.1);
                }
                popup.UpdateLayout();
                var opacity = CardOpacity(t, tShow, tGone + 0.5);
                var hover = Near(cursor, icon) ? 1 : 0;
                // Click rings: right click on the icon, left click on "+1 dB"
                Tuple<double, string> click = null;
                if (t >= tRight && t < tRight + 0.7) click = Tuple.Create((t - tRight) / 0.7, "Rechtsklick");
                if (t >= tCalib && t < tCalib + 0.5) click = Tuple.Create((t - tCalib) / 0.5, (string)null);
                if (t >= tPlus && t < tPlus + 0.5) click = Tuple.Create((t - tPlus) / 0.5, (string)null);
                Save(Compose(background, popup, cardPos, opacity, 0, cursor, hover, click), Path.Combine(frames, f.ToString("000") + ".png"));
            }
            // GIF 3: music stops: the number drops to 0, after 5 s "Keine Wiedergabe" and the 0 folds into a line;
            // then quick play/pause, hover over the status, music again.
            frames = Path.Combine(dir, "frames-pause");
            Fresh(frames);
            popup.ShowView(false, true);
            settle(reading(72), 60);
            tEnd = 16;
            frameCount = (int)(tEnd * Fps);
            for (int f = 0; f < frameCount; f++)
            {
                double t = f / (double)Fps;
                bool plays = t < 1.5 || (t >= 9.5 && t < 9.9) || (t >= 10.2 && t < 10.4) || t >= 10.8;
                var r = reading(plays ? (t < 12.5 ? 72 + 2 * Math.Sin(t * 1.3) : 84) : double.NaN);
                if (!plays) r.Fast = double.NaN;
                popup.RangeHoverForRender = t >= 13.2 && t < 15.2;
                step(r, f);
                popup.UpdateLayout();
                Save(Compose(background, popup, cardPos, 1, 0, null, 0, null), Path.Combine(frames, f.ToString("000") + ".png"));
            }
            popup.RangeHoverForRender = false;

            // GIF 4 (top of the README): a music player is playing, the pointer goes to the ear, the card shows the
            // level of the song; it gets louder in the chorus (OK → Laut → briefly Sehr laut).
            frames = Path.Combine(dir, "frames-musik");
            Fresh(frames);
            popup.ShowView(false, true);
            start = new Point(PlayerWindow.X + 350 + 110, PlayerWindow.Y + 352);
            tShow = 2.0; tLeave = 10.8; tEnd = 12.4;
            frameCount = (int)(tEnd * Fps);
            for (int f = 0; f < frameCount; f++)
            {
                double t = f / (double)Fps;
                var cursor = t < 0.7 ? start : t < tShow ? Lerp(start, icon, Ease((t - 0.7) / (tShow - 0.7)))
                           : t < tLeave ? icon : Lerp(icon, start, Ease(Math.Min(1, (t - tLeave) / 1.2)));
                double level = 70 + 14.5 * Smooth((t - 4) / 2.2) + 6 * Math.Exp(-Math.Pow((t - 8.2) / 0.7, 2)) + 2 * Math.Sin(t * 1.9);
                double pulse = Math.Pow(Math.Max(0, Math.Cos(2 * Math.PI * t * 113 / 60)), 8);
                var r = reading(level);
                r.Fast = level - 3 + 9 * pulse;
                if (t < tShow) { popup.Observe(r); if (f % 2 == 0) popup.Observe(r); }
                else
                {
                    if (t - 1.0 / Fps < tShow) { popup.Snap(r); popup.StartIntro(); }
                    step(r, f);
                }
                double tt = t;
                var scene = Scene(dc => Player(dc, tt, Math.Max(0, Math.Min(1, (level - 60) / 35)), pulse, 43 + tt));
                var opacity = CardOpacity(t, tShow, tLeave + 0.3);
                var hover = Near(cursor, icon) ? 1 : 0;
                Save(Compose(scene, popup, cardPos, opacity, 0, cursor, hover, null), Path.Combine(frames, f.ToString("000") + ".png"));
            }
            popup.Close();
        }

        static void Fresh(string dir)
        {
            if (Directory.Exists(dir)) foreach (var f in Directory.GetFiles(dir, "*.png")) File.Delete(f);
            Directory.CreateDirectory(dir);
        }

        static double Ease(double t) { t = Math.Max(0, Math.Min(1, t)); return t < 0.5 ? 4 * t * t * t : 1 - Math.Pow(-2 * t + 2, 3) / 2; }
        static double Smooth(double t) { t = Math.Max(0, Math.Min(1, t)); return t * t * (3 - 2 * t); }
        static Point Lerp(Point a, Point b, double k) { return new Point(a.X + (b.X - a.X) * k, a.Y + (b.Y - a.Y) * k); }
        static bool Near(Point a, Point b) { return Math.Abs(a.X - b.X) < 14 && Math.Abs(a.Y - b.Y) < 18; }

        static Point Path2(Tuple<double, Point>[] keys, double t)
        {
            for (int i = 1; i < keys.Length; i++)
                if (t <= keys[i].Item1)
                    return Lerp(keys[i - 1].Item2, keys[i].Item2, Ease((t - keys[i - 1].Item1) / (keys[i].Item1 - keys[i - 1].Item1)));
            return keys[keys.Length - 1].Item2;
        }

        // Like the app: 420 ms fade in (ease out), 450 ms fade out (ease in).
        static double CardOpacity(double t, double shown, double hide)
        {
            if (t < shown) return 0;
            if (t < hide) return 1 - Math.Pow(1 - Math.Min(1, (t - shown) / 0.42), 3);
            var k = Math.Min(1, (t - hide) / 0.45);
            return 1 - k * k * k;
        }

        // ---- music player for the presentation GIF (drawn here, not a real app) ----
        // Soft colour clouds that drift slowly behind glass, a spinning record with a sunset label, tonearm, title,
        // live spectrum, progress and the usual controls.

        static BitmapSource recordPicture;
        static readonly Rect PlayerWindow = new Rect(70, 64, 600, 404);
        static readonly Color Pink = Color.FromRgb(0xFF, 0x5F, 0x8F), Peach = Color.FromRgb(0xFF, 0xA0, 0x5A), Violet = Color.FromRgb(0x7B, 0x5C, 0xFF);

        static Brush Glow(Color c, byte alpha)
        {
            var b = new RadialGradientBrush();
            b.GradientStops.Add(new GradientStop(Color.FromArgb(alpha, c.R, c.G, c.B), 0));
            b.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(alpha * 0.45), c.R, c.G, c.B), 0.45));
            b.GradientStops.Add(new GradientStop(Color.FromArgb(0, c.R, c.G, c.B), 1));
            return b;
        }

        static Color White(byte a) { return Color.FromArgb(a, 0xFF, 0xFF, 0xFF); }

        static void Centered(DrawingContext dc, FormattedText ft, double cx, double cy) { dc.DrawText(ft, new Point(cx - ft.Width / 2, cy - ft.Height / 2)); }

        static string Clock(double sec) { int s = (int)sec; return (s / 60) + ":" + (s % 60).ToString("00"); }

        static void Player(DrawingContext dc, double t, double energy, double pulse, double songSec)
        {
            var win = PlayerWindow;
            // Soft shadow
            for (int i = 6; i >= 1; i--)
            {
                var sh = new Rect(win.X - i * 4, win.Y - i * 4 + 10, win.Width + i * 8, win.Height + i * 8);
                dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(9, 0, 0, 0)), null, sh, 16 + i * 4, 16 + i * 4);
            }
            dc.PushClip(new RectangleGeometry(win, 16, 16));
            dc.DrawRectangle(new SolidColorBrush(Color.FromRgb(0x1A, 0x12, 0x24)), null, win);
            // Colour clouds, drifting slowly; a little brighter when the song is louder
            byte lift = (byte)(18 * energy);
            dc.DrawEllipse(Glow(Pink, (byte)(150 + lift)), null, new Point(win.X + 150 + 70 * Math.Sin(t * 0.33), win.Y + 120 + 45 * Math.Cos(t * 0.27)), 340, 300);
            dc.DrawEllipse(Glow(Violet, (byte)(170 + lift)), null, new Point(win.Right - 110 + 60 * Math.Cos(t * 0.29), win.Bottom - 70 + 40 * Math.Sin(t * 0.38)), 380, 320);
            dc.DrawEllipse(Glow(Peach, (byte)(110 + lift)), null, new Point(win.X + 360 + 90 * Math.Sin(t * 0.21 + 1), win.Y + 40 + 30 * Math.Sin(t * 0.31)), 280, 220);
            var veil = new LinearGradientBrush(Color.FromArgb(0x30, 0x0C, 0x08, 0x14), Color.FromArgb(0x88, 0x0C, 0x08, 0x14), 90);
            dc.DrawRectangle(veil, null, win);
            // Title bar
            dc.DrawText(Txt("Musik", 12, White(0xC8)), new Point(win.X + 18, win.Y + 11));
            var caps = new[] { "\uE921", "\uE922", "\uE8BB" };
            for (int i = 0; i < 3; i++) Centered(dc, Txt(caps[i], 10, White(0xD0), Glyphs), win.Right - 112 + i * 45, win.Y + 19);

            // Record
            double R = 120, cx = win.X + 160, cy = win.Y + 216;
            dc.DrawEllipse(Glow(Colors.Black, 0x90), null, new Point(cx + 5, cy + 12), R + 18, R + 18);
            var disc = new RadialGradientBrush(Color.FromRgb(0x24, 0x22, 0x28), Color.FromRgb(0x0A, 0x0A, 0x0C)) { GradientOrigin = new Point(0.42, 0.38) };
            dc.DrawEllipse(disc, null, new Point(cx, cy), R, R);
            for (int i = 0; ; i++)
            {
                double rr = 58 + i * 3.1;
                if (rr > R - 5) break;
                byte a = (byte)(0x0E + (i * 37 % 11));
                dc.DrawEllipse(null, new Pen(new SolidColorBrush(White(a)), 0.6), new Point(cx, cy), rr, rr);
            }
            double angle = songSec * 360 * 33.3 / 60;
            dc.PushTransform(new RotateTransform(angle, cx, cy));
            // Track gaps that catch the light, so the turning is visible
            Action<double, double, double, byte> arc = (rr, from, len, a) =>
            {
                var g = new StreamGeometry();
                using (var c = g.Open())
                {
                    double a0 = from * Math.PI / 180, a1 = (from + len) * Math.PI / 180;
                    c.BeginFigure(new Point(cx + rr * Math.Cos(a0), cy + rr * Math.Sin(a0)), false, false);
                    c.ArcTo(new Point(cx + rr * Math.Cos(a1), cy + rr * Math.Sin(a1)), new Size(rr, rr), 0, len > 180, SweepDirection.Clockwise, true, false);
                }
                dc.DrawGeometry(null, new Pen(new SolidColorBrush(White(a)), 1.3) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round }, g);
            };
            arc(80, 10, 70, 0x34); arc(97, 150, 55, 0x2C); arc(112, 260, 80, 0x30); arc(70, 230, 40, 0x24);
            // Label: the picture turns with the record, or the sunset label with the title
            double L = recordPicture != null ? 62 : 50;
            if (recordPicture != null)
            {
                dc.PushClip(new EllipseGeometry(new Point(cx, cy), L, L));
                dc.DrawImage(recordPicture, new Rect(cx - L, cy - L, 2 * L, 2 * L));
                dc.Pop();
                dc.DrawEllipse(null, new Pen(new SolidColorBrush(Color.FromArgb(0x70, 0, 0, 0)), 1.4), new Point(cx, cy), L, L);
            }
            else DrawSunsetLabel(dc, cx, cy, L);
            dc.Pop();
            dc.DrawEllipse(new SolidColorBrush(Color.FromRgb(0xE6, 0xE6, 0xEA)), new Pen(new SolidColorBrush(Color.FromArgb(0x80, 0, 0, 0)), 0.8), new Point(cx, cy), 3.4, 3.4);
            // Light on the vinyl (does not turn)
            var sheen = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
            sheen.GradientStops.Add(new GradientStop(White(0), 0.18));
            sheen.GradientStops.Add(new GradientStop(White(0x16), 0.34));
            sheen.GradientStops.Add(new GradientStop(White(0), 0.46));
            sheen.GradientStops.Add(new GradientStop(White(0), 0.6));
            sheen.GradientStops.Add(new GradientStop(White(0x10), 0.72));
            sheen.GradientStops.Add(new GradientStop(White(0), 0.84));
            dc.DrawEllipse(sheen, null, new Point(cx, cy), R, R);
            // Tonearm
            var pivot = new Point(cx + R + 24, cy - R + 14);
            var elbow = new Point(cx + R + 12, cy + 34);
            var needle = new Point(cx + 70, cy + 72);
            var arm = new Pen(new LinearGradientBrush(Color.FromRgb(0xF2, 0xF2, 0xF6), Color.FromRgb(0xA8, 0xA8, 0xB0), 0), 4.2) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round, LineJoin = PenLineJoin.Round };
            var armPath = new StreamGeometry();
            using (var c = armPath.Open()) { c.BeginFigure(pivot, false, false); c.LineTo(elbow, true, true); c.LineTo(needle, true, true); }
            dc.DrawGeometry(null, new Pen(new SolidColorBrush(Color.FromArgb(0x60, 0, 0, 0)), 5) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round, LineJoin = PenLineJoin.Round }, Shift(armPath, 3, 5));
            dc.DrawGeometry(null, arm, armPath);
            var dir = new Vector(needle.X - elbow.X, needle.Y - elbow.Y); dir.Normalize();
            dc.DrawLine(new Pen(new SolidColorBrush(Color.FromRgb(0x2E, 0x2E, 0x34)), 9) { StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round }, needle - dir * 4, needle + dir * 12);
            dc.DrawEllipse(new RadialGradientBrush(Color.FromRgb(0xF4, 0xF4, 0xF8), Color.FromRgb(0x9C, 0x9C, 0xA4)), new Pen(new SolidColorBrush(Color.FromArgb(0x60, 0, 0, 0)), 1), pivot, 14, 14);
            dc.DrawEllipse(new SolidColorBrush(Color.FromRgb(0x70, 0x70, 0x78)), null, pivot, 5.5, 5.5);

            // Right side: what is playing
            double x0 = win.X + 350, cw = win.Right - 32 - x0;
            dc.DrawText(Txt("JETZT LÄUFT", 11, White(0xA8), null, FontWeights.SemiBold), new Point(x0, win.Y + 80));
            dc.DrawText(Txt("Never Gonna", 30, Colors.White, DisplayFontFamily, FontWeights.Bold), new Point(x0 - 1, win.Y + 98));
            dc.DrawText(Txt("Give You Up", 30, Colors.White, DisplayFontFamily, FontWeights.Bold), new Point(x0 - 1, win.Y + 134));
            dc.DrawText(Txt("Rick Astley", 16, White(0xB8)), new Point(x0, win.Y + 178));
            // Live spectrum
            int bars = 16; double bw = 7, gap = (cw - bars * bw) / (bars - 1), floor = win.Y + 262;
            for (int i = 0; i < bars; i++)
            {
                double weight = 1 - i / (bars * 1.6);
                double wave = 0.3 + 0.7 * Math.Abs(Math.Sin(t * (2.3 + i * 0.41) + i * 1.7));
                double h = 4 + 30 * weight * (0.35 + 0.65 * energy) * wave * (0.72 + 0.28 * pulse);
                dc.DrawRoundedRectangle(new SolidColorBrush(White(0xD8)), null, new Rect(x0 + i * (bw + gap), floor - h, bw, h), 3, 3);
            }
            // Progress
            double total = 213, frac = songSec / total, py = win.Y + 292;
            dc.DrawRoundedRectangle(new SolidColorBrush(White(0x40)), null, new Rect(x0, py, cw, 4), 2, 2);
            dc.DrawRoundedRectangle(new SolidColorBrush(Colors.White), null, new Rect(x0, py, cw * frac, 4), 2, 2);
            dc.DrawEllipse(new SolidColorBrush(Colors.White), null, new Point(x0 + cw * frac, py + 2), 6, 6);
            dc.DrawText(Txt(Clock(songSec), 12, White(0xA8)), new Point(x0, py + 10));
            var end = Txt(Clock(total), 12, White(0xA8));
            dc.DrawText(end, new Point(x0 + cw - end.Width, py + 10));
            // Controls
            double my = win.Y + 352, mx = x0 + cw / 2;
            var icons = new[] { "\uE8B1", "\uE892", "", "\uE893", "\uE8EE" };
            var offs = new[] { -92.0, -50, 0, 50, 92 };
            for (int i = 0; i < 5; i++)
            {
                if (i == 2) continue;
                Centered(dc, Txt(icons[i], i == 1 || i == 3 ? 18 : 15, White(i == 1 || i == 3 ? (byte)0xF0 : (byte)0xB0), Glyphs), mx + offs[i], my);
            }
            dc.DrawEllipse(new SolidColorBrush(Colors.White), null, new Point(mx, my), 25, 25);
            Centered(dc, Txt("\uE769", 18, Color.FromRgb(0x1A, 0x12, 0x24), Glyphs), mx, my + 1);
            dc.Pop();
            dc.DrawRoundedRectangle(null, new Pen(new SolidColorBrush(White(0x34)), 1), win, 16, 16);
        }

        static void DrawSunsetLabel(DrawingContext dc, double cx, double cy, double L)
        {
            var label = new LinearGradientBrush(Pink, Peach, 90);
            dc.DrawEllipse(label, new Pen(new SolidColorBrush(Color.FromArgb(0x50, 0, 0, 0)), 1.2), new Point(cx, cy), L, L);
            dc.DrawEllipse(null, new Pen(new SolidColorBrush(Color.FromArgb(0x38, 0x2A, 0x10, 0x30)), 0.8), new Point(cx, cy), L - 6, L - 6);
            var ink = Color.FromRgb(0x2A, 0x12, 0x30);
            Centered(dc, Txt("NEVER GONNA", 10.5, ink, null, FontWeights.Bold), cx, cy - 25);
            Centered(dc, Txt("GIVE YOU UP", 10.5, ink, null, FontWeights.Bold), cx, cy - 12);
            Centered(dc, Txt("RICK ASTLEY", 7.5, Color.FromArgb(0xC0, ink.R, ink.G, ink.B), null, FontWeights.SemiBold), cx, cy + 16);
            Centered(dc, Txt("33⅓", 6.5, Color.FromArgb(0x99, ink.R, ink.G, ink.B), null, FontWeights.SemiBold), cx, cy + 28);
        }

        static Geometry Shift(Geometry g, double dx, double dy) { var c = g.Clone(); c.Transform = new TranslateTransform(dx, dy); return c; }

        static readonly FontFamily DisplayFontFamily = new FontFamily("Segoe UI Variable Display, Segoe UI");

        static Point IconCenter() { return new Point(W - 157, H - Bar / 2); }

        // Wallpaper (cropped to fill) plus the taskbar; with a card when popup != null.
        static BitmapSource Scene(Action<DrawingContext> over)
        {
            var dv = new DrawingVisual();
            using (var dc = dv.RenderOpen())
            {
                double iw = wallpaper.PixelWidth, ih = wallpaper.PixelHeight, k = Math.Max(W / iw, H / ih);
                dc.DrawImage(wallpaper, new Rect((W - iw * k) / 2, (H - ih * k) / 2, iw * k, ih * k));
                Taskbar(dc);
                if (over != null) over(dc);
            }
            var rtb = new RenderTargetBitmap((int)Math.Round(W * S), (int)Math.Round(H * S), 96 * S, 96 * S, PixelFormats.Pbgra32);
            rtb.Render(dv);
            rtb.Freeze();
            return rtb;
        }

        static FormattedText Txt(string s, double size, Color c, FontFamily f = null, FontWeight? weight = null)
        {
            return new FormattedText(s, System.Globalization.CultureInfo.GetCultureInfo("de-DE"), FlowDirection.LeftToRight,
                new Typeface(f ?? Ui, FontStyles.Normal, weight ?? FontWeights.Normal, FontStretches.Normal), size, new SolidColorBrush(c), 1.0);
        }

        static void Taskbar(DrawingContext dc)
        {
            double top = H - Bar;
            dc.DrawRectangle(new SolidColorBrush(Color.FromArgb(0xF0, 0x1C, 0x1C, 0x1F)), null, new Rect(0, top, W, Bar));
            dc.DrawRectangle(new SolidColorBrush(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF)), null, new Rect(0, top, W, 1));
            // Search box on the left
            var box = new Rect(14, top + 8, 150, Bar - 16);
            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(0x1E, 0xFF, 0xFF, 0xFF)), new Pen(new SolidColorBrush(Color.FromArgb(0x18, 0xFF, 0xFF, 0xFF)), 1), box, 14, 14);
            var mag = Txt("", 13, Color.FromRgb(0xD0, 0xD0, 0xD0), Glyphs);
            dc.DrawText(mag, new Point(box.X + 13, box.Y + (box.Height - mag.Height) / 2));
            var search = Txt("Suche", 13, Color.FromRgb(0xC8, 0xC8, 0xC8));
            dc.DrawText(search, new Point(box.X + 36, box.Y + (box.Height - search.Height) / 2));
            // Tray: ^, our icon, Wi-Fi, volume, clock
            var light = Color.FromRgb(0xF0, 0xF0, 0xF0);
            var clock = Txt("12:00", 12, light);
            var date = Txt("26.11.2026", 12, light);
            double right = W - 14;
            dc.DrawText(clock, new Point(right - clock.Width, top + 6));
            dc.DrawText(date, new Point(right - date.Width, top + 22));
            Action<string, double> glyph = (g, cx) => { var ft = Txt(g, 15, light, Glyphs); dc.DrawText(ft, new Point(cx - ft.Width / 2, top + (Bar - ft.Height) / 2)); };
            glyph("", W - 100);
            glyph("", W - 124);
            glyph("", W - 188);
        }

        // Scene + card (opacity, slide) + optional pointer, taskbar hover and click ring.
        // The card keeps its bottom edge 12 px above the taskbar, like in the app (the settings view is lower).
        static Point Anchor(Popup popup, Point cardPos)
        {
            popup.UpdateLayout();
            return new Point(cardPos.X, H - Bar - 12 - popup.Card.ActualHeight);
        }

        static BitmapSource Compose(BitmapSource background, Popup popup, Point cardPos, double opacity, double slide, Point? cursor, double hover, Tuple<double, string> click)
        {
            popup.UpdateLayout();
            cardPos = Anchor(popup, cardPos);
            var dv = new DrawingVisual();
            using (var dc = dv.RenderOpen())
            {
                dc.DrawImage(background, new Rect(0, 0, W, H));
                var ic = IconCenter();
                if (hover > 0)
                    dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(0x1C, 0xFF, 0xFF, 0xFF)), null, new Rect(ic.X - 16, H - Bar + 5, 32, Bar - 10), 5, 5);
                dc.DrawImage(trayIcon, new Rect(ic.X - 11, ic.Y - 11, 22, 22));
                if (opacity > 0.001)
                {
                    var card = popup.Card;
                    dc.PushOpacity(opacity);
                    dc.DrawRectangle(new VisualBrush(card) { Stretch = Stretch.None, AlignmentX = AlignmentX.Left, AlignmentY = AlignmentY.Top },
                        null, new Rect(cardPos.X, cardPos.Y + slide, card.ActualWidth, card.ActualHeight));
                    dc.Pop();
                }
                if (cursor != null)
                {
                    var c = cursor.Value;
                    if (click != null)
                    {
                        var k = click.Item1;
                        dc.DrawEllipse(null, new Pen(new SolidColorBrush(Color.FromArgb((byte)(220 * (1 - k)), 0xFF, 0xFF, 0xFF)), 2.2), c, 5 + 17 * k, 5 + 17 * k);
                        if (click.Item2 != null)
                        {
                            var label = Txt(click.Item2, 13, Colors.White, null, FontWeights.SemiBold);
                            var a = (byte)(255 * Math.Min(1, (1 - k) * 2.5));
                            var rect = new Rect(c.X + 18, c.Y - 40, label.Width + 22, 26);
                            dc.PushOpacity(a / 255.0);
                            dc.DrawRoundedRectangle(new SolidColorBrush(Color.FromArgb(0xE6, 0x2A, 0x2A, 0x2E)), new Pen(new SolidColorBrush(Color.FromArgb(0x50, 0xFF, 0xFF, 0xFF)), 1), rect, 13, 13);
                            dc.DrawText(label, new Point(rect.X + 11, rect.Y + (26 - label.Height) / 2));
                            dc.Pop();
                        }
                    }
                    Pointer(dc, c);
                }
            }
            var rtb = new RenderTargetBitmap((int)Math.Round(W * S), (int)Math.Round(H * S), 96 * S, 96 * S, PixelFormats.Pbgra32);
            rtb.Render(dv);
            return rtb;
        }

        // The white Windows arrow with a dark outline and a soft shadow; tip at p.
        static void Pointer(DrawingContext dc, Point p)
        {
            var pts = new[] { new Point(0, 0), new Point(0, 17.5), new Point(4.3, 13.6), new Point(7.2, 20.2), new Point(9.9, 19), new Point(7.1, 12.6), new Point(12.6, 12.6) };
            Func<double, double, StreamGeometry> geo = (dx, dy) =>
            {
                var g = new StreamGeometry();
                using (var ctx = g.Open())
                {
                    ctx.BeginFigure(new Point(p.X + pts[0].X * 1.15 + dx, p.Y + pts[0].Y * 1.15 + dy), true, true);
                    ctx.PolyLineTo(pts.Skip(1).Select(q => new Point(p.X + q.X * 1.15 + dx, p.Y + q.Y * 1.15 + dy)).ToList(), true, true);
                }
                return g;
            };
            dc.DrawGeometry(new SolidColorBrush(Color.FromArgb(0x40, 0, 0, 0)), null, geo(1.2, 1.6));
            dc.DrawGeometry(Brushes.White, new Pen(Brushes.Black, 1.1) { LineJoin = PenLineJoin.Round }, geo(0, 0));
        }

        static void Save(BitmapSource b, string file)
        {
            var enc = new PngBitmapEncoder();
            enc.Frames.Add(BitmapFrame.Create(b));
            using (var fs = File.Create(file)) enc.Save(fs);
        }

        internal static BitmapSource ToSource(Drawing.Bitmap bmp)
        {
            using (var ms = new MemoryStream())
            {
                bmp.Save(ms, Drawing.Imaging.ImageFormat.Png);
                ms.Position = 0;
                var img = new BitmapImage();
                img.BeginInit(); img.CacheOption = BitmapCacheOption.OnLoad; img.StreamSource = ms; img.EndInit();
                img.Freeze();
                return img;
            }
        }
    }
}
