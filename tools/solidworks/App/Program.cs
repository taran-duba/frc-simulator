using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;

namespace Fieldlab.SolidWorks
{
    static class Program
    {
        const string Help = "Usage: fieldlab-solidworks [--out FILE.fieldlab-robot] [--part-number PROPERTY] [--log FILE] [--cancel FILE] [--no-wait]\n" +
            "Reads the assembly that is open in SolidWorks and writes a robot file for Fieldlab beside it.\n" +
            "--part-number names the custom property your team keeps its part number in. It can be given more than once,\n" +
            "or written into " + Settings + " beside this program as a line: part-number = Our Part No\n" +
            "A log of what it did, without folder names, is written beside the robot file as " + LogName + ".\n" +
            "It never saves or changes your model and never uses the network.\n" +
            "--cancel names a file: when it appears, the export stops at the next step and puts SolidWorks back as it was.\n" +
            "Exit codes: 0 written, 1 unexpected failure or wrong arguments, 2 SolidWorks is not running, 3 no assembly is open,\n" +
            "4 the assembly is empty, 5 the STEP file could not be written, 6 the robot file could not be written, 7 cancelled,\n" +
            "8 cancelled and SolidWorks would not take your STEP settings back.";

        const string Settings = "fieldlab-solidworks.txt", LogName = "fieldlab-export-log.txt";

        // SolidWorks is an apartment-threaded server: calls and its "busy" answers need this thread to be one too.
        [STAThread]
        static int Main(string[] args)
        {
            Console.OutputEncoding = System.Text.Encoding.UTF8;
            string output = null, logFile = null;
            var options = new Options();
            bool wait = !Console.IsInputRedirected && !Console.IsOutputRedirected;
            int code;
            Console.WriteLine("Fieldlab SolidWorks exporter " + Exporter.Version);
            for (int i = 0; i < args.Length; i++)
            {
                if (args[i] == "--no-wait") wait = false;
                else if (args[i] == "--out" && i + 1 < args.Length) output = args[++i];
                else if (args[i] == "--log" && i + 1 < args.Length) logFile = args[++i];
                else if (args[i] == "--part-number" && i + 1 < args.Length) options.Numbers.Add(args[++i]);
                else if (args[i] == "--cancel" && i + 1 < args.Length) options.CancelFile = args[++i];
                else { Console.WriteLine(Help); return new[] { "--help", "-h", "/?" }.Contains(args[i]) ? Exporter.Ok : Exporter.Failed; }
            }
            // A path that cannot be one is said now, not after minutes of export. In cmd, a backslash
            // before the closing quote swallows the quote and the options after it.
            if (output != null)
            {
                var full = Options.Usable(output);
                if (Options.Unwritable(output) is string why)
                {
                    Console.WriteLine("E_WRITE: --out cannot be written: " + Log.Scrub(output));
                    Console.WriteLine(why);
                    if (wait) { Console.WriteLine(); Console.WriteLine("Press Enter to close."); Console.ReadLine(); }
                    return Exporter.NotWritten;
                }
                output = full;
            }
            try
            {
                // Settings a team keeps beside the program, so that nobody has to open a terminal.
                var settings = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, Settings);
                if (File.Exists(settings)) foreach (var odd in options.Read(File.ReadAllText(settings))) Console.WriteLine(odd);
                if (options.Numbers.Count > 0) Console.WriteLine("Part numbers are read from: " + string.Join(", ", options.Numbers) + ".");
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { Console.WriteLine("The settings file " + Settings + " could not be read."); }
            // Ctrl+C and Ctrl+Break ask the export to stop at its next step, as --cancel does, so that
            // SolidWorks gets its settings back. Closing the window cannot be held off for the
            // minutes a STEP save takes: the settings are written down first, and the next run puts
            // them back (Options.Journal).
            bool ownCancel = string.IsNullOrEmpty(options.CancelFile);
            if (ownCancel) options.CancelFile = Path.Combine(Path.GetTempPath(), "fieldlab-solidworks-cancel-" + Guid.NewGuid().ToString("N"));
            var cancel = options.CancelFile;
            Console.CancelKeyPress += (_, e) =>
            {
                e.Cancel = true;
                try { File.WriteAllText(cancel, ""); } catch (IOException) { } catch (UnauthorizedAccessException) { }
                Console.WriteLine("Stopping at the next step. SolidWorks cannot be interrupted while it writes the STEP file.");
            };
            try { code = Run(output, options); }
            catch (ExportError e) { Console.WriteLine(); Console.WriteLine(e.Message); code = e.Exit; }
            catch (Exception e)
            {
                Console.WriteLine();
                Console.WriteLine("E_UNEXPECTED: The export stopped. Nothing in your model was changed. Please send us " + LogName + ".");
                Console.WriteLine(Log.Scrub(e.ToString()));
                options.Log.Add("Unexpected: " + e);
                code = Exporter.Failed;
            }
            if (ownCancel) try { File.Delete(cancel); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            options.Log.Add("Exit code " + code + ".");
            // Beside the robot file, or the assembly, or where --out pointed; the Desktop when none of those can be written.
            var places = new[] { logFile, At(options.Folder), At(output == null ? null : Path.GetDirectoryName(output)), At(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory)) };
            var written = places.Where(p => !string.IsNullOrEmpty(p)).FirstOrDefault(p => options.Log.Write(p));
            if (written != null && code != Exporter.Ok) Console.WriteLine("What it did is in " + written + ". That file holds no folder names. Send it to us if you want help.");
            if (wait) { Console.WriteLine(); Console.WriteLine("Press Enter to close."); Console.ReadLine(); }
            return code;
        }

