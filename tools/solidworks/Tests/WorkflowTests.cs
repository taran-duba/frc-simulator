using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text.Json;
using Xunit;
using static Fieldlab.SolidWorks.Tests.Make;
using E = Fieldlab.SolidWorks.Tests.FakeEntity;

namespace Fieldlab.SolidWorks.Tests
{
    /// <summary>
    /// The made-up team robot of tests/workflow_robot.py, in two revisions, through the whole
    /// exporter against the stand-in for SolidWorks. What it writes is the fixture that
    /// tests/workflow.rs imports together with the STEP file of the same robot.
    /// </summary>
    public class WorkflowTests
    {
        static string Repository() { var d = AppContext.BaseDirectory; while (!File.Exists(Path.Combine(d, "Cargo.toml"))) d = Path.GetDirectoryName(d) ?? throw new DirectoryNotFoundException(); return d; }
        static V Vec(JsonElement e) => new V(e[0].GetDouble(), e[1].GetDouble(), e[2].GetDouble());
        static string Id(JsonElement path) => string.Join("/", path.EnumerateArray().Select(p => p.GetString()));
        static Frame Placed(JsonElement c)
        {
            var q = c.GetProperty("rotation").EnumerateArray().Select(v => v.GetDouble()).ToArray();
            double x = q[0], y = q[1], z = q[2], w = q[3];
            return new Frame(
                new V(1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)),
                new V(2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)),
                new V(2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)),
                Vec(c.GetProperty("position")));
        }
        static Frame Back(Frame f) => new Frame(new V(f.X.X, f.Y.X, f.Z.X), new V(f.X.Y, f.Y.Y, f.Z.Y), new V(f.X.Z, f.Y.Z, f.Z.Z), O);

        /// <summary>The robot as SolidWorks would hold it: files with their properties, placed, and mated.</summary>
        static FakeDoc Build(JsonElement spec, string folder)
        {
            var top = new FakeDoc(Path.Combine(folder, spec.GetProperty("name").GetString() + ".SLDASM"));
            var property = spec.GetProperty("property").GetString();
            var flexible = spec.GetProperty("flexible").EnumerateArray().Select(f => f.GetString()).ToHashSet();
            var files = new Dictionary<string, FakeDoc>();
            var subs = new Dictionary<string, FakeDoc>();
            foreach (var c in spec.GetProperty("components").EnumerateArray())
            {
                var path = c.GetProperty("path").EnumerateArray().Select(p => p.GetString()).ToArray();
                var name = c.GetProperty("name").GetString();
                var at = Placed(c);
                if (!files.TryGetValue(name, out var file))
                {
                    // One file for every copy of a part, in the team's library folder, on SolidWorks 2024.
                    file = files[name] = new FakeDoc("L:\\Team Library\\" + name + ".SLDPRT") { Properties = 6 };
                    if (c.TryGetProperty("number", out var n) && n.ValueKind == JsonValueKind.String) file.Info["|" + property] = n.GetString();
                    if (c.TryGetProperty("material", out var m))
                    {
                        // A part's own mass properties are in its own frame.
                        file.Material = m.GetString();
                        var tensor = c.GetProperty("inertia").EnumerateArray().Select(v => v.GetDouble()).ToArray();
                        file.Mass = new FakeMass { Kg = c.GetProperty("mass").GetDouble(), Rho = 2700, Centre = at.MoveBack(Vec(c.GetProperty("com"))), Tensor = Back(at).TurnTensor(tensor) };
                    }
                    else file.Mass = new FakeMass { Kg = 1, Rho = 1000 }; // no material: SolidWorks assumes water
                }
                var owner = top;
                if (path.Length == 2)
                {
                    if (!subs.TryGetValue(path[0], out owner))
                    {
                        owner = subs[path[0]] = new FakeDoc("L:\\Team Library\\" + path[0].Substring(0, path[0].LastIndexOf('-')) + ".SLDASM");
                        bool bends = flexible.Contains(path[0]);
                        top.Add(path[0], owner, Frame.Identity, p => p.Flexible = bends);
                    }
                }
                bool fix = c.GetProperty("fixed").GetBoolean();
                owner.Add(path[path.Length - 1], file, at, p => p.Fixed = fix);
            }
            var mates = spec.GetProperty("mates").EnumerateArray().ToList();
            // SolidWorks names a mate by its kind and a running number, whatever it joins.
            var count = new Dictionary<string, int>();
            string Next(string kind) { count.TryGetValue(kind, out var n); count[kind] = n + 1; return kind + (n + 1); }
            foreach (var m in mates)
            {
                string a = Id(m.GetProperty("a")), b = Id(m.GetProperty("b"));
                V origin = Vec(m.GetProperty("origin")), axis = Vec(m.GetProperty("axis"));
                var (u, v) = V.Across(axis);
                switch (m.GetProperty("kind").GetString())
                {
                    case "Revolute":
                        top.Mate(Next("Concentric"), 1, E.Cylinder(a, origin, axis), E.Cylinder(b, origin, axis)).Mate(Next("Coincident"), 0, E.Plane(a, origin, axis), E.Plane(b, origin, axis));
                        break;
                    case "Slider":
                        var limits = m.GetProperty("limits").EnumerateArray().Select(x => x.GetDouble()).ToArray();
                        const double away = 0.5;
                        top.Mate(Next("Coincident"), 0, E.Plane(a, origin, u), E.Plane(b, origin, u)).Mate(Next("Coincident"), 0, E.Plane(a, origin, v), E.Plane(b, origin, v))
                            .Mate(Next("LimitDistance"), 5, new DistanceData { Distance = away, MinimumDistance = away + limits[0], MaximumDistance = away + limits[1], IsAdvancedMate = true },
                                E.Plane(a, origin, axis), E.Plane(b, origin - axis * away, axis));
                        break;
                    case "Fastened":
                        top.Mate(Next("Lock"), 16, E.Point(a, O), E.Point(b, O));
                        break;
                    default: throw new InvalidDataException(m.GetProperty("kind").GetString());
                }
            }
            foreach (var r in spec.GetProperty("relations").EnumerateArray())
            {
                JsonElement first = mates[r.GetProperty("a").GetInt32()], second = mates[r.GetProperty("b").GetInt32()];
                double ratio = r.GetProperty("ratio").GetDouble();
                // A belt: both turn the same way, which a SolidWorks gear mate says with Reverse.
                top.Mate(Next("GearMate"), 10, new GearData { GearRatioNumerator = ratio, GearRatioDenominator = 1, Reverse = true },
                    E.Circle(Id(first.GetProperty("a")), Vec(first.GetProperty("origin")), Vec(first.GetProperty("axis")), 0.01),
                    E.Circle(Id(second.GetProperty("a")), Vec(second.GetProperty("origin")), Vec(second.GetProperty("axis")), 0.01 / ratio));
            }
            top.App = new FakeApp { ActiveDoc = top };
            return top;
        }

        [Theory]
        [InlineData("a")]
        [InlineData("b")]
        public void The_team_robot_comes_out_of_the_stand_in_as_it_was_drawn(string revision)
        {
            var fixtures = Path.Combine(Repository(), "tests", "fixtures", "workflow");
            var spec = JsonDocument.Parse(File.ReadAllText(Path.Combine(fixtures, revision + ".spec.json"))).RootElement;
            var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "fieldlab-team-" + Guid.NewGuid().ToString("N"))).FullName;
            var top = Build(spec, folder);
            var options = new Options();
            options.Numbers.Add(spec.GetProperty("property").GetString());
            var said = new List<string>();
            var file = Exporter.Run(top.App, null, said.Add, options);
            string json;
            using (var zip = ZipFile.OpenRead(file))
            using (var r = new StreamReader(zip.GetEntry("robot.json").Open())) json = r.ReadToEnd();
            var def = JsonDocument.Parse(json).RootElement;

            // Every part, with the team's own number and a mass only where the file has a material.
            var parts = spec.GetProperty("components").EnumerateArray().ToList();
            var written = def.GetProperty("components").EnumerateArray().ToDictionary(c => Id(c.GetProperty("path")));
            Assert.Equal(parts.Count, written.Count);
            foreach (var c in parts)
            {
                var w = written[Id(c.GetProperty("path"))];
                Assert.Equal(c.GetProperty("name").GetString(), w.GetProperty("name").GetString());
                string number = c.GetProperty("number").ValueKind == JsonValueKind.String ? c.GetProperty("number").GetString() : null;
                Assert.Equal(number, w.TryGetProperty("part_number", out var pn) ? pn.GetString() : null);
                Assert.Equal(c.TryGetProperty("mass", out _), w.TryGetProperty("mass", out _));
                if (c.TryGetProperty("mass", out var mass))
                {
                    Assert.Equal(mass.GetDouble(), w.GetProperty("mass").GetDouble(), 9);
                    Near.Same(Vec(c.GetProperty("com")), Vec(w.GetProperty("com")), 1e-9);
                }
                Near.Same(Vec(c.GetProperty("position")), Vec(w.GetProperty("placement").GetProperty("position")), 1e-9);
            }
            // Every joint that moves, where it was drawn, with its travel; and every ratio.
            var index = def.GetProperty("components").EnumerateArray().Select(c => Id(c.GetProperty("path"))).ToList();
            var joints = def.GetProperty("mates").EnumerateArray().ToList();
            var mates = spec.GetProperty("mates").EnumerateArray().ToList();
            JsonElement Joint(JsonElement m) => joints.Single(j => index[j.GetProperty("a").GetInt32()] == Id(m.GetProperty("a")) && j.GetProperty("kind").GetString() == m.GetProperty("kind").GetString());
            if (Environment.GetEnvironmentVariable("FIELDLAB_SHOW") == "1")
            {
                foreach (var j in joints) Console.WriteLine(j.GetProperty("name").GetString() + " " + j.GetProperty("kind").GetString() + " a=" + index[j.GetProperty("a").GetInt32()] + " b=" + (j.TryGetProperty("b", out var jb) ? index[jb.GetInt32()] : "-") + (j.TryGetProperty("limits", out var jl) ? " " + jl : ""));
                foreach (var l in said) Console.WriteLine(l);
            }
            foreach (var m in mates.Where(m => m.GetProperty("kind").GetString() != "Fastened"))
            {
                var j = Joint(m);
                V axis = Vec(m.GetProperty("axis")), got = Vec(j.GetProperty("axis"));
                Assert.True(Math.Abs(Math.Abs(axis.Dot(got)) - 1) < 1e-9, m.GetProperty("name").GetString() + " axis " + got);
                // Anywhere on the axis is the same joint.
                Assert.True((Vec(j.GetProperty("origin")) - Vec(m.GetProperty("origin"))).Reject(axis).Length < 1e-9, m.GetProperty("name").GetString() + " origin");
                if (m.TryGetProperty("limits", out var limits))
                {
                    var want = limits.EnumerateArray().Select(x => x.GetDouble()).ToArray();
                    var have = j.GetProperty("limits").EnumerateArray().Select(x => x.GetDouble()).ToArray();
                    // Measured along the written axis, which may point the other way.
                    if (axis.Dot(got) < 0) have = new[] { -have[1], -have[0] };
                    Near.Same(want, have, 1e-9);
                }
            }
            var ratios = def.GetProperty("relations").EnumerateArray().ToList();
            Assert.Equal(spec.GetProperty("relations").GetArrayLength(), ratios.Count);
            foreach (var r in spec.GetProperty("relations").EnumerateArray())
            {
                int a = joints.IndexOf(Joint(mates[r.GetProperty("a").GetInt32()])), b = joints.IndexOf(Joint(mates[r.GetProperty("b").GetInt32()]));
                double want = r.GetProperty("ratio").GetDouble();
                // Either way round says the same thing.
                Assert.Contains(ratios, x => x.GetProperty("a").GetInt32() == a && x.GetProperty("b").GetInt32() == b && Math.Abs(x.GetProperty("ratio").GetDouble() - want) < 1e-9
                    || x.GetProperty("a").GetInt32() == b && x.GetProperty("b").GetInt32() == a && Math.Abs(x.GetProperty("ratio").GetDouble() - 1 / want) < 1e-9);
            }
            // Nothing about the team's folders gets out, in the file or in the log.
            Assert.DoesNotContain("Team Library", json);
            Assert.DoesNotContain("Team Library", options.Log.Text());
            Assert.DoesNotContain(folder, json);
            Assert.Contains(said, l => l.Contains(parts.Count + " parts"));

            var fixture = Path.Combine(fixtures, revision + ".json");
            if (Environment.GetEnvironmentVariable("FIELDLAB_WRITE_FIXTURE") == "1") File.WriteAllText(fixture, json + "\n");
            Assert.True(File.Exists(fixture), "write it with FIELDLAB_WRITE_FIXTURE=1 dotnet test tools/solidworks/Tests");
            Assert.Equal(File.ReadAllText(fixture).Replace("\r\n", "\n").TrimEnd(), json);
        }
    }
}
