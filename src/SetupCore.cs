using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using Microsoft.Win32;

namespace Kopfhoererpegel
{
    // One exe for both: the copy in %LOCALAPPDATA%\Programs\Kopfhoererpegel runs the tray app, any other copy
    // (the download) runs the setup. Everything stays in the user profile, so there is never an admin prompt.
    //   --app          run the app from anywhere ("Ohne Installation starten", tests)
    //   --setup        setup on its maintenance page (Apps "Change")
    //   --uninstall    setup on its remove page (Apps "Uninstall")
    //   --quiet        setup without a window: install, update or repair (the app's update line uses it)
    //   --from-temp    the setup runs from a temp copy and deletes it when done
    //   --autostart, --restart, --show, --demo   app switches (see Program.Main)
    static class SetupPaths
    {
        public const string AppName = "Kopfhoererpegel";
        public const string DisplayName = "Kopfhörerpegel";
        public const string Repo = "Hendrik4K/Kopfhoererpegel";
        public const string MutexName = "Hendrik4K.Kopfhoererpegel";
        public const string ShowEvent = "Hendrik4K.Kopfhoererpegel.Zeigen";
        public const string ExitEvent = "Hendrik4K.Kopfhoererpegel.Beenden";
        public const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
        public const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Kopfhoererpegel";
        public const string PluginUuid = "de.hendrik4k.kopfhoererpegel";