        static string At(string folder) => string.IsNullOrEmpty(folder) ? null : Path.Combine(folder, LogName);

        static int Run(string output, Options options)
        {
            object app;
            try { app = Marshal.GetActiveObject("SldWorks.Application"); }
            catch (COMException)
            {
                throw new ExportError(Exporter.NotRunning, "E_NO_SOLIDWORKS",
                    "SolidWorks was not found. Start SolidWorks, open the robot assembly, then run this again. " +
                    "If SolidWorks is running as administrator, run this as administrator too, or start both normally.");
            }
            Exporter.Nothing = new DispatchWrapper(null);
            Reader.Dispatch = o => new[] { new DispatchWrapper(o) };
            Exporter.Many = list => list.Select(o => new DispatchWrapper(o)).ToArray();
            using (new Patience()) Exporter.Run(app, output, Console.WriteLine, options);
            return Exporter.Ok;
        }
    }

    /// <summary>
    /// Waits when SolidWorks is busy (rebuilding, or showing a dialog) instead of failing with
    /// RPC_E_CALL_REJECTED: the standard COM message filter.
    /// </summary>
    sealed class Patience : IDisposable, Patience.IOleMessageFilter
    {
        [ComImport, Guid("00000016-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        internal interface IOleMessageFilter
        {
            [PreserveSig] int HandleInComingCall(int callType, IntPtr caller, int ticks, IntPtr info);
            [PreserveSig] int RetryRejectedCall(IntPtr callee, int ticks, int rejectType);
            [PreserveSig] int MessagePending(IntPtr callee, int ticks, int pendingType);
        }
        [DllImport("ole32.dll")] static extern int CoRegisterMessageFilter(IOleMessageFilter filter, out IOleMessageFilter old);

        bool said;
        public Patience() => CoRegisterMessageFilter(this, out _);
        public void Dispose() => CoRegisterMessageFilter(null, out _);
        public int HandleInComingCall(int callType, IntPtr caller, int ticks, IntPtr info) => 0; // SERVERCALL_ISHANDLED
        public int RetryRejectedCall(IntPtr callee, int ticks, int rejectType)
        {
            if (rejectType != 2) return -1; // only SERVERCALL_RETRYLATER is worth another try
            if (ticks > 10000 && !said) { said = true; Console.WriteLine("SolidWorks is busy. If it shows a message, answer it and this will go on."); }
            return ticks > 600000 ? -1 : 250; // ms until the next try; give up after ten minutes
        }
        public int MessagePending(IntPtr callee, int ticks, int pendingType) => 2; // PENDINGMSG_WAITDEFPROCESS
    }
}
