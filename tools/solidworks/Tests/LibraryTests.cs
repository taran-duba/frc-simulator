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
            Assert.Equal("Could not find file 'Side Plate.SLDPRT'.", Log.Scrub("Could not find file 'C:\\Users\\Alex Kim\\Team 4414\\Robot 2027\\Side Plate.SLDPRT'."));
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
    }
}