        static string Local { get { return Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData); } }
        public static string InstallDir { get { return Path.Combine(Local, "Programs", AppName); } }
        public static string InstalledExe { get { return Path.Combine(InstallDir, AppName + ".exe"); } }
        public static string InstallDirShort { get { return @"%LOCALAPPDATA%\Programs\" + AppName; } }
        public static string DataDir { get { return Path.Combine(Local, AppName); } }
        public static string JournalFile { get { return Path.Combine(DataDir, "journal.log"); } }
        public static string SetupLog { get { return Path.Combine(DataDir, "setup.log"); } }
        public static string TrayMarker { get { return Path.Combine(DataDir, "tray-anzeigen.txt"); } }
        public static string StartMenuLink
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), DisplayName + ".lnk"); }
        }
        public static string DesktopLink
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), DisplayName + ".lnk"); }
        }
        static string Roaming { get { return Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData); } }
        public static string StreamDeckData { get { return Path.Combine(Roaming, "Elgato", "StreamDeck"); } }
        public static string PluginDir { get { return Path.Combine(StreamDeckData, "Plugins", PluginUuid + ".sdPlugin"); } }

        public static string Self { get { return Assembly.GetExecutingAssembly().Location; } }

        public static bool IsInstalledCopy
        {
            get
            {
                try { return string.Equals(Path.GetFullPath(Self), Path.GetFullPath(InstalledExe), StringComparison.OrdinalIgnoreCase); }
                catch { return false; }
            }
        }

        public static Version Version { get { return Assembly.GetExecutingAssembly().GetName().Version; } }

        // 26.11.26.0 -> "26.11.26", 26.12.5.2 -> "26.12.05.2"
        public static string Format(Version v)
        {
            if (v == null) return "?";
            string s = v.Major + "." + v.Minor.ToString("00") + "." + Math.Max(0, v.Build).ToString("00");
            if (v.Revision > 0) s += "." + v.Revision;
            return s;
        }

        // Three or four numbers, with or without a leading v ("v26.12.05", "26.12.05.2").
        public static Version Parse(string text)
        {
            if (string.IsNullOrEmpty(text)) return null;
            string[] parts = text.Trim().TrimStart('v', 'V').Split('.');
            if (parts.Length < 3 || parts.Length > 4) return null;
            int[] n = new int[4];
            for (int i = 0; i < parts.Length; i++)
                if (!int.TryParse(parts[i], out n[i])) return null;
            return new Version(n[0], n[1], n[2], n[3]);
        }
    }

    class SetupOptions
    {
        public bool Desktop = true, StartMenu = true, Autostart = true, Tray = true, Plugin = true;
        public string Room;                   // microphone for the room level (no AirPods), null = off

        public SetupOptions Clone() { return (SetupOptions)MemberwiseClone(); }
    }

    // What the check at the start found. Reading only, nothing is changed.
    class SetupCheck
    {
        public string AirPods;                // name, or null
        public bool StreamDeck;               // Stream Deck software installed
        public string PluginInstalled;        // version of the installed plugin, or null
        public string PluginBundled;          // version of the plugin inside this exe, or null
        public bool Installed;                // installed copy exists
        public Version InstalledVersion;
        public string RunningFrom;            // path of a running app, or null
        public string OldAutostart;           // Run value pointing somewhere else (portable copy), or null
        public List<string> Mics = new List<string>();  // active microphones, the default one first
        public string Room;                   // microphone set for the room level now, or null

        public bool PluginUpToDate
        {
            get
            {
                if (PluginInstalled == null || PluginBundled == null) return false;
                Version a = SetupPaths.Parse(PluginInstalled), b = SetupPaths.Parse(PluginBundled);
                return a != null && b != null && a >= b;
            }
        }

        public static SetupCheck Run()
        {
            var c = new SetupCheck();
            try { c.AirPods = Meter.ConnectedAirPods(); } catch { }
            try { c.Mics = Meter.Microphones(); } catch { }
            c.Room = SetupOps.RoomSetting();
            c.StreamDeck = Directory.Exists(SetupPaths.StreamDeckData)
                || File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), @"Elgato\StreamDeck\StreamDeck.exe"));
            try
            {
                string manifest = Path.Combine(SetupPaths.PluginDir, "manifest.json");
                if (File.Exists(manifest)) c.PluginInstalled = ManifestVersion(File.ReadAllText(manifest)) ?? "?";
            }
            catch { }
            c.PluginBundled = SetupOps.BundledPluginVersion();
            c.Installed = File.Exists(SetupPaths.InstalledExe);
            if (c.Installed)
            {
                try { c.InstalledVersion = SetupPaths.Parse(FileVersionInfo.GetVersionInfo(SetupPaths.InstalledExe).FileVersion); } catch { }
            }
            var running = SetupOps.AppProcesses().FirstOrDefault();
            if (running != null) { try { c.RunningFrom = running.MainModule.FileName; } catch { c.RunningFrom = "?"; } }
            using (var k = Registry.CurrentUser.OpenSubKey(SetupPaths.RunKey))
            {
                string v = k == null ? null : k.GetValue(SetupPaths.AppName) as string;
                if (v != null && v.IndexOf(SetupPaths.InstalledExe, StringComparison.OrdinalIgnoreCase) < 0) c.OldAutostart = v;
            }
            return c;
        }

        public static string ManifestVersion(string json)
        {
            var m = Regex.Match(json, "\"Version\"\\s*:\\s*\"([0-9.]+)\"");
            return m.Success ? m.Groups[1].Value : null;
        }
    }

    // Every change goes into journal.log (kind, place, old value), so "Entfernen" knows what it set up.
    static class Journal
    {
        // Each change is noted once: updates and repairs set the same things again and must not grow the file.
        // Older journals with repeated lines get tidied on the next write; the order (first "reg" = value before install) stays.
        public static void Add(params string[] fields)
        {
            Directory.CreateDirectory(SetupPaths.DataDir);
            string line = string.Join("\t", fields.Select(f => (f ?? "-").Replace('\t', ' ')));
            var lines = File.Exists(SetupPaths.JournalFile) ? File.ReadAllLines(SetupPaths.JournalFile, Encoding.UTF8).Where(l => l.Length > 0).ToList() : new List<string>();
            var keep = lines.Distinct().ToList();
            if (!keep.Contains(line)) keep.Add(line);
            if (!lines.SequenceEqual(keep)) File.WriteAllLines(SetupPaths.JournalFile, keep, Encoding.UTF8);
        }

        public static List<string[]> Read()
        {
            try
            {
                if (!File.Exists(SetupPaths.JournalFile)) return new List<string[]>();
                return File.ReadAllLines(SetupPaths.JournalFile, Encoding.UTF8).Where(l => l.Length > 0).Select(l => l.Split('\t')).ToList();
            }
            catch { return new List<string[]>(); }
        }

        public static bool Has(string kind) { return Read().Any(e => e[0] == kind); }
    }

    static class SetupLog
    {
        // Set once "Einstellungen auch löschen" removed the data folder: writing would create it again.
        public static bool Off;

        public static void Write(string text)
        {
            if (Off) return;
            try
            {
                Directory.CreateDirectory(SetupPaths.DataDir);
                File.AppendAllText(SetupPaths.SetupLog, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "  " + text + "\r\n", Encoding.UTF8);
            }
            catch { }
        }

        // Last lines of setup.log and fehler.log for "Problem melden", with the user folder hidden.
        public static string Tail(int lines)
        {
            var sb = new StringBuilder();
            foreach (var name in new[] { "setup.log", "fehler.log" })
            {
                try
                {
                    string f = Path.Combine(SetupPaths.DataDir, name);
                    if (!File.Exists(f)) continue;
                    var all = File.ReadAllLines(f, Encoding.UTF8);
                    sb.AppendLine("--- " + name);
                    foreach (var l in all.Skip(Math.Max(0, all.Length - lines))) sb.AppendLine(l.Length > 300 ? l.Substring(0, 300) + " …" : l);
                }
                catch { }
            }
            return Anonymize(sb.ToString());
        }

        public static string Anonymize(string s)
        {
            string profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            if (!string.IsNullOrEmpty(profile)) s = s.Replace(profile, "%USERPROFILE%");
            string user = Environment.UserName;
            if (!string.IsNullOrEmpty(user) && user.Length > 2) s = Regex.Replace(s, Regex.Escape(user), "<user>", RegexOptions.IgnoreCase);
            return s;
        }
    }

    // The single steps of installing, changing and removing.
    static class SetupOps
    {
        public static Process[] AppProcesses()
        {
            int self = Process.GetCurrentProcess().Id;
            return Process.GetProcessesByName(SetupPaths.AppName).Where(p => p.Id != self).ToArray();
        }

        public static bool AppRunning { get { return AppProcesses().Length > 0; } }

        // Asks the running app to quit (it releases the exe); only ends it if it doesn't react (older versions).
        public static void StopApp()
        {
            if (!AppRunning) return;
            try
            {
                EventWaitHandle ev;
                if (EventWaitHandle.TryOpenExisting(SetupPaths.ExitEvent, out ev)) { ev.Set(); ev.Dispose(); }
            }
            catch { }
            for (int i = 0; i < 25 && AppRunning; i++) Thread.Sleep(200);
            foreach (var p in AppProcesses())
            {
                try { SetupLog.Write("App did not quit by itself, ending it (" + p.Id + ")."); p.Kill(); p.WaitForExit(5000); } catch { }
            }
        }

        public static void CopySelf()
        {
            Directory.CreateDirectory(SetupPaths.InstallDir);
            if (!SetupPaths.IsInstalledCopy)
            {
                Exception last = null;
                for (int i = 0; i < 10; i++)
                {
                    try { File.Copy(SetupPaths.Self, SetupPaths.InstalledExe, true); last = null; break; }
                    catch (IOException e) { last = e; Thread.Sleep(500); }
                    catch (UnauthorizedAccessException e) { last = e; Thread.Sleep(500); }
                }
                if (last != null) throw last;
            }
            DeleteFile(SetupPaths.InstalledExe + ":Zone.Identifier");   // like Unblock-File
            if (!Journal.Has("file")) Journal.Add("file", SetupPaths.InstalledExe);
        }

        public static void SetLink(string link)
        {
            Type t = Type.GetTypeFromProgID("WScript.Shell");
            object shell = Activator.CreateInstance(t);
            try
            {
                object lnk = t.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { link });
                Type lt = lnk.GetType();
                lt.InvokeMember("TargetPath", BindingFlags.SetProperty, null, lnk, new object[] { SetupPaths.InstalledExe });
                lt.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, lnk, new object[] { SetupPaths.InstallDir });
                lt.InvokeMember("Description", BindingFlags.SetProperty, null, lnk, new object[] { L.T("tagline") });
                lt.InvokeMember("IconLocation", BindingFlags.SetProperty, null, lnk, new object[] { SetupPaths.InstalledExe + ",0" });
                lt.InvokeMember("Save", BindingFlags.InvokeMethod, null, lnk, null);
                Marshal.FinalReleaseComObject(lnk);
            }
            finally { Marshal.FinalReleaseComObject(shell); }
            Journal.Add("link", link);
        }

        public static void SetAutostart(bool on)
        {
            using (var k = Registry.CurrentUser.CreateSubKey(SetupPaths.RunKey))
            {
                object old = k.GetValue(SetupPaths.AppName);
                if (on)
                {
                    Journal.Add("reg", @"HKCU\" + SetupPaths.RunKey, SetupPaths.AppName, old == null ? "-" : old.ToString());
                    k.SetValue(SetupPaths.AppName, "\"" + SetupPaths.InstalledExe + "\" --autostart");
                }
                else if (old != null) k.DeleteValue(SetupPaths.AppName, false);
            }
        }

        public static bool AutostartOn()
        {
            using (var k = Registry.CurrentUser.OpenSubKey(SetupPaths.RunKey))
            {
                string v = k == null ? null : k.GetValue(SetupPaths.AppName) as string;
                return v != null && v.IndexOf(SetupPaths.InstalledExe, StringComparison.OrdinalIgnoreCase) >= 0;
            }
        }

        // "Immer in der Taskleiste": Windows only creates the tray entry once the icon has been shown, so the app
        // does it itself when the ear first appears (marker file). If the entry already exists, it is set right away.
        public static void SetTray(bool on)
        {
            if (!on) { if (File.Exists(SetupPaths.TrayMarker)) File.Delete(SetupPaths.TrayMarker); return; }
            Directory.CreateDirectory(SetupPaths.DataDir);
            File.WriteAllText(SetupPaths.TrayMarker, "1");
            Journal.Add("tray", SetupPaths.TrayMarker);
        }

        public static bool TrayPending { get { return File.Exists(SetupPaths.TrayMarker); } }

        // Sets IsPromoted=1 on the tray entry of the given exe. Returns false while Windows has no entry for it yet.
        public static bool PromoteTray(string exe)
        {
            using (var root = Registry.CurrentUser.OpenSubKey(@"Control Panel\NotifyIconSettings"))
            {
                if (root == null) return false;
                foreach (var name in root.GetSubKeyNames())
                {
                    using (var k = root.OpenSubKey(name, true))
                    {
                        string path = k == null ? null : k.GetValue("ExecutablePath") as string;
                        if (path == null || !SamePath(ExpandKnownFolder(path), exe)) continue;
                        if (!(k.GetValue("IsPromoted") is int) || (int)k.GetValue("IsPromoted") != 1)
                            k.SetValue("IsPromoted", 1, RegistryValueKind.DWord);
                        return true;
                    }
                }
            }
            return false;
        }

        // The tray settings store paths like "{F1B32785-…}\Programs\Kopfhoererpegel\Kopfhoererpegel.exe".
        static string ExpandKnownFolder(string path)
        {
            var m = Regex.Match(path, @"^\{([0-9A-Fa-f-]{36})\}(.*)$");
            if (!m.Success) return path;
            IntPtr p;
            if (SHGetKnownFolderPath(new Guid(m.Groups[1].Value), 0, IntPtr.Zero, out p) != 0) return path;
            try { return Marshal.PtrToStringUni(p) + m.Groups[2].Value; }
            finally { Marshal.FreeCoTaskMem(p); }
        }

        static bool SamePath(string a, string b)
        {
            try { return string.Equals(Path.GetFullPath(a), Path.GetFullPath(b), StringComparison.OrdinalIgnoreCase); }
            catch { return false; }
        }

        // ---- Stream Deck plugin (bundled into the exe by Bauen.ps1) ----

        static Stream BundledPlugin()
        {
            return Assembly.GetExecutingAssembly().GetManifestResourceStream("plugin.streamDeckPlugin");
        }

        public static string BundledPluginVersion()
        {
            try
            {
                using (var s = BundledPlugin())
                {
                    if (s == null) return null;
                    using (var zip = new ZipArchive(s, ZipArchiveMode.Read))
                    {
                        var e = zip.Entries.FirstOrDefault(x => x.FullName.EndsWith("/manifest.json", StringComparison.OrdinalIgnoreCase));
                        if (e == null) return null;
                        using (var r = new StreamReader(e.Open())) return SetupCheck.ManifestVersion(r.ReadToEnd());
                    }
                }
            }
            catch { return null; }
        }

        // Hands the plugin to Stream Deck (same as a double-click on the file); Stream Deck installs it itself.
        public static void InstallPlugin()
        {
            string file = Path.Combine(Path.GetTempPath(), "Headphone-Level.streamDeckPlugin");
            using (var s = BundledPlugin())
            {
                if (s == null) throw new InvalidOperationException("No plugin bundled.");
                using (var f = File.Create(file)) s.CopyTo(f);
            }
            Process.Start(new ProcessStartInfo(file) { UseShellExecute = true });
            Journal.Add("plugin", SetupPaths.PluginDir);
        }

        // Stream Deck locks the plugin while it runs: quit it, delete the folder, start it again.
        public static void RemovePlugin()
        {
            if (!Directory.Exists(SetupPaths.PluginDir)) return;
            string sdExe = null;
            foreach (var p in Process.GetProcessesByName("StreamDeck"))
            {
                try { sdExe = p.MainModule.FileName; p.Kill(); p.WaitForExit(5000); } catch { }
            }
            foreach (var p in Process.GetProcessesByName("kopfhoererpegel-streamdeck"))
            {
                try { p.Kill(); p.WaitForExit(3000); } catch { }
            }
            Exception last = null;
            for (int i = 0; i < 10 && Directory.Exists(SetupPaths.PluginDir); i++)
            {
                try { Directory.Delete(SetupPaths.PluginDir, true); }
                catch (Exception e) { last = e; Thread.Sleep(500); }
            }
            if (sdExe != null) try { Process.Start(sdExe); } catch { }
            if (Directory.Exists(SetupPaths.PluginDir) && last != null) throw last;
        }

        // ---- Apps & Features ----

        public static void WriteUninstallEntry()
        {
            using (var k = Registry.CurrentUser.CreateSubKey(SetupPaths.UninstallKey))
            {
                string exe = "\"" + SetupPaths.InstalledExe + "\"";
                k.SetValue("DisplayName", SetupPaths.DisplayName);
                k.SetValue("DisplayVersion", SetupPaths.Format(SetupPaths.Version));
                k.SetValue("Publisher", "Hendrik4K");
                k.SetValue("DisplayIcon", SetupPaths.InstalledExe + ",0");
                k.SetValue("InstallLocation", SetupPaths.InstallDir);
                k.SetValue("UninstallString", exe + " --uninstall");
                k.SetValue("QuietUninstallString", exe + " --uninstall --quiet");
                k.SetValue("ModifyPath", exe + " --setup");
                k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
                k.SetValue("URLInfoAbout", "https://github.com/" + SetupPaths.Repo);
                k.SetValue("HelpLink", "https://github.com/" + SetupPaths.Repo + "/issues");
                k.SetValue("InstallDate", DateTime.Now.ToString("yyyyMMdd"));
                k.SetValue("EstimatedSize", (int)Math.Max(1, new FileInfo(SetupPaths.InstalledExe).Length / 1024), RegistryValueKind.DWord);
            }
            if (!Journal.Has("regkey")) Journal.Add("regkey", @"HKCU\" + SetupPaths.UninstallKey);
        }

        // Microphone for the room level ("Raum=" in einstellungen.txt), or null.
        public static string RoomSetting() { return Settings.Load().Room; }

        // Sets or removes "Raum=". The app is stopped at this point, so it does not overwrite the file.
        // The room calibration stays, so switching back on keeps it.
        public static void SetRoom(string mic)
        {
            var s = Settings.Load();
            s.Room = mic;
            s.Save();
        }

        public static void StartApp()
        {
            Process.Start(new ProcessStartInfo(SetupPaths.InstalledExe) { UseShellExecute = true, WorkingDirectory = SetupPaths.InstallDir });
        }

        // The app creates its "Zeigen" event right at start; once it exists and the process lives, it runs.
        public static bool WaitUntilRunning(int ms)
        {
            var until = DateTime.Now.AddMilliseconds(ms);
            while (DateTime.Now < until)
            {
                EventWaitHandle ev;
                if (AppRunning && EventWaitHandle.TryOpenExisting(SetupPaths.ShowEvent, out ev)) { ev.Dispose(); return true; }
                Thread.Sleep(250);
            }
            return false;
        }

        public static void ShowCard()
        {
            EventWaitHandle ev;
            if (EventWaitHandle.TryOpenExisting(SetupPaths.ShowEvent, out ev)) { ev.Set(); ev.Dispose(); }
            else if (File.Exists(SetupPaths.InstalledExe)) StartApp();
        }

        // ---- removing ----

        public static void RemoveRegistration()
        {
            using (var k = Registry.CurrentUser.OpenSubKey(SetupPaths.RunKey, true))
            {
                string v = k == null ? null : k.GetValue(SetupPaths.AppName) as string;
                if (v != null && v.IndexOf(SetupPaths.InstalledExe, StringComparison.OrdinalIgnoreCase) >= 0)
                {
                    k.DeleteValue(SetupPaths.AppName, false);
                    // Put back what was there before the first install (a portable copy's autostart), if that exe still exists.
                    var first = Journal.Read().FirstOrDefault(e => e[0] == "reg" && e.Length > 3 && e[2] == SetupPaths.AppName);
                    if (first != null && first[3] != "-" && first[3].IndexOf(SetupPaths.InstalledExe, StringComparison.OrdinalIgnoreCase) < 0)
                    {
                        var m = Regex.Match(first[3], "^\\s*\"([^\"]+)\"");
                        string target = m.Success ? m.Groups[1].Value : first[3].Split(' ')[0];
                        if (File.Exists(target)) { k.SetValue(SetupPaths.AppName, first[3]); SetupLog.Write("Autostart restored: " + SetupLog.Anonymize(first[3])); }
                    }
                }
            }
            Registry.CurrentUser.DeleteSubKeyTree(SetupPaths.UninstallKey, false);
        }

        // Only shortcuts that point to the installed exe (a portable copy's own shortcut stays).
        public static void RemoveLinks()
        {
            var links = Journal.Read().Where(e => e[0] == "link" && e.Length > 1).Select(e => e[1])
                .Concat(new[] { SetupPaths.StartMenuLink, SetupPaths.DesktopLink }).Distinct(StringComparer.OrdinalIgnoreCase);
            foreach (var l in links)
                if (File.Exists(l) && PointsToInstalled(l)) File.Delete(l);
        }

        public static bool PointsToInstalled(string link)
        {
            try
            {
                Type t = Type.GetTypeFromProgID("WScript.Shell");
                object shell = Activator.CreateInstance(t);
                try
                {
                    object lnk = t.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { link });
                    string target = (string)lnk.GetType().InvokeMember("TargetPath", BindingFlags.GetProperty, null, lnk, null);
                    Marshal.FinalReleaseComObject(lnk);
                    return SamePath(target, SetupPaths.InstalledExe);
                }
                finally { Marshal.FinalReleaseComObject(shell); }
            }
            catch { return false; }
        }

        // Returns false if a file could only be marked for deletion at the next restart.
        public static bool RemoveFiles()
        {
            bool complete = true;
            if (!Directory.Exists(SetupPaths.InstallDir)) return true;
            foreach (string f in Directory.GetFiles(SetupPaths.InstallDir, "*", SearchOption.AllDirectories))
            {
                bool gone = false;
                for (int i = 0; i < 10 && !gone; i++)
                {
                    try { File.Delete(f); gone = true; } catch { Thread.Sleep(300); }
                }
                if (!gone) { MoveFileEx(f, null, 4 /* MOVEFILE_DELAY_UNTIL_REBOOT */); complete = false; }
            }
            try { Directory.Delete(SetupPaths.InstallDir, true); } catch { complete = false; }
            return complete;
        }

        // Keeps einstellungen.txt (calibration) unless the user asked; the install journal always goes.
        public static void RemoveData(bool settingsToo)
        {
            if (!Directory.Exists(SetupPaths.DataDir)) return;
            if (settingsToo) { SetupLog.Off = true; Directory.Delete(SetupPaths.DataDir, true); return; }
            foreach (var f in new[] { SetupPaths.JournalFile, SetupPaths.TrayMarker })
                if (File.Exists(f)) File.Delete(f);
        }

        // The temp copy used for removing deletes itself a few seconds after it closed.
        public static void DeleteSelfLater()
        {
            try
            {
                Process.Start(new ProcessStartInfo("cmd.exe", "/c ping 127.0.0.1 -n 4 >nul & del /f /q \"" + SetupPaths.Self + "\"")
                {
                    CreateNoWindow = true,
                    UseShellExecute = false,
                    WindowStyle = ProcessWindowStyle.Hidden
                });
            }
            catch { }
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern bool DeleteFile(string path);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern bool MoveFileEx(string existing, string newName, int flags);

        [DllImport("shell32.dll")]
        static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid id, uint flags, IntPtr token, out IntPtr path);
    }

    // German is the source, English is always kept in step. Starts in the system language.
    static class L
    {
        public static bool En = !System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName.Equals("de", StringComparison.OrdinalIgnoreCase);

        public static string T(string key)
        {
            string[] v;
            if (!Texts.TryGetValue(key, out v)) return key;
            return En ? v[1] : v[0];
        }

        public static string F(string key, params object[] args) { return string.Format(T(key), args); }

        static readonly Dictionary<string, string[]> Texts = new Dictionary<string, string[]>
        {
            { "name", new[] { "Kopfhörerpegel", "Headphone Level" } },
            { "tagline", new[] { "Zeigt live, wie laut deine AirPods sind.", "Shows live how loud your AirPods are." } },
            { "check_title", new[] { "Einrichten", "Set up" } },
            { "airpods_ok", new[] { "AirPods verbunden: {0}", "AirPods connected: {0}" } },
            { "airpods_off", new[] { "Gerade keine AirPods verbunden. Geht trotzdem: Das Ohr erscheint in der Taskleiste, sobald sie da sind.", "No AirPods connected right now. That's fine: the ear shows up in the taskbar as soon as they are." } },
            { "sd_ok", new[] { "Stream Deck gefunden. Das Plugin kann gleich mit.", "Stream Deck found. The plugin can come along." } },
            { "sd_have", new[] { "Stream Deck gefunden, das Plugin ist schon da ({0}).", "Stream Deck found, the plugin is already there ({0})." } },
            { "sd_old", new[] { "Stream Deck gefunden. Das Plugin ({0}) bekommt die neue Version {1}.", "Stream Deck found. The plugin ({0}) gets the new version {1}." } },
            { "sd_off", new[] { "Kein Stream Deck gefunden. Das Plugin wird übersprungen.", "No Stream Deck found. The plugin is skipped." } },
            { "running", new[] { "Kopfhörerpegel läuft gerade. Es wird kurz beendet und danach von der neuen Stelle gestartet.", "Headphone Level is running right now. It is closed for a moment and then started from its new place." } },
            { "portable_found", new[] { "Der Autostart zeigt noch auf eine andere Kopie. Er wird auf die installierte umgestellt.", "Autostart still points to another copy. It is switched to the installed one." } },
            { "happen", new[] { "Das passiert jetzt:", "Here's what will happen:" } },
            { "quick", new[] { "Schnell einrichten (empfohlen)", "Quick setup (recommended)" } },
            { "custom", new[] { "Anpassen", "Customize" } },
            { "install", new[] { "Installieren", "Install" } },
            { "apply", new[] { "Übernehmen", "Apply" } },
            { "back", new[] { "Zurück", "Back" } },
            { "portable", new[] { "Ohne Installation starten", "Run without installing" } },
            { "opt_copy", new[] { "App nach {0} kopieren", "Copy the app to {0}" } },
            { "opt_desktop", new[] { "Symbol auf dem Desktop", "Desktop icon" } },
            { "opt_start", new[] { "Eintrag im Startmenü", "Start menu entry" } },
            { "opt_start_sub", new[] { "Damit findet die Windows-Suche die App.", "So Windows search finds the app." } },
            { "opt_auto", new[] { "Mit Windows starten", "Start with Windows" } },
            { "opt_auto_sub", new[] { "Startet still, ohne Karte.", "Starts quietly, without the card." } },
            { "opt_tray", new[] { "Ohr immer in der Taskleiste zeigen", "Always show the ear in the taskbar" } },
            { "opt_tray_sub", new[] { "Statt im ^-Überlauf. Greift, sobald das Ohr das erste Mal erscheint.", "Instead of the ^ overflow. Takes effect once the ear first appears." } },
            { "opt_room", new[] { "Raumpegel übers Mikrofon", "Room level via microphone" } },
            { "opt_room_sub", new[] { "Ohne AirPods misst das Mikrofon, wie laut es im Raum ist. Windows zeigt dabei das Mikrofon-Symbol.", "Without AirPods, the microphone measures how loud the room is. Windows shows the microphone icon meanwhile." } },
            { "opt_room_mic", new[] { "Mikrofon: {0}", "Microphone: {0}" } },
            { "opt_room_next", new[] { "anderes wählen", "pick another" } },
            { "step_room", new[] { "Raumpegel einstellen", "Setting the room level" } },
            { "opt_sd", new[] { "Stream-Deck-Plugin installieren", "Install the Stream Deck plugin" } },
            { "opt_sd_sub", new[] { "Stream Deck fragt danach noch einmal nach.", "Stream Deck asks once more afterwards." } },
            { "opt_sd_off", new[] { "Kein Stream Deck gefunden.", "No Stream Deck found." } },
            { "opt_sd_have", new[] { "Ist schon installiert ({0}).", "Already installed ({0})." } },
            { "opt_apps", new[] { "Eintrag unter „Apps“ zum Ändern und Entfernen", "Entry under “Apps” for changing and removing" } },
            { "opt_startapp", new[] { "Kopfhörerpegel starten und prüfen, ob es läuft", "Start Headphone Level and check that it runs" } },
            { "step_stop", new[] { "Laufende App beenden", "Closing the running app" } },
            { "step_copy", new[] { "App kopieren", "Copying the app" } },
            { "step_start", new[] { "Eintrag im Startmenü", "Start menu entry" } },
            { "step_desktop", new[] { "Symbol auf dem Desktop", "Desktop icon" } },
            { "step_auto", new[] { "Mit Windows starten", "Start with Windows" } },
            { "step_noauto", new[] { "Autostart ausschalten", "Turning autostart off" } },
            { "step_tray", new[] { "Ohr immer in der Taskleiste", "Ear always in the taskbar" } },
            { "step_sd", new[] { "Plugin an Stream Deck übergeben", "Handing the plugin to Stream Deck" } },
            { "step_apps", new[] { "Eintrag unter „Apps“", "Entry under “Apps”" } },
            { "step_run", new[] { "Kopfhörerpegel starten", "Starting Headphone Level" } },
            { "step_check", new[] { "Prüfen, ob es läuft", "Checking that it runs" } },
            { "step_links", new[] { "Verknüpfungen entfernen", "Removing shortcuts" } },
            { "step_unreg", new[] { "Autostart und Eintrag unter „Apps“ entfernen", "Removing autostart and the “Apps” entry" } },
            { "step_rmsd", new[] { "Stream-Deck-Plugin entfernen", "Removing the Stream Deck plugin" } },
            { "step_files", new[] { "Dateien löschen", "Deleting files" } },
            { "step_data", new[] { "Einstellungen löschen", "Deleting settings" } },
            { "step_tidy", new[] { "Aufräumen", "Tidying up" } },
            { "working", new[] { "Einen Moment …", "One moment …" } },
            { "up_ver", new[] { "Version {0} läuft.", "Version {0} is up and running." } },
            { "open_folder", new[] { "Ordner öffnen", "Open folder" } },
            { "done_airpods", new[] { "Fahr mit der Maus über das Ohr in der Taskleiste, dann siehst du den Pegel.", "Hover over the ear in the taskbar to see the level." } },
            { "done_noairpods", new[] { "Das Ohr erscheint in der Taskleiste, sobald deine AirPods verbunden sind.", "The ear shows up in the taskbar as soon as your AirPods are connected." } },
            { "done_card", new[] { "Gerade siehst du kurz die Karte „Kopfhörerpegel läuft“.", "Right now you briefly see the card “Kopfhörerpegel läuft” (running)." } },
            { "done_sd", new[] { "Bestätige in Stream Deck die Installation des Plugins.", "Confirm the plugin installation in Stream Deck." } },
            { "done_settings", new[] { "Einstellungen: Rechtsklick auf das Ohr.", "Settings: right-click the ear." } },
            { "open_app", new[] { "App öffnen", "Open app" } },
            { "report", new[] { "Problem melden", "Report a problem" } },
            { "close", new[] { "Schließen", "Close" } },
            { "failed", new[] { "Das hat nicht geklappt.", "That didn't work." } },
            { "failed_sub", new[] { "Bei „{0}“: {1}", "At “{0}”: {1}" } },
            { "not_running", new[] { "Die App hat sich nicht gemeldet.", "The app did not report back." } },
            { "installed_title", new[] { "Kopfhörerpegel ist installiert", "Headphone Level is installed" } },
            { "installed_ver", new[] { "Version {0} in {1}", "Version {0} in {1}" } },
            { "update_hint", new[] { "Diese Datei bringt die neuere Version {0} mit.", "This file brings the newer version {0}." } },
            { "older_hint", new[] { "Diese Datei ist Version {0}, installiert ist schon eine neuere.", "This file is version {0}; a newer one is already installed." } },
            { "update_to", new[] { "Aktualisieren auf {0}", "Update to {0}" } },
            { "change", new[] { "Ändern", "Change" } },
            { "repair", new[] { "Reparieren", "Repair" } },
            { "remove", new[] { "Entfernen", "Remove" } },
            { "change_title", new[] { "Ändern", "Change" } },
            { "repair_sub", new[] { "Kopiert die App neu und richtet alles wieder so ein, wie es war. Gelöschte Symbole bleiben weg.", "Copies the app again and sets everything up as it was. Deleted icons stay deleted." } },
            { "remove_title", new[] { "Kopfhörerpegel entfernen?", "Remove Headphone Level?" } },
            { "remove_list", new[] { "Das wird entfernt: die App, ihre Verknüpfungen, der Autostart und der Eintrag unter „Apps“.", "This will be removed: the app, its shortcuts, autostart and the entry under “Apps”." } },
            { "rm_data", new[] { "Einstellungen auch löschen?", "Delete settings too?" } },
            { "rm_data_sub", new[] { "Kalibrierung und Logs in %LOCALAPPDATA%\\Kopfhoererpegel", "Calibration and logs in %LOCALAPPDATA%\\Kopfhoererpegel" } },
            { "rm_sd", new[] { "Stream-Deck-Plugin auch entfernen", "Also remove the Stream Deck plugin" } },
            { "rm_sd_sub", new[] { "Stream Deck startet dafür kurz neu.", "Stream Deck restarts for a moment." } },
            { "cancel", new[] { "Abbrechen", "Cancel" } },
            { "removed", new[] { "Entfernt.", "Removed." } },
            { "removed_sub", new[] { "Kopfhörerpegel ist weg. Danke fürs Ausprobieren!", "Headphone Level is gone. Thanks for trying it!" } },
            { "removed_later", new[] { "Ein paar Dateien werden beim nächsten Neustart gelöscht.", "A few files will be deleted at the next restart." } },
            { "removed_kept", new[] { "Deine Einstellungen bleiben für später erhalten.", "Your settings are kept for later." } },
            { "skipped", new[] { "übersprungen", "skipped" } },
            { "version", new[] { "Version {0}", "Version {0}" } },
            { "lang_de", new[] { "Deutsch", "Deutsch" } },
            { "lang_en", new[] { "English", "English" } },
        };
    }
}
