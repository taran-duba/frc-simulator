using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Xunit;
using static Fieldlab.SolidWorks.Tests.Make;
using E = Fieldlab.SolidWorks.Tests.FakeEntity;

namespace Fieldlab.SolidWorks.Tests
{
    /// <summary>A team's own part numbers, old SolidWorks versions, and the log a user can send.</summary>
    public class LibraryTests
    {
        static FakeDoc Top(params (string name, FakeDoc part)[] parts)
        {
            var top = Assembly("Team robot");
            foreach (var (name, part) in parts) top.Add(name, part, Frame.Identity);
            top.App = new FakeApp { ActiveDoc = top };
            return top;
        }
        static Definition Parts(FakeDoc top, Options options = null, Notes notes = null)
        {
            var r = new Reader(top, notes ?? new Notes(), _ => { }, options);
            var def = new Definition { Name = "Test", Exporter = "test" };
            r.Resolve(); r.ReadTree(); r.ReadParts(def);
            return def;
        }

        [Fact]
        public void The_teams_own_property_is_asked_first_and_as_solidworks_evaluates_it()
        {
            var plate = Part("Plate"); plate.Properties = 6;
            // The team keeps its number in "FRC PN". The file also has a vendor's "PartNo".
            plate.Info["|FRC PN"] = "$PRP:\"SW-File Name\"";
            plate.Evaluated["$PRP:\"SW-File Name\""] = "TM-0420";
            plate.Info["|PartNo"] = "217-1234";
            var top = Top(("Plate-1", plate));
            Assert.Equal("217-1234", Parts(top).Components[0].PartNumber);
            var ours = new Options(); ours.Numbers.Add("FRC PN");
            Assert.Equal("TM-0420", Parts(top, ours).Components[0].PartNumber);
            // The log says where numbers were looked for, so a wrong property name shows.
            Assert.Contains("1 of 1 parts have a part number, read from: FRC PN, PartNo", ours.Log.Text());
        }

        [Fact]
        public void A_property_of_the_configuration_wins_over_the_files_own()
        {
            var tube = Part("Tube"); tube.Properties = 6; tube.ActiveConfiguration = "Long";
            tube.Info["|PartNo"] = "TUBE";
            tube.Info["Long|PartNo"] = "TUBE-500";
            var top = Assembly("Team robot").Add("Tube-1", tube, Frame.Identity, p => p.Configuration = "Long");
            top.App = new FakeApp { ActiveDoc = top };
            Assert.Equal("TUBE-500", Parts(top).Components[0].PartNumber);
        }

        [Theory]
        [InlineData(5)]
        [InlineData(4)]
        [InlineData(0)]
        public void Older_solidworks_versions_still_give_the_number(int level)
        {
            var plate = Part("Plate"); plate.Properties = level;
            plate.Info["|Part Number"] = "TM-0001";
            var options = new Options();
            Assert.Equal("TM-0001", Parts(Top(("Plate-1", plate)), options).Components[0].PartNumber);
            // What this version did not have is in the log, not on the user's screen.
            if (level < 6) Assert.Contains("Calls SolidWorks did not answer", options.Log.Text());
        }

        [Fact]
        public void A_name_typed_for_the_bill_of_materials_counts_when_no_property_does()
        {
            var roller = Part("Roller"); roller.Properties = 6;
            roller.BomNames["Default"] = "TM-0420-A";
            var plain = Part("Plain"); plain.Properties = 6;
            var def = Parts(Top(("Roller-1", roller), ("Plain-1", plain)));
            Assert.Equal("TM-0420-A", def.Components[0].PartNumber);
            // A file or configuration name is not a part number.
            Assert.Null(def.Components[1].PartNumber);
        }

        [Fact]
        public void Toolbox_parts_and_a_view_only_assembly_are_said()
        {
            var screw = Part("Screw"); screw.Toolbox = 1;
            var top = Top(("Screw-1", screw), ("Screw-2", screw), ("Plate-1", Part("Plate")));
            top.HasViewOnly = true; top.ViewOnly = true;
            var notes = new Notes();
            Parts(top, null, notes);
            Assert.Contains(notes.Lines(), l => l.StartsWith("2 Toolbox parts"));
            Assert.Contains(notes.Lines(), l => l.Contains("view-only (Large Design Review)"));
            // An ordinary assembly gets neither.
            var quiet = new Notes();
            Parts(Top(("Plate-1", Part("Plate"))), null, quiet);
            Assert.Empty(quiet.Lines());
        }

