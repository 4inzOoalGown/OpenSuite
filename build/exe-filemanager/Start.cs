using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Windows.Forms;

static class Start
{
    [STAThread]
    static int Main(string[] args)
    {
        string dir = AppDomain.CurrentDomain.BaseDirectory;
        string exe = Path.Combine(dir, "app", "OpenSuite.exe");
        if (!File.Exists(exe))
        {
            MessageBox.Show("Der Ordner \"app\" fehlt neben OpenFile.exe. Bitte das ZIP vollständig entpacken.", "OpenFile", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
        var line = new StringBuilder("--solo=filemanager ");
        line.Append(Quote("--data-dir=" + Path.Combine(dir, "Daten")));
        foreach (string a in args) line.Append(' ').Append(Quote(a));
        try
        {
            Process.Start(new ProcessStartInfo(exe, line.ToString()) { UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(exe) });
            return 0;
        }
        catch (Exception e)
        {
            MessageBox.Show(e.Message, "OpenFile", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    static string Quote(string s)
    {
        if (s.Length > 0 && s.IndexOfAny(new[] { ' ', '\t', '"' }) < 0) return s;
        var b = new StringBuilder("\"");
        int slashes = 0;
        foreach (char c in s)
        {
            if (c == '\\') { slashes++; continue; }
            if (c == '"') b.Append('\\', slashes * 2 + 1).Append('"');
            else b.Append('\\', slashes).Append(c);
            slashes = 0;
        }
        b.Append('\\', slashes * 2).Append('"');
        return b.ToString();
    }
}
