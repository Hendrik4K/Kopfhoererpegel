using System;
using System.Globalization;
using System.IO;

namespace Kopfhoererpegel
{
    // einstellungen.txt in %LOCALAPPDATA%\Kopfhoererpegel, read by the tray app, the setup and the Stream Deck plugin
    // (this file is compiled into both exes). Lines it cannot read are skipped one by one.
    //   Kalibrierung=106           dB SPL of a full-scale signal at 100 % AirPods volume
    //   Raum=Wave 3 Mic            room level on: microphone to use while no AirPods are connected
    //   RaumKalibrierung=100       dB SPL of a full-scale signal at that microphone
    class Settings
    {
        public static readonly string Dir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Kopfhoererpegel");
        public static string FilePath { get { return Path.Combine(Dir, "einstellungen.txt"); } }

        public double Calibration = 106;
        public double RoomCalibration = Meter.DefaultRoomCalibration;
        public string Room;  // null = room level off

        public static Settings Load()
        {
            var s = new Settings();
            try
            {
                if (!File.Exists(FilePath)) return s;
                foreach (var line in File.ReadAllLines(FilePath))
                {
                    var eq = line.IndexOf('=');
                    if (eq < 0) continue;
                    var key = line.Substring(0, eq);
                    var value = line.Substring(eq + 1).Trim();
                    double d;
                    bool number = double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out d);
                    if (key == "Kalibrierung" && number) s.Calibration = d;
                    else if (key == "RaumKalibrierung" && number) s.RoomCalibration = d;
                    else if (key == "Raum" && value.Length > 0) s.Room = value;
                }
            }
            catch { }
            return s;
        }

        public void Save()
        {
            var inv = CultureInfo.InvariantCulture;
            var text = "Kalibrierung=" + Calibration.ToString(inv) + "\r\n";
            if (Room != null) text += "Raum=" + Room + "\r\n";
            // The room calibration stays when room level is switched off, so switching it back on keeps it.
            if (Room != null || RoomCalibration != Meter.DefaultRoomCalibration)
                text += "RaumKalibrierung=" + RoomCalibration.ToString(inv) + "\r\n";
            Directory.CreateDirectory(Dir);
            File.WriteAllText(FilePath, text);
        }

        public static Settings From(Meter m)
        {
            return new Settings { Calibration = m.Calibration, RoomCalibration = m.RoomCalibration, Room = m.RoomDevice };
        }

        public void ApplyTo(Meter m)
        {
            m.Calibration = Calibration;
            m.RoomCalibration = RoomCalibration;
            m.RoomDevice = Room;
        }
    }
}
