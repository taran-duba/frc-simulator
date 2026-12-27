using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Text;

namespace Fieldlab.SolidWorks
{
    // robot.json: the `Definition` record in src/cad.rs, field for field. The app rejects unknown
    // fields, so nothing may be added here without changing it there first. Frames and units: the
    // assembly's own frame, metres, kilograms, radians.
    public enum MateKind { Fastened, Revolute, Slider, Cylindrical, Planar, PinSlot, Ball, Parallel }
    public enum RelationKind { Gear, Belt, RackPinion, Screw, Linear }

    public sealed class Component
    {
        public string[] Path;
        public string Name, PartNumber, Material;
        public double? Mass;
        public V? Com;
        /// <summary>xx, yy, zz, xy, xz, yz of the tensor itself: products carry a minus sign.</summary>
        public double[] Inertia;
        public Frame Placement;
        public bool Fixed;
    }
    /// <summary>
    /// B absent is the assembly itself. Limits are travel from the exported position, which is 0:
    /// how far A may turn about (right-handed) or slide along Axis, relative to B.
    /// </summary>
    public sealed class Mate
    {
        public string Name;
        public MateKind Kind;
        public int A;
        public int? B;
        public V Origin, Axis;
        public double[] Limits;
    }
    public sealed class Relation { public string Name; public RelationKind Kind; public int A, B; public double Ratio; }

    public sealed class Definition
    {
        public const int Version = 1;
        public string Name, Exporter;
        public List<Component> Components = new List<Component>();
        public List<Mate> Mates = new List<Mate>();
        public List<Relation> Relations = new List<Relation>();

        public string Json()
        {
            var j = new Json();
            j.Open('{').Key("version").Number(Version);
            j.Key("source").Open('{').Key("kind").Text("SolidWorks").Key("name").Text(Name).Key("exporter").Text(Exporter).Close('}');
            j.Key("components").Open('[');
            foreach (var c in Components)
            {
                j.Line().Open('{').Key("path").Open('[');
                foreach (var p in c.Path) j.Text(p);
                j.Close(']').Key("name").Text(c.Name);
                if (!string.IsNullOrEmpty(c.PartNumber)) j.Key("part_number").Text(c.PartNumber);
                if (!string.IsNullOrEmpty(c.Material)) j.Key("material").Text(c.Material);
                if (c.Mass is double m) j.Key("mass").Number(m);
                if (c.Com is V com) j.Key("com").Numbers(com.Array());
                if (c.Inertia != null) j.Key("inertia").Numbers(c.Inertia);
                j.Key("placement").Open('{').Key("position").Numbers(c.Placement.T.Array()).Key("rotation").Numbers(c.Placement.Quaternion()).Close('}');
                j.Key("fixed").Bool(c.Fixed).Close('}');
            }
            j.Close(']').Key("mates").Open('[');
            foreach (var m in Mates)
            {
                j.Line().Open('{').Key("name").Text(m.Name).Key("kind").Text(m.Kind.ToString()).Key("a").Number(m.A);
                if (m.B is int b) j.Key("b").Number(b);
                j.Key("origin").Numbers(m.Origin.Array()).Key("axis").Numbers(m.Axis.Array());
                if (m.Limits != null) j.Key("limits").Numbers(m.Limits);
                j.Close('}');
            }
            j.Close(']').Key("relations").Open('[');
            foreach (var r in Relations)
                j.Line().Open('{').Key("name").Text(r.Name).Key("kind").Text(r.Kind.ToString()).Key("a").Number(r.A).Key("b").Number(r.B).Key("ratio").Number(r.Ratio).Close('}');
            return j.Close(']').Close('}').ToString();
        }

        /// <summary>Writes the zip beside its final name first, so a failure never leaves half a file.</summary>
        public void Write(string path, string step)
        {
            var part = path + ".part";
            try
            {
                using (var file = new FileStream(part, FileMode.Create, FileAccess.ReadWrite))
                using (var zip = new ZipArchive(file, ZipArchiveMode.Create))
                {
                    using (var o = zip.CreateEntry("robot.json", CompressionLevel.Optimal).Open())
                    {
                        var bytes = new UTF8Encoding(false).GetBytes(Json());
                        o.Write(bytes, 0, bytes.Length);
                    }
                    using (var o = zip.CreateEntry("robot.step", CompressionLevel.Optimal).Open())
                    using (var i = File.OpenRead(step)) i.CopyTo(o);
                }
                if (File.Exists(path)) File.Delete(path);
                File.Move(part, path);
            }
            finally { if (File.Exists(part)) File.Delete(part); }
        }
    }

    /// <summary>A JSON writer. Numbers never depend on the computer's language settings.</summary>
    public sealed class Json
    {
        readonly StringBuilder s = new StringBuilder();
        bool comma;
        Json Item() { if (comma) s.Append(','); comma = true; return this; }
        public Json Line() { if (comma) { s.Append(",\n"); comma = false; } else s.Append('\n'); return this; }
        public Json Open(char c) { Item(); s.Append(c); comma = false; return this; }
        public Json Close(char c) { s.Append(c); comma = true; return this; }
        public Json Key(string k) { Text(k); s.Append(':'); comma = false; return this; }
        public Json Bool(bool b) { Item(); s.Append(b ? "true" : "false"); return this; }
        public Json Number(double d)
        {
            if (double.IsNaN(d) || double.IsInfinity(d)) throw new ArithmeticException("SolidWorks returned a number that is not finite");
            Item(); s.Append(Math.Abs(d) < 1e-14 ? "0" : d.ToString("G9", CultureInfo.InvariantCulture)); return this;
        }
        public Json Numbers(double[] v) { Open('['); foreach (var d in v) Number(d); return Close(']'); }
        public Json Text(string t)
        {
            Item(); s.Append('"');
            foreach (var c in t ?? "")
                if (c == '"' || c == '\\') s.Append('\\').Append(c);
                else if (c < ' ') s.Append("\\u").Append(((int)c).ToString("x4"));
                else s.Append(c);
            s.Append('"'); return this;
        }
        public override string ToString() => s.ToString();
    }
}
