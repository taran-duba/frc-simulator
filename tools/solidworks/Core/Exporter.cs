using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    /// <summary>A failure the user can act on. The exit code tells a script which one it was.</summary>
    public sealed class ExportError : Exception
    {
        public readonly int Exit;
        public ExportError(int exit, string code, string text) : base(code + ": " + text) => Exit = exit;
    }

    /// <summary>The whole export, given a running SolidWorks.</summary>
    public static class Exporter
    {
        public const string Version = "1.0.0", Extension = ".fieldlab-robot";
        public const int Ok = 0, Failed = 1, NotRunning = 2, NoAssembly = 3, Empty = 4, StepFailed = 5, NotWritten = 6, Stopped = 7, StoppedNotRestored = 8;

        const int StepAp = 75;                              // swUserPreferenceIntegerValue_e.swStepAP
        const int StepShapes = 142, Solids = 0;             // swStepExportPreference, swAcisOutputGeometryPreference_e
        const int StepSeparateFiles = 786;                  // swUserPreferenceToggle_e.swStepExportAtomicSave
        const int OutputCoordinates = 16;                   // swUserPreferenceStringValue_e.swFileSaveAsCoordinateSystem
        const int CurrentVersion = 0;                       // swSaveAsVersion_e
        const int Silent = 1, Copy = 2, NoRebuild = 8;      // swSaveAsOptions_e

        /// <summary>A null object argument, typed as one. Late binding would otherwise send an empty value, which SaveAs refuses.</summary>
        public static object Nothing = null;

        /// <summary>Exports the active assembly and returns the file written. `output` null: beside the assembly.</summary>
        public static string Run(object solidworks, string output, Action<string> say, Options options = null)
        {
            options = options ?? new Options();
            // Before anything long: a place that cannot be written is known now.
            if (output != null && Options.Unwritable(output) is string why)
                throw new ExportError(NotWritten, "E_WRITE", "--out cannot be written. " + why);
            var log = options.Log;
            var heard = say;
            // Everything the user is told is also in the log.
            say = text => { log.Add(text); heard(text); };
            dynamic /*ISldWorks*/ app = solidworks;
            // First of all, before this run can stop for any reason: STEP settings that an earlier
            // run of this SolidWorks was ended with are put back.
            var journal = Journal.For(app, options.Journal, log);
            var recovered = Journal.Recover(app, journal, log);
            if (recovered != null) say(recovered);
            options.SettingsLeft = journal != null && File.Exists(journal);
            options.Stop();
            object model = app.ActiveDoc;
            if (model == null) throw new ExportError(NoAssembly, "E_NO_ASSEMBLY", "No file is open in SolidWorks. Open the robot assembly and run this again.");
            dynamic /*IModelDoc2*/ m = model;
            string title = m.GetTitle(), path = m.GetPathName() ?? "";
            if (!Reader.IsAssembly(model)) throw new ExportError(NoAssembly, "E_NO_ASSEMBLY", "\"" + title + "\" is not an assembly. Click the robot's top assembly in SolidWorks and run this again.");
            var name = path != "" ? Path.GetFileNameWithoutExtension(path.Replace('\\', '/')) : Path.GetFileNameWithoutExtension(title);
            if (path != "") options.Folder = Path.GetDirectoryName(path);
            string revision = "";
            try { revision = (string)app.RevisionNumber(); } catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("RevisionNumber", e); }
            log.Add("SolidWorks " + (revision == "" ? "of an unknown version" : revision + Year(revision)));
            say("Exporting \"" + name + "\". Leave SolidWorks alone until this finishes.");
            if (Major(revision) is int major && major < Oldest)
                say("This SolidWorks is older than any this exporter was written for (2020). It will try; parts in a configuration that is not their active one may come out without a mass.");

            bool changed = m.GetSaveFlag();
            var notes = new Notes();
            if (recovered != null) notes.Add(recovered);
            var reader = new Reader(model, notes, say, options);
            var def = new Definition { Name = name, Exporter = "fieldlab-solidworks " + Version + " (SolidWorks " + revision + ")" };
            var work = Path.Combine(Path.GetTempPath(), "fieldlab-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(work);
            List<object> light = null;
            try
            {
                options.Stop();
                light = reader.Resolve();
                options.Stop();
                reader.ReadTree();
                reader.ReadParts(def);
                options.Stop();
                if (def.Components.Count == 0) throw new ExportError(Empty, "E_EMPTY", "SolidWorks lists no parts in this assembly. If it is open in Large Design Review or with its parts unloaded, open it again as Resolved.");
                Joints.Solve(reader.Tree, reader.ReadMates(), def, notes);
                options.Stop();

                dynamic /*IModelDocExtension*/ x = m.Extension;
                string system = "";
                try { system = x.GetUserPreferenceString(OutputCoordinates, 0); } catch (Exception e) when (!(e is OutOfMemoryException)) { }
                if (!string.IsNullOrEmpty(system))
                    notes.Add("The STEP export is set to use the coordinate system \"" + system + "\". If parts do not line up in Fieldlab, set it back to the default in SolidWorks (Save As, STEP, Options) and export again.");
                say("Writing the STEP file. This can take minutes for a whole robot...");
                var step = Path.Combine(work, "robot.step");
                Step(app, m, step, notes, log, journal, options);
                // SolidWorks cannot be stopped while it writes. Asked meanwhile, the export ends here,
                // after everything of the user's was put back.
                options.Stop();
                log.Add("STEP file written: " + new FileInfo(step).Length + " bytes.");
                // Before the file is written, so that this note is in it too.
                if (light != null && light.Count > 0 && !Reader.Restore(light)) notes.Add("Some parts that were lightweight are still loaded. Nothing in the model changed.");
                light = null;
                // What the user should know goes into the robot file, so Fieldlab can show it.
                def.Notes = notes.Lines().ToList();
                output = Save(def, output, path, name, step, say);
                options.Folder = Path.GetDirectoryName(output);
            }
            catch (Exception e)
            {
                // The notes so far often say why.
                foreach (var line in notes.Lines()) log.Add(line);
                log.Add("Stopped: " + (e is ExportError ? e.Message : e.ToString()));
                throw;
            }
            finally
            {
                if (light != null && light.Count > 0 && !Reader.Restore(light)) notes.Add("Some parts that were lightweight are still loaded. Nothing in the model changed.");
                try { Directory.Delete(work, true); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            }

            say("");
            say("Wrote " + output);
            say(def.Components.Count + " parts (" + def.Components.Count(c => c.Mass != null) + " with a mass, " + def.Components.Sum(c => c.Mass ?? 0).ToString("0.0") + " kg), " +
                def.Mates.Count(k => k.Kind != MateKind.Fastened) + " moving joints, " + def.Mates.Count(k => k.Kind == MateKind.Fastened) + " fastened, " + def.Relations.Count + " gear or belt ratios.");
            foreach (var line in notes.Lines()) say(line);
            if (!string.Equals((string)m.GetTitle(), title, StringComparison.Ordinal)) say("SolidWorks changed the window title. Your file on disk was not touched.");
            if (!changed && (bool)m.GetSaveFlag()) say("SolidWorks may ask to save the assembly when you close it. You do not have to: this program changed nothing in it.");
            return output;
        }

        /// <summary>SolidWorks counts its versions from 1995: 28 is 2020, 32 is 2024.</summary>
        const int Oldest = 28;
        static int? Major(string revision) => int.TryParse((revision ?? "").Split('.')[0], out var n) && n > 0 ? n : (int?)null;
        static string Year(string revision) => Major(revision) is int n && n >= 8 ? " (SolidWorks " + (n + 1992) + ")" : "";

        /// <summary>Several objects as one argument. Over COM each is wrapped, as `Reader.Dispatch` wraps one.</summary>
        public static Func<List<object>, object> Many = list => list.ToArray();

        /// <summary>
        /// Saves a STEP AP214 copy into the temporary folder. The Copy option leaves the open document
        /// under its own name, and Silent keeps dialogs away. AP214, solids rather than curves, and one file
        /// rather than one for each part are settings of the whole program, so they are put back afterwards.
        /// With something selected, a silent Save As may write only that (the STEP export dialog has
        /// "export selected"), so the selection is cleared for the save and made again afterwards.
        /// Settings and selection are put back whether the save works, fails or throws.
        /// </summary>
        static void Step(dynamic /*ISldWorks*/ app, dynamic /*IModelDoc2*/ model, string file, Notes notes, Log log, string journal, Options options)
        {
            int errors = 0, warnings = 0;
            bool saved;
            // A journal that is still there is one SolidWorks would not take back at the start of
            // this run. What it says is still what the user had; it is tried again at the end.
            var before = Journal.Before(journal) ?? StepSettings.Read(app);
            var ours = new StepSettings { Ap = 214, Shapes = Solids, Apart = false, HasApart = before.HasApart };
            // Written down before anything is changed, with what they are changed to.
            Journal.Write(journal, before, ours, log);
            dynamic /*IModelDocExtension*/ x = model.Extension;
            var selected = new List<object>();
            bool cleared = false, counted = false;
            try
            {
                // ISelectionMgr.GetSelectedObjectCount2 and GetSelectedObject6, mark -1: any.
                dynamic /*ISelectionMgr*/ picks = model.SelectionManager;
                int n = picks.GetSelectedObjectCount2(-1);
                counted = true;
                for (int i = 1; i <= n; i++) { object o = picks.GetSelectedObject6(i, -1); if (o != null) selected.Add(o); }
            }
            catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("SelectionManager", e); }
            try
            {
                ours.Apply(app, log);
                try { model.ClearSelection2(true); cleared = true; } catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("ClearSelection2", e); }
                saved = x.SaveAs(file, CurrentVersion, Silent | Copy | NoRebuild, Nothing, ref errors, ref warnings);
            }
            finally
            {
                // The journal goes only when SolidWorks took every setting back. Otherwise it stays
                // for the next run, and the user is told which settings to look at.
                List<string> refused = before.Apply(app, log);
                options.SettingsLeft = refused.Count > 0;
                if (refused.Count == 0) Journal.Done(journal);
                else notes.Add("SolidWorks would not take back your STEP settings: " + string.Join(", ", refused) + ". Look at them under Save As, STEP, Options. They were: " + before.Words() + ".");
                if (!cleared && (selected.Count > 0 || !counted))
                    notes.Add("SolidWorks would not clear the selection" + (counted ? " of " + selected.Count + " objects" : "") + " before the STEP file was written. If parts are missing in Fieldlab, click on empty space in SolidWorks so that nothing is selected, and export again.");
                if (cleared && selected.Count > 0)
                {
                    bool again = false;
                    // IModelDocExtension.MultiSelect2(objects, append, data).
                    try { again = (int)x.MultiSelect2(Many(selected), false, Nothing) > 0; } catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("MultiSelect2", e); }
                    if (!again) notes.Add("What you had selected in SolidWorks is no longer selected. Nothing in the model changed.");
                }
            }
            if (!saved || !File.Exists(file) || new FileInfo(file).Length == 0)
                throw new ExportError(StepFailed, "E_STEP", "SolidWorks could not write the STEP file (error " + errors + ", warning " + warnings + "). Try File, Save As, STEP AP214 by hand to see its message.");
        }

        /// <summary>The three STEP settings of the whole program that an export changes.</summary>
        sealed class StepSettings
        {
            public int Ap, Shapes;
            public bool Apart, HasApart;

            public static StepSettings Read(dynamic /*ISldWorks*/ app)
            {
                var s = new StepSettings { Ap = app.GetUserPreferenceIntegerValue(StepAp), Shapes = app.GetUserPreferenceIntegerValue(StepShapes) };
                // Not in every SolidWorks version.
                try { s.Apart = app.GetUserPreferenceToggle(StepSeparateFiles); s.HasApart = true; } catch (Exception e) when (!(e is OutOfMemoryException)) { }
                return s;
            }
            public bool Same(StepSettings o) => Ap == o.Ap && Shapes == o.Shapes && (!HasApart || !o.HasApart || Apart == o.Apart);
            /// <summary>
            /// Whether each of the three is still what the exporter set or already what the user
            /// had: SolidWorks may have taken one back and refused another.
            /// </summary>
            public bool Between(StepSettings set, StepSettings before) => (Ap == set.Ap || Ap == before.Ap) && (Shapes == set.Shapes || Shapes == before.Shapes)
                && (!HasApart || !set.HasApart || Apart == set.Apart || Apart == before.Apart);
            /// <summary>Values SolidWorks can have. Anything else in a journal is damage and is never written into SolidWorks.</summary>
            public bool Sound => (Ap == 203 || Ap == 214 || Ap == 242) && Shapes >= 0 && Shapes <= 3;
            public string Words() => "format AP" + Ap + ", geometry setting " + Shapes + (HasApart ? ", one file for each part " + (Apart ? "on" : "off") : "");
            /// <summary>Sets each of the three, each on its own, and returns the ones SolidWorks did not take.</summary>
            public List<string> Apply(dynamic /*ISldWorks*/ app, Log log)
            {
                var refused = new List<string>();
                void Set(string name, Func<bool> set, Func<bool> holds)
                {
                    bool ok = false;
                    try { ok = set() | holds(); } catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("STEP setting " + name, e); }
                    try { ok = holds(); } catch (Exception e) when (!(e is OutOfMemoryException)) { }
                    if (!ok) refused.Add(name);
                }
                Set("the format (AP" + Ap + ")", () => (bool)app.SetUserPreferenceIntegerValue(StepAp, Ap), () => (int)app.GetUserPreferenceIntegerValue(StepAp) == Ap);
                Set("the geometry setting", () => (bool)app.SetUserPreferenceIntegerValue(StepShapes, Shapes), () => (int)app.GetUserPreferenceIntegerValue(StepShapes) == Shapes);
                if (HasApart) Set("one file for each part", () => { app.SetUserPreferenceToggle(StepSeparateFiles, Apart); return true; }, () => (bool)app.GetUserPreferenceToggle(StepSeparateFiles) == Apart);
                return refused;
            }
        }

        /// <summary>
        /// The STEP settings from before an export, kept on disk while they are changed, so that a
        /// run that is ended from outside can be put right by the next. A journal belongs to one
        /// SolidWorks process: its number is in the file's name and in the file. It also holds what
        /// the exporter changed the settings to, and it is used only while each setting is still one
        /// of the two: settings the user has chosen since are the user's.
        /// </summary>
        static class Journal
        {
            const string Head = "fieldlab-solidworks step settings 1";

            /// <summary>The journal of this SolidWorks, or null when SolidWorks does not say which process it is.</summary>
            public static string For(dynamic /*ISldWorks*/ app, string path, Log log)
            {
                if (string.IsNullOrEmpty(path)) return null;
                int pid = 0;
                try { pid = (int)app.GetProcessID(); } catch (Exception e) when (!(e is OutOfMemoryException)) { log.Refused("GetProcessID", e); }
                if (pid <= 0) return null;
                return Path.Combine(Path.GetDirectoryName(path) ?? "", Path.GetFileNameWithoutExtension(path) + "-" + pid + Path.GetExtension(path));
            }
            public static void Write(string file, StepSettings before, StepSettings set, Log log)
            {
                if (file == null) return;
                string Line(StepSettings s) => s.Ap + " " + s.Shapes + " " + (s.HasApart ? (s.Apart ? "1" : "0") : "-");
                try { File.WriteAllText(file, Head + "\nbefore " + Line(before) + "\nset " + Line(set) + "\n"); }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException || e is ArgumentException || e is NotSupportedException) { log.Refused("settings journal", e); }
            }
            static StepSettings Parse(string line, string word)
            {
                var cells = (line ?? "").Trim().Split(' ');
                if (cells.Length != 4 || cells[0] != word || !int.TryParse(cells[1], out var ap) || !int.TryParse(cells[2], out var shapes)) return null;
                if (cells[3] != "0" && cells[3] != "1" && cells[3] != "-") return null;
                var s = new StepSettings { Ap = ap, Shapes = shapes, Apart = cells[3] == "1", HasApart = cells[3] != "-" };
                return s.Sound ? s : null;
            }
            /// <summary>What a sound journal says the user had, or null.</summary>
            public static StepSettings Before(string file)
            {
                try
                {
                    if (file == null || !File.Exists(file)) return null;
                    var lines = File.ReadAllText(file).Split('\n');
                    return lines.Length >= 3 && lines[0].Trim() == Head && Parse(lines[2], "set") != null ? Parse(lines[1], "before") : null;
                }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { return null; }
            }
            /// <summary>
            /// Puts back the settings an earlier run of this SolidWorks was ended with, and returns
            /// what to tell the user, or null when there was nothing to do.
            /// </summary>
            public static string Recover(dynamic /*ISldWorks*/ app, string file, Log log)
            {
                if (file == null || !File.Exists(file)) return null;
                StepSettings before = null, set = null;
                try
                {
                    var lines = File.ReadAllText(file).Split('\n');
                    if (lines.Length >= 3 && lines[0].Trim() == Head) { before = Parse(lines[1], "before"); set = Parse(lines[2], "set"); }
                }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { log.Refused("settings journal", e); return null; }
                if (before == null || set == null)
                {
                    // Damaged: never written into SolidWorks. Said once, then it is gone.
                    Done(file);
                    return "An earlier export of this SolidWorks was ended before it finished, and its note of your STEP settings cannot be read. Look at them under Save As, STEP, Options: the exporter sets AP214, solids and one file.";
                }
                var now = StepSettings.Read(app);
                if (now.Same(before) || !now.Between(set, before))
                {
                    // Changed since: those are the user's own choice now. Or nothing is left to put back.
                    log.Add("A journal of STEP settings from an earlier run was not used: the settings were changed since.");
                    Done(file);
                    return null;
                }
                List<string> refused = before.Apply(app, log);
                if (refused.Count > 0)
                    return "An earlier export was ended before it finished, and SolidWorks would not take back your STEP settings: " + string.Join(", ", refused) + ". Look at them under Save As, STEP, Options. They were: " + before.Words() + ".";
                Done(file);
                return "An earlier export was ended before it finished. Your STEP settings from before it are back: " + before.Words() + ".";
            }
            public static void Done(string file)
            {
                try { if (!string.IsNullOrEmpty(file) && File.Exists(file)) File.Delete(file); }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { }
            }
        }

        static string Save(Definition def, string output, string path, string name, string step, Action<string> say)
        {
            var file = string.Concat(name.Select(c => Path.GetInvalidFileNameChars().Contains(c) ? '_' : c)) + Extension;
            var places = output != null ? new List<string> { Path.GetFullPath(output) }
                : new[] { path == "" ? null : Path.GetDirectoryName(path), Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments) }
                    .Where(d => !string.IsNullOrEmpty(d)).Select(d => Path.Combine(d, file)).ToList();
            string why = "no folder to write to";
            foreach (var p in places)
                try { def.Write(p, step); return p; }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { why = e.Message; if (output == null) say("Could not write " + p + "."); }
            throw new ExportError(NotWritten, "E_WRITE", "The file could not be written: " + why + " Use --out to choose a place.");
        }
    }
}
