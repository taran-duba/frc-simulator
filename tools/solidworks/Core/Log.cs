using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace Fieldlab.SolidWorks
{
    /// <summary>What the user may set before an export.</summary>
    public sealed class Options
    {
        /// <summary>Custom properties a team keeps its part number in, most wanted first.</summary>
        public static readonly string[] UsualNumbers = { "PartNo", "Part Number", "PartNumber", "Part No", "Part No.", "Number" };
        /// <summary>The team's own property names. They are asked before the usual ones.</summary>
        public List<string> Numbers = new List<string>();
        public Log Log = new Log();
        /// <summary>Where the log belongs when nobody said: the folder the robot file went to, once known.</summary>
        public string Folder;

        public IEnumerable<string> NumberNames => Numbers.Concat(UsualNumbers).Distinct(StringComparer.OrdinalIgnoreCase);

        /// <summary>A file whose appearing asks the export to stop. Fieldlab makes it when the user cancels.</summary>
        public string CancelFile;
        /// <summary>
        /// Ends the export when it was asked to stop. It is called between steps and throws, so that
        /// every `finally` runs and SolidWorks gets its settings, its selection and its lightweight
        /// parts back. Ending the process from outside would skip all of that.
        /// </summary>
        public void Stop()
        {
            if (!string.IsNullOrEmpty(CancelFile) && File.Exists(CancelFile))
                throw new ExportError(SettingsLeft ? Exporter.StoppedNotRestored : Exporter.Stopped, "E_CANCELLED", SettingsLeft
                    ? "Stopped because it was cancelled. Nothing in your model was changed. Your STEP settings in SolidWorks could not be put back after an earlier export: look at them under Save As, STEP, Options."
                    : "Stopped because it was cancelled. Nothing in your model was changed, and your SolidWorks settings are as they were.");
        }
        /// <summary>Whether STEP settings of an earlier export are still waiting to be put back. The exporter sets it.</summary>
        public bool SettingsLeft;
        /// <summary>
        /// Why nothing can be written at this place, or null when it can: its folder is there and
        /// the place is not itself a folder. Asked before the export, which takes minutes.
        /// </summary>
        public static string Unwritable(string path)
        {
            var full = Usable(path);
            if (full == null) return "It is not a path that can be written. A backslash just before the closing quote swallows the quote: leave it out.";
            if (Directory.Exists(full)) return "It is a folder. Give the name of the file to write, ending in .fieldlab-robot.";
            var folder = Path.GetDirectoryName(full);
            if (string.IsNullOrEmpty(folder) || !Directory.Exists(folder)) return "Its folder does not exist. Make the folder first, or choose another place.";
            return null;
        }
        /// <summary>
        /// Where the STEP settings of SolidWorks are written down while they are changed. A run that
        /// is ended from outside, by closing its window, never gets to put them back; the next run
        /// finds this file and does.
        /// </summary>
        public string Journal = Path.Combine(Path.GetTempPath(), "fieldlab-solidworks-step-settings.txt");
        /// <summary>The full form of a path the user gave, or null when it cannot be one.</summary>
        public static string Usable(string path)
        {
            if (string.IsNullOrWhiteSpace(path) || path.IndexOfAny(new[] { '"', '<', '>', '|', '*', '?' }) >= 0) return null;
            try { return Path.GetFullPath(path); }
            catch (Exception e) when (e is ArgumentException || e is NotSupportedException || e is PathTooLongException || e is System.Security.SecurityException) { return null; }
        }

        /// <summary>
        /// Reads a settings file: lines of `part-number = Name of our property`. Lines that start
        /// with # and lines it does not know are passed over, and said, so a typo is not silent.
        /// </summary>
        public IEnumerable<string> Read(string text)
        {
            foreach (var raw in text.Split('\n'))
            {
                var line = raw.Trim();
                if (line == "" || line.StartsWith("#")) continue;
                int eq = line.IndexOf('=');
                var key = eq < 0 ? "" : line.Substring(0, eq).Trim().ToLowerInvariant().Replace('_', '-').Replace(' ', '-');
                var value = eq < 0 ? "" : line.Substring(eq + 1).Trim();
                if (key == "part-number" && value != "") Numbers.Add(value);
                else yield return "The settings file has a line this program does not know: " + line;
            }
        }
    }

    /// <summary>
    /// What the export did, for the person who has to find out why it went wrong on a computer they
    /// cannot see. It holds times, counts, SolidWorks' version and the calls SolidWorks refused. It
    /// holds no folder names, no user name and no computer name: a path is cut down to its last
    /// part before it is written.
    /// </summary>
    public sealed class Log
    {
        readonly List<string> lines = new List<string>();
        readonly Dictionary<string, int> refused = new Dictionary<string, int>();
        readonly Stopwatch clock = Stopwatch.StartNew();

        public void Add(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            lock (lines) lines.Add(clock.Elapsed.TotalSeconds.ToString("0.0").PadLeft(7) + " s  " + Scrub(text));
        }
        /// <summary>A call into SolidWorks that threw. Counted by where and what, so 2,000 parts are one line.</summary>
        public void Refused(string where, Exception e)
        {
            var key = where + ": " + e.GetType().Name + (e.HResult != 0 ? " 0x" + e.HResult.ToString("X8") : "");
            lock (lines) { refused.TryGetValue(key, out var n); refused[key] = n + 1; }
        }

        static readonly Regex Windows = new Regex(@"(?:[A-Za-z]:[\\/]|\\\\)[^""<>|*?\r\n]*", RegexOptions.Compiled);
        static readonly Regex Unix = new Regex(@"(?<![\w.])/(?:[^/\s""']+/)+", RegexOptions.Compiled);
        /// <summary>
        /// The text with every path cut down to its last part and nothing else touched. For what goes
        /// into the robot file: a part there keeps its own name, even one that holds the letters of
        /// the user's name, because the same name is in the file's part list anyway.
        /// </summary>
        public static string Paths(string text)
        {
            if (string.IsNullOrEmpty(text)) return "";
            text = Windows.Replace(text, m => m.Value.Substring(m.Value.LastIndexOfAny(new[] { '\\', '/' }) + 1));
            return Unix.Replace(text, "");
        }
        /// <summary>The text with every path cut down to its last part, and the names of the user and the computer gone.</summary>
        public static string Scrub(string text)
        {
            if (string.IsNullOrEmpty(text)) return "";
            text = Paths(text);
            foreach (var name in new[] { Environment.UserName, Environment.MachineName })
                if (!string.IsNullOrEmpty(name) && name.Length >= 3) text = Regex.Replace(text, Regex.Escape(name), "<name>", RegexOptions.IgnoreCase);
            return text;
        }

        public string Text()
        {
            var b = new StringBuilder();
            b.AppendLine("Fieldlab SolidWorks exporter " + Exporter.Version + " log");
            b.AppendLine("This file holds no folder names, user name or computer name. Send it as it is.");
            b.AppendLine("Windows " + Scrub(Environment.OSVersion.VersionString) + ", .NET " + Environment.Version + (Environment.Is64BitProcess ? ", 64 bit" : ", 32 bit"));
            b.AppendLine();
            lock (lines)
            {
                foreach (var l in lines) b.AppendLine(l);
                if (refused.Count > 0)
                {
                    b.AppendLine();
                    b.AppendLine("Calls SolidWorks did not answer (the export went on without them):");
                    foreach (var r in refused.OrderByDescending(r => r.Value)) b.AppendLine("  " + r.Value + " x " + r.Key);
                }
            }
            return b.ToString();
        }
        /// <summary>Writes the log. False when the place cannot be written; that is never worth failing an export for.</summary>
        public bool Write(string file)
        {
            try { File.WriteAllText(file, Text(), new UTF8Encoding(false)); return true; }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException || e is ArgumentException || e is NotSupportedException) { return false; }
        }
    }
}
