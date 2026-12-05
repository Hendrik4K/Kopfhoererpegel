using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Security.Cryptography;
using System.Text.RegularExpressions;

namespace Kopfhoererpegel
{
    // Looks for a newer release on GitHub and installs it: download the exe, compare it with the published
    // SHA-256, then let it run as a quiet setup (it stops this app, replaces it and starts it again).
    // Only called from background threads; sends nothing but a plain request with a generic user agent.
    static class Updates
    {
        const string Repo = "Hendrik4K/Kopfhoererpegel";
        const string Download = "https://github.com/" + Repo + "/releases/latest/download/";

        static WebClient Client()
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            var w = new WebClient();
            w.Headers[HttpRequestHeader.UserAgent] = "Kopfhoererpegel";
            return w;
        }

        // Version of the latest release, null if it could not be read.
        public static Version Latest()
        {
            using (var w = Client())
            {
                w.Headers[HttpRequestHeader.Accept] = "application/vnd.github+json";
                var json = w.DownloadString("https://api.github.com/repos/" + Repo + "/releases/latest");
                var m = Regex.Match(json, "\"tag_name\"\\s*:\\s*\"([^\"]+)\"");
                return m.Success ? SetupPaths.Parse(m.Groups[1].Value) : null;
            }
        }

        // Throws when the download fails or the checksum does not match.
        public static void Install()
        {
            var dir = Path.Combine(Path.GetTempPath(), "Kopfhoererpegel-Update");
            Directory.CreateDirectory(dir);
            var exe = Path.Combine(dir, "Kopfhoererpegel.exe");
            using (var w = Client())
            {
                var expected = w.DownloadString(Download + "Kopfhoererpegel.exe.sha256").Trim().TrimStart((char)0xFEFF).Split(' ', '\t')[0].ToLowerInvariant();
                w.DownloadFile(Download + "Kopfhoererpegel.exe", exe);
                string actual;
                using (var sha = SHA256.Create())
                using (var f = File.OpenRead(exe))
                    actual = BitConverter.ToString(sha.ComputeHash(f)).Replace("-", "").ToLowerInvariant();
                if (actual != expected) { try { File.Delete(exe); } catch { } throw new InvalidDataException("checksum"); }
            }
            Process.Start(new ProcessStartInfo(exe, "--quiet") { UseShellExecute = false, WorkingDirectory = dir });
        }
    }
}