        [Fact]
        public void The_settings_file_names_the_property_and_says_what_it_does_not_know()
        {
            var o = new Options();
            var odd = o.Read("# our library\r\npart-number = FRC PN\r\nPart Number=Stock No\r\ncolour = red\r\n\r\n").ToList();
            Assert.Equal(new[] { "FRC PN", "Stock No" }, o.Numbers);
            Assert.Single(odd);
            Assert.Contains("colour = red", odd[0]);
            Assert.Equal("FRC PN", o.NumberNames.First());
            Assert.Contains("PartNo", o.NumberNames);
        }

        [Fact]
        public void The_log_holds_no_folder_user_or_computer_name()
        {
            Assert.Equal("Could not find file 'Side Plate.SLDPRT'.", Log.Scrub("Could not find file 'C:\\Users\\Alex Kim\\Team 99999\\Robot 2027\\Side Plate.SLDPRT'."));
            Assert.Equal("at Robot.SLDASM", Log.Scrub("at \\\\server\\cad$\\2027\\Robot.SLDASM"));
            Assert.Equal("saved to robot.step", Log.Scrub("saved to /tmp/fieldlab-abc/robot.step"));
            Assert.Equal("ratio 3/4 and 12 m/s", Log.Scrub("ratio 3/4 and 12 m/s"));
            Assert.DoesNotContain(Environment.UserName, Log.Scrub("owner " + Environment.UserName + " said"), StringComparison.OrdinalIgnoreCase);

            // A whole export: the log says what happened, and no folder gets out even though
            // SolidWorks hands the exporter full paths everywhere.
            var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-secret-" + Guid.NewGuid().ToString("N"))).FullName;
            var top = new FakeDoc(Path.Combine(folder, "Team robot.SLDASM"));
            top.Add("Base-1", new FakeDoc(Path.Combine(folder, "parts", "Base.SLDPRT")) { Material = "6061 Alloy" }, Frame.Identity, p => p.Fixed = true)
               .Add("Loose-1", new FakeDoc(Path.Combine(folder, "parts", "Loose.SLDPRT")) { Mass = new FakeMass { Kg = 1, Rho = 1000 } }, At(0.1, 0, 0));
            top.App = new FakeApp { ActiveDoc = top };
            var options = new Options();
            var file = Exporter.Run(top.App, null, _ => { }, options);
            var text = options.Log.Text();
            Assert.Contains("SolidWorks 32.1.0 (SolidWorks 2024)", text);
            Assert.Contains("Exporting \"Team robot\"", text);
            Assert.Contains("2 parts (1 with a mass", text);
            Assert.Contains("No material in SolidWorks", text);
            Assert.Contains("STEP file written", text);
            Assert.Contains("Wrote Team robot.fieldlab-robot", text);
            Assert.DoesNotContain("fieldlab-secret", text);
            Assert.DoesNotContain(Path.GetTempPath().TrimEnd('/', '\\'), text);
            Assert.Equal(folder, options.Folder);
            Assert.True(options.Log.Write(Path.Combine(folder, "fieldlab-export-log.txt")));
            Assert.False(options.Log.Write(Path.Combine(folder, "missing", "x", "log.txt")));
            File.Delete(file);

            // A failure is in the log too, with the notes so far.
            var failing = new Options();
            top.SaveFails = true;
            Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, _ => { }, failing));
            Assert.Contains("Stopped: E_STEP", failing.Log.Text());
            Assert.DoesNotContain("fieldlab-secret", failing.Log.Text());
        }

        [Fact]
        public void An_old_solidworks_is_told_what_may_be_missing()
        {
            var top = Top(("Plate-1", Part("Plate")));
            top.PathName = Path.Combine(Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-old-" + Guid.NewGuid().ToString("N"))).FullName, "Old.SLDASM");
            // SolidWorks 2016, by its own number, without the setting for one STEP file per part.
            top.App.Revision = "24.5.0";
            top.App.NoSeparateFiles = true;
            var said = new List<string>();
            var options = new Options();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Contains(said, l => l.Contains("older than any this exporter was written for"));
            Assert.Contains("SolidWorks 24.5.0 (SolidWorks 2016)", options.Log.Text());
        }

        // ---- Review findings on the exporter.

        static string Folder(string tag) => Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-" + tag + "-" + Guid.NewGuid().ToString("N"))).FullName;
        /// <summary>A base, a lightweight pinion on a hinge, and a part nobody mated.</summary>
        static FakeDoc Small(string folder)
        {
            var top = new FakeDoc(Path.Combine(folder, "Team robot.SLDASM"));
            top.Add("Base-1", Part("Base", kg: 5), Frame.Identity, p => p.Fixed = true)
               .Add("Pinion-1", Part("Pinion", "4140 Steel", 0.1, 7850), At(0.1, 0, 0.1), p => p.State = 1)
               .Add("Loose-1", Part("Loose"), At(0.3, 0, 0));
            top.Mate("Concentric1", 1, E.Cylinder("Pinion-1", P(0.1, 0, 0.1), Y), E.Cylinder("Base-1", P(0.1, 0.1, 0.1), -Y))
               .Mate("Coincident1", 0, E.Plane("Pinion-1", P(0.1, 0, 0.1), Y), E.Plane("Base-1", P(0, 0, 0), Y));
            top.App = new FakeApp { ActiveDoc = top };
            return top;
        }
        static string Entry(string file, string name)
        {
            using (var zip = System.IO.Compression.ZipFile.OpenRead(file))
            using (var r = new StreamReader(zip.GetEntry(name).Open(), System.Text.Encoding.GetEncoding(28591))) return r.ReadToEnd();
        }

        /// <summary>E1: what the exporter was unsure of is in the robot file, where Fieldlab reads it.</summary>
        [Fact]
        public void What_the_exporter_says_goes_into_the_robot_file()
        {
            var folder = Folder("notes");
            var top = Small(folder);
            var said = new List<string>();
            var file = Exporter.Run(top.App, null, said.Add);
            var root = System.Text.Json.JsonDocument.Parse(Entry(file, "robot.json")).RootElement;
            var notes = root.GetProperty("notes").EnumerateArray().Select(n => n.GetString()).ToList();
            Assert.Contains(notes, n => n.Contains("Not connected to anything fixed by a mate"));
            Assert.Contains(notes, n => n.Trim() == "Loose-1");
            // Every note the user was told is in the file, and none holds a folder.
            foreach (var n in notes) Assert.Contains(n, said);
            Assert.All(notes, n => Assert.DoesNotContain(folder, n));
            // Parts without a part number are ordinary and are no note. A property the team named
            // that no part has is one, and it says where numbers were looked for.
            Assert.DoesNotContain(notes, n => n.Contains("part number"));
            var asked = new Options(); asked.Numbers.Add("FRC PN");
            var again = Small(Folder("notes-pn"));
            var told = new List<string>();
            Exporter.Run(again.App, null, told.Add, asked);
            Assert.Contains(told, n => n.StartsWith("No part has the property FRC PN that you gave for part numbers.") && n.Contains("0 of 3 parts have a part number, read from: FRC PN, PartNo"));
            // A part name that holds the letters of the user's or the computer's name is not altered
            // in the file: the same name is in its part list.
            var named = Small(Folder("notes-name"));
            var like = Environment.UserName.Length >= 3 ? Environment.UserName : "root";
            var odd = char.ToUpper(like[0]) + like.Substring(1) + "er plate-1";
            named.Add(odd, Part("Odd"), At(0.5, 0, 0));
            var json = Entry(Exporter.Run(named.App, null, _ => { }), "robot.json");
            Assert.Contains("    " + odd, System.Text.Json.JsonDocument.Parse(json).RootElement.GetProperty("notes").EnumerateArray().Select(n => n.GetString()));
            Assert.DoesNotContain("<name>", json);
        }

        /// <summary>E5: a selection is cleared for the save, so that all of the robot is written, and made again.</summary>
        [Fact]
        public void A_selection_is_cleared_for_the_save_and_put_back()
        {
            var top = Small(Folder("select"));
            object a = top.Components()[0], b = top.Components()[1];
            top.Selected.AddRange(new[] { a, b });
            Exporter.Run(top.App, null, _ => { });
            Assert.Equal(new[] { 0 }, top.SelectedAtSave);
            Assert.Equal(new[] { a, b }, top.Selected);
            // Put back when the save fails, too.
            top.SaveFails = true;
            Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, _ => { }));
            Assert.Equal(new[] { 0, 0 }, top.SelectedAtSave);
            Assert.Equal(new[] { a, b }, top.Selected);
            // A SolidWorks that will not clear the selection still exports, and says that parts may
            // be missing: whether it can read the selection or not.
            var old = Small(Folder("select-old")); old.NoSelectionApi = true;
            old.Selected.Add(old.Components()[0]);
            var heard = new List<string>();
            Exporter.Run(old.App, null, heard.Add);
            Assert.Equal(new[] { 1 }, old.SelectedAtSave);
            Assert.Contains(heard, l => l.StartsWith("SolidWorks would not clear the selection before the STEP file was written."));
            var stuck = Small(Folder("select-stuck")); stuck.NoClear = true;
            stuck.Selected.Add(stuck.Components()[0]);
            heard.Clear();
            Exporter.Run(stuck.App, null, heard.Add);
            Assert.Contains(heard, l => l.StartsWith("SolidWorks would not clear the selection of 1 objects"));
            // With nothing selected and the selection readable, there is nothing to say.
            var calm = Small(Folder("select-calm")); calm.NoClear = true;
            heard.Clear();
            Exporter.Run(calm.App, null, heard.Add);
            Assert.DoesNotContain(heard, l => l.Contains("clear the selection"));
        }

        /// <summary>E4: asked to stop, the exporter ends by itself and leaves SolidWorks as it found it.</summary>
        [Fact]
        public void A_cancelled_export_puts_everything_back()
        {
            var folder = Folder("cancel");
            var top = Small(folder);
            top.App.Integers[142] = 1; top.App.SeparateFiles = true;
            object picked = top.Components()[0];
            top.Selected.Add(picked);
            var options = new Options { CancelFile = Path.Combine(folder, "cancel") };
            // The user cancels while SolidWorks writes the STEP file, which is the long step.
            top.WhileSaving = () => File.WriteAllText(options.CancelFile, "");
            var e = Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, _ => { }, options));
            Assert.Equal(Exporter.Stopped, e.Exit);
            Assert.StartsWith("E_CANCELLED", e.Message);
            Assert.Equal((203, 1, true), (top.App.Integers[75], top.App.Integers[142], top.App.SeparateFiles));
            Assert.Equal(new[] { picked }, top.Selected);
            Assert.Equal(1, top.Components().Single(c => c.Name2 == "Pinion-1").State);
            // No robot file, and nothing left in the temporary folder.
            Assert.Equal(new[] { options.CancelFile }, Directory.GetFiles(folder));
            Assert.False(File.Exists(top.Saved[0]));
            Assert.Contains("Stopped: E_CANCELLED", options.Log.Text());
            // Cancelled before it started: SolidWorks is not touched at all.
            var early = Small(folder);
            Assert.Equal(Exporter.Stopped, Assert.Throws<ExportError>(() => Exporter.Run(early.App, null, _ => { }, options)).Exit);
            Assert.Equal(0, early.Resolved);
            Assert.Empty(early.SelectedAtSave);
        }

        /// <summary>E7: the STEP header in the robot file says nothing about who made it or where.</summary>
        [Fact]
        public void The_step_header_in_the_robot_file_names_nobody()
        {
            const string body = "DATA;\n#1=PRODUCT('Side (plate), v2','It''s ours','',(#2));\n#3=PERSON('Alex Kim');\nENDSEC;\nEND-ISO-10303-21;\n";
            const string head = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION (( 'STEP AP214' ),\n    '1' );\n" +
                "FILE_NAME ('C:\\\\Users\\\\Alex Kim\\\\Team 99999\\\\Robot, v2.STEP',\n    '2026-01-10T10:00:00',\n    ( 'Alex Kim', 'O''Neil (mentor)' ),\n    ( 'Team 99999' ),\n" +
                "    'SwSTEP 2.0',\n    'SolidWorks 2024',\n    'Alex Kim' );\nFILE_SCHEMA (( 'AUTOMOTIVE_DESIGN' ));\n";
            var clean = Definition.Header(head);
            Assert.DoesNotContain("Alex", clean);
            Assert.DoesNotContain("Neil", clean);
            Assert.DoesNotContain("99999", clean);
            Assert.DoesNotContain("Users", clean);
            Assert.Contains("FILE_NAME ('Robot, v2.STEP',", clean);
            Assert.Contains("'2026-01-10T10:00:00'", clean);
            Assert.Contains("'SwSTEP 2.0'", clean);
            Assert.Contains("'SolidWorks 2024'", clean);
            Assert.Contains("FILE_SCHEMA (( 'AUTOMOTIVE_DESIGN' ));", clean);
            // A header this cannot read is left alone, not broken.
            Assert.Equal("HEADER;\nFILE_NAME ('a', 'b');\n", Definition.Header("HEADER;\nFILE_NAME ('a', 'b');\n"));
            Assert.Equal("no header at all", Definition.Header("no header at all"));

            // Through a whole export: the header is cleaned and the data is the same, byte for byte.
            var top = Small(Folder("header"));
            top.StepText = head + "ENDSEC;\n" + body;
            var file = Exporter.Run(top.App, null, _ => { });
            var step = Entry(file, "robot.step");
            Assert.DoesNotContain("Alex Kim'", step.Substring(0, step.IndexOf("ENDSEC")));
            Assert.DoesNotContain("Users", step);
            Assert.EndsWith("ENDSEC;\n" + body, step);
            Assert.StartsWith("ISO-10303-21;\nHEADER;", step);
            // A file with no header section passes through unchanged.
            var plain = new MemoryStream();
            Definition.Anonymous(new MemoryStream(System.Text.Encoding.ASCII.GetBytes("ISO-10303-21;\nEND-ISO-10303-21;\n")), plain);
            Assert.Equal("ISO-10303-21;\nEND-ISO-10303-21;\n", System.Text.Encoding.ASCII.GetString(plain.ToArray()));
        }

        /// <summary>E6: a linked property that comes out empty is empty, so the next name is asked.</summary>
        [Fact]
        public void An_empty_linked_property_does_not_give_its_formula_as_the_number()
        {
            var plate = Part("Plate"); plate.Properties = 6;
            plate.Info["|PartNo"] = "$PRP:\"Number\"";
            plate.Evaluated["$PRP:\"Number\""] = "";
            plate.Info["|Part Number"] = "TM-1";
            Assert.Equal("TM-1", Parts(Top(("Plate-1", plate))).Components[0].PartNumber);
            // With nothing else to ask, it has no number. The formula is never one.
            var bare = Part("Bare"); bare.Properties = 6;
            bare.Info["|PartNo"] = "$PRP:\"Number\"";
            bare.Evaluated["$PRP:\"Number\""] = "";
            Assert.True(string.IsNullOrEmpty(Parts(Top(("Bare-1", bare))).Components[0].PartNumber));
        }

        /// <summary>E8: a place that cannot be a path is refused before the export, not after it.</summary>
        [Fact]
        public void An_out_path_that_cannot_be_one_is_refused_at_once()
        {
            // A place that is a folder, or whose folder is not there, is said before SolidWorks is asked for anything.
            var here = Folder("out-early");
            foreach (var bad in new[] { here, Path.Combine(here, "missing", "x.fieldlab-robot") })
            {
                var early = Small(Folder("out-robot"));
                var no = Assert.Throws<ExportError>(() => Exporter.Run(early.App, bad, _ => { }));
                Assert.Equal(Exporter.NotWritten, no.Exit);
                Assert.Equal(0, early.Resolved);
                Assert.Empty(early.SelectedAtSave);
            }
            Assert.Contains("It is a folder", Options.Unwritable(here));
            Assert.Contains("Its folder does not exist", Options.Unwritable(Path.Combine(here, "missing", "x.fieldlab-robot")));
            Assert.Null(Options.Unwritable(Path.Combine(here, "x.fieldlab-robot")));
            Assert.Null(Options.Usable("D:\\exports\" --no-wait"));
            Assert.Null(Options.Usable(""));
            Assert.Null(Options.Usable("  "));
            Assert.NotNull(Options.Usable(Path.Combine(Path.GetTempPath(), "a.fieldlab-robot")));
            var top = Small(Folder("out"));
            var e = Assert.Throws<ExportError>(() => Exporter.Run(top.App, "D:\\exports\" --no-wait", _ => { }));
            Assert.Equal(Exporter.NotWritten, e.Exit);
            Assert.Equal(0, top.Resolved);
            Assert.Empty(top.SelectedAtSave);
        }
    }

    public class JournalTests
    {
        static FakeDoc Robot(FakeApp app = null)
        {
            var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-journal-" + Guid.NewGuid().ToString("N"))).FullName;
            var top = new FakeDoc(Path.Combine(folder, "Team robot.SLDASM"));
            top.Add("Base-1", Part("Base", kg: 5), Frame.Identity, p => p.Fixed = true);
            top.App = app ?? new FakeApp();
            top.App.ActiveDoc = top;
            return top;
        }
        static Options Journalled(FakeDoc top) => new Options { Journal = Path.Combine(Path.GetDirectoryName(top.PathName), "journal.txt") };
        static string File_(Options o, int pid = 4242) => Path.Combine(Path.GetDirectoryName(o.Journal), "journal-" + pid + ".txt");
        static (int, int, bool) Now(FakeApp a) => (a.Integers[75], a.Integers[142], a.SeparateFiles);
        static void Set(FakeApp a, int ap, int shapes, bool apart) { a.Integers[75] = ap; a.Integers[142] = shapes; a.SeparateFiles = apart; }
        const string Killed = "fieldlab-solidworks step settings 1\nbefore 203 2 1\nset 214 0 0\n";

        /// <summary>
        /// A run that is ended from outside while SolidWorks writes the STEP file never puts the
        /// settings back. They are written down first, and the next run puts them back.
        /// </summary>
        [Fact]
        public void Settings_left_by_a_run_that_was_ended_are_put_back_by_the_next()
        {
            var top = Robot();
            Set(top.App, 203, 2, true);
            var options = Journalled(top);
            // While the STEP file is written, the settings from before are on disk, with the
            // process they belong to in the name and what they were changed to.
            string during = null;
            top.WhileSaving = () => during = File.ReadAllText(File_(options));
            Exporter.Run(top.App, null, _ => { }, options);
            Assert.Equal(Killed, during);
            Assert.False(File.Exists(File_(options)));
            Assert.Equal((203, 2, true), Now(top.App));

            // The window was closed during the save: SolidWorks keeps 214, solids, one file.
            Set(top.App, 214, 0, false);
            File.WriteAllText(File_(options), Killed);
            top.WhileSaving = null;
            var said = new List<string>();
            var file = Exporter.Run(top.App, null, said.Add, options);
            Assert.Equal((203, 2, true), Now(top.App));
            Assert.Contains(said, l => l.StartsWith("An earlier export was ended before it finished. Your STEP settings from before it are back: format AP203"));
            Assert.False(File.Exists(File_(options)));
            // The app shows what is in the robot file, so it is there too.
            using (var zip = System.IO.Compression.ZipFile.OpenRead(file))
            using (var r = new StreamReader(zip.GetEntry("robot.json").Open()))
                Assert.Contains("An earlier export was ended before it finished.", r.ReadToEnd());
        }

        /// <summary>The checkers' cases: a journal is used only for the SolidWorks and the settings it belongs to.</summary>
        [Fact]
        public void A_journal_is_used_only_while_solidworks_still_has_the_exporters_settings()
        {
            // The user chose other settings after the run was ended: those stand.
            var top = Robot();
            var options = Journalled(top);
            Set(top.App, 242, 1, false);
            File.WriteAllText(File_(options), Killed);
            var said = new List<string>();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Equal((242, 1, false), Now(top.App));
            Assert.DoesNotContain(said, l => l.Contains("earlier export"));
            Assert.False(File.Exists(File_(options)));

            // Another SolidWorks: its export neither uses nor removes the first one's journal, and
            // the first one is put right by its own next run.
            var a = Robot();
            var shared = Journalled(a);
            Set(a.App, 214, 0, false);
            File.WriteAllText(File_(shared), Killed);
            var b = Robot(new FakeApp { ProcessId = 777 });
            Set(b.App, 242, 1, false);
            Exporter.Run(b.App, null, _ => { }, new Options { Journal = shared.Journal });
            Assert.Equal((242, 1, false), Now(b.App));
            Assert.True(File.Exists(File_(shared)));
            Assert.False(File.Exists(File_(shared, 777)));
            Exporter.Run(a.App, null, _ => { }, shared);
            Assert.Equal((203, 2, true), Now(a.App));

            // A SolidWorks that does not say which process it is gets no journal at all.
            var old = Robot(new FakeApp { NoProcessId = true });
            var none = Journalled(old);
            old.WhileSaving = () => Assert.Empty(Directory.GetFiles(Path.GetDirectoryName(none.Journal), "journal*"));
            Exporter.Run(old.App, null, _ => { }, none);
        }

        /// <summary>A damaged journal is never written into SolidWorks, even when it holds numbers.</summary>
        [Theory]
        [InlineData("fieldlab-solidworks step settings 1\nbefore 999 7 5\nset 214 0 0\n")]
        [InlineData("fieldlab-solidworks step settings 1\nbefore -1 0 0\nset 214 0 0\n")]
        [InlineData("fieldlab-solidworks step settings 1\nbefore 203 2\n")]
        [InlineData("203 2 1")]
        [InlineData("")]
        public void A_damaged_journal_is_said_and_not_used(string text)
        {
            var top = Robot();
            var options = Journalled(top);
            Set(top.App, 214, 0, false);
            File.WriteAllText(File_(options), text);
            var said = new List<string>();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Equal((214, 0, false), Now(top.App));
            Assert.Contains(said, l => l.Contains("its note of your STEP settings cannot be read") && l.Contains("Save As, STEP, Options"));
            Assert.False(File.Exists(File_(options)));
        }

        /// <summary>When SolidWorks will not take a setting back, the journal stays and the user is told.</summary>
        [Theory]
        [InlineData(75, "the format (AP203)")]
        [InlineData(142, "the geometry setting")]
        public void A_refused_restore_keeps_the_journal_and_says_so(int setting, string name)
        {
            // At the end of an ordinary export. The other settings are still put back.
            var top = Robot();
            var options = Journalled(top);
            Set(top.App, 203, 2, true);
            top.WhileSaving = () => top.App.Refuses.Add(setting);
            var said = new List<string>();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Equal(setting == 75 ? (214, 2, true) : (203, 0, true), Now(top.App));
            Assert.True(File.Exists(File_(options)));
            Assert.Contains(said, l => l.StartsWith("SolidWorks would not take back your STEP settings: " + name + ".") && l.Contains("They were: format AP203"));
            // At the next run, while SolidWorks still refuses: one setting is the exporter's and two are the user's.
            top.WhileSaving = null;
            said.Clear();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Contains(said, l => l.StartsWith("An earlier export was ended before it finished, and SolidWorks would not take back your STEP settings: " + name + "."));
            Assert.True(File.Exists(File_(options)));
            // And once it takes the setting again.
            top.App.Refuses.Clear();
            said.Clear();
            Exporter.Run(top.App, null, said.Add, options);
            Assert.Contains(said, l => l.StartsWith("An earlier export was ended before it finished. Your STEP settings from before it are back"));
            Assert.Equal((203, 2, true), Now(top.App));
            Assert.False(File.Exists(File_(options)));
        }

        /// <summary>A run that stops before the STEP step still puts an earlier run's settings back first.</summary>
        [Fact]
        public void A_run_that_is_cancelled_at_once_still_recovers()
        {
            var top = Robot();
            var options = Journalled(top);
            options.CancelFile = Path.Combine(Path.GetDirectoryName(top.PathName), "cancel");
            File.WriteAllText(options.CancelFile, "");
            Set(top.App, 214, 0, false);
            File.WriteAllText(File_(options), Killed);
            var said = new List<string>();
            var e = Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, said.Add, options));
            Assert.Equal(Exporter.Stopped, e.Exit);
            Assert.Equal((203, 2, true), Now(top.App));
            Assert.Contains(said, l => l.StartsWith("An earlier export was ended before it finished. Your STEP settings from before it are back"));
            Assert.EndsWith("your SolidWorks settings are as they were.", e.Message);
            // When SolidWorks will not take them back, a cancelled run does not say they are.
            Set(top.App, 214, 0, false);
            File.WriteAllText(File_(options), Killed);
            top.App.Refuses.Add(75);
            e = Assert.Throws<ExportError>(() => Exporter.Run(top.App, null, _ => { }, options));
            Assert.Equal(Exporter.StoppedNotRestored, e.Exit);
            Assert.Contains("could not be put back after an earlier export", e.Message);
            Assert.DoesNotContain("as they were", e.Message);
        }
    }

    public class PatternTests
    {
        /// <summary>E2: in a rigid subassembly with a moving joint, a part without mates is named.</summary>
        [Fact]
        public void An_unmated_part_in_a_rigid_subassembly_that_moves_is_named()
        {
            FakeDoc Arm(bool hinged)
            {
                var a = Assembly("Arm assy");
                a.Add("Frame-1", Part("Frame"), Frame.Identity, p => p.Fixed = true).Add("ArmPlate-1", Part("ArmPlate"), At(0.1, 0, 0))
                    .Add("Roller-1", Part("Roller"), At(0.3, 0, 0)).Add("Roller-2", Part("Roller"), At(0.4, 0, 0));
                a.Mate("Lock1", 16, E.Point("Roller-1", O), E.Point("ArmPlate-1", O));
                if (hinged)
                    a.Mate("Pivot", 1, E.Cylinder("ArmPlate-1", P(0.1, 0, 0), Y), E.Cylinder("Frame-1", P(0.1, 0, 0), Y))
                        .Mate("Face", 0, E.Plane("ArmPlate-1", P(0.1, 0, 0), Y), E.Plane("Frame-1", P(0, 0, 0), Y));
                else a.Mate("Lock2", 16, E.Point("ArmPlate-1", O), E.Point("Frame-1", O));
                return a;
            }
            (Definition, Notes) Export(bool hinged)
            {
                var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Arm assy-1", Arm(hinged), Frame.Identity);
                top.Mate("Hold", 16, E.Point("Arm assy-1/Frame-1", O), E.Point("Base-1", O));
                top.App = new FakeApp { ActiveDoc = top };
                var notes = new Notes();
                var r = new Reader(top, notes, _ => { }, new Options());
                var def = new Definition { Name = "Test", Exporter = "test" };
                r.Resolve(); r.ReadTree(); r.ReadParts(def);
                Joints.Solve(r.Tree, r.ReadMates(), def, notes);
                return (def, notes);
            }
            var (def, said) = Export(true);
            Assert.Contains(def.Mates, m => m.Kind == MateKind.Revolute);
            Assert.True(said.Has("Not mated inside a subassembly that has moving joints"));
            Assert.Equal(new[] { "Arm assy-1/Roller-2" }, said.Names("Not mated inside a subassembly that has moving joints"));
            // Where nothing in the subassembly moves, there is nothing to warn about.
            Assert.False(Export(false).Item2.Has("Not mated inside a subassembly that has moving joints"));

            // The checkers' layouts: the hinge is one and two subassemblies further down than the
            // part nobody mated.
            (Definition, Notes) Nested(int deep)
            {
                var pivot = Assembly("Pivot assy");
                pivot.Add("Frame-1", Part("Frame"), Frame.Identity, p => p.Fixed = true).Add("ArmPlate-1", Part("ArmPlate"), At(0.1, 0, 0));
                pivot.Mate("Pivot", 1, E.Cylinder("ArmPlate-1", P(0.1, 0, 0), Y), E.Cylinder("Frame-1", P(0.1, 0, 0), Y))
                    .Mate("Face", 0, E.Plane("ArmPlate-1", P(0.1, 0, 0), Y), E.Plane("Frame-1", P(0, 0, 0), Y));
                var inner = pivot; var path = "Pivot assy-1";
                for (int k = 1; k < deep; k++)
                {
                    var mid = Assembly("Mid assy" + k);
                    mid.Add(path.Split('/')[0], inner, Frame.Identity, p => p.Fixed = true);
                    inner = mid; path = "Mid assy" + k + "-1/" + path;
                }
                var intake = Assembly("Intake assy");
                intake.Add(deep == 1 ? "Pivot assy-1" : "Mid assy" + (deep - 1) + "-1", inner, Frame.Identity, p => p.Fixed = true)
                    .Add("Roller-1", Part("Roller"), At(0.3, 0, 0)).Add("Roller-2", Part("Roller"), At(0.4, 0, 0));
                var inside = (deep == 1 ? "" : string.Join("/", Enumerable.Range(1, deep - 1).Reverse().Select(k => "Mid assy" + k + "-1")) + "/") + "Pivot assy-1";
                intake.Mate("Lock1", 16, E.Point("Roller-1", O), E.Point(inside + "/ArmPlate-1", O));
                var top = Assembly("top").Add("Base-1", Part("Base"), Frame.Identity, p => p.Fixed = true).Add("Intake assy-1", intake, Frame.Identity);
                top.Mate("Hold", 16, E.Point("Intake assy-1/" + inside + "/Frame-1", O), E.Point("Base-1", O));
                top.App = new FakeApp { ActiveDoc = top };
                var notes = new Notes();
                var r = new Reader(top, notes, _ => { }, new Options());
                var def = new Definition { Name = "Test", Exporter = "test" };
                r.Resolve(); r.ReadTree(); r.ReadParts(def);
                Joints.Solve(r.Tree, r.ReadMates(), def, notes);
                return (def, notes);
            }
            foreach (var deep in new[] { 1, 2 })
            {
                var (nested, told) = Nested(deep);
                Assert.Contains(nested.Mates, m => m.Kind == MateKind.Revolute);
                Assert.Equal(new[] { "Intake assy-1/Roller-2" }, told.Names("Not mated inside a subassembly that has moving joints"));
            }
        }
    }
}
