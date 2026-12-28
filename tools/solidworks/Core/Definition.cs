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
        /// <summary>What the exporter was unsure of or could not carry, for the app to show.</summary>
        public List<string> Notes = new List<string>();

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
            j.Close(']');
            // Left out when empty, so a file without notes reads in an app from before they existed.
            if (Notes.Count > 0)
            {
                j.Key("notes").Open('[');
                foreach (var n in Notes) j.Line().Text(Log.Scrub(n));
                j.Close(']');
            }
            return j.Close('}').ToString();
        }

        /// <summary>Most of a STEP file's start that is looked at for its header.</summary>
        const int Head = 1 << 16;

        /// <summary>
        /// Copies a STEP file without what its header says about who made it. SolidWorks may put
        /// the Windows user name into FILE_NAME as the author, and the folder of the file into its
        /// name; the robot file gets sent to other people, so neither goes in. The header is
        /// FILE_NAME(name, time, (authors), (organizations), preprocessor, originating system,
        /// authorization) (ISO 10303-21): name is cut to its last part, and authors, organizations
        /// and authorization are emptied. Everything after the header is copied byte for byte.
        /// </summary>
        public static void Anonymous(Stream from, Stream to)
        {
            var buffer = new byte[Head];
            int n = 0, got;
            while (n < buffer.Length && (got = from.Read(buffer, n, buffer.Length - n)) > 0) n += got;
            // Latin-1 keeps every byte as one character, so the rest of the bytes come through unchanged.
            var latin = Encoding.GetEncoding(28591);
            var head = latin.GetString(buffer, 0, n);
            int end = head.IndexOf("ENDSEC", StringComparison.Ordinal);
            if (end > 0)
            {
                var clean = Header(head.Substring(0, end));
                var bytes = latin.GetBytes(clean + head.Substring(end));
                to.Write(bytes, 0, bytes.Length);
            }
            else to.Write(buffer, 0, n);
            from.CopyTo(to);
        }
        /// <summary>The header section with FILE_NAME's personal fields emptied. Text it cannot read is returned as it is.</summary>
        public static string Header(string head)
        {
            int at = head.IndexOf("FILE_NAME", StringComparison.OrdinalIgnoreCase);
            int open = at < 0 ? -1 : head.IndexOf('(', at);
            if (open < 0) return head;
            // The arguments at the top level, with quotes and brackets respected. '' inside a string is a quote.
            var args = new List<string>();
            int depth = 0, start = open + 1, close = -1;
            bool quoted = false;
            for (int i = open; i < head.Length && close < 0; i++)
            {
                char c = head[i];
                if (c == '\'') quoted = !quoted;
                else if (quoted) continue;
                else if (c == '(') depth++;
                else if (c == ')') { if (--depth == 0) { args.Add(head.Substring(start, i - start)); close = i; } }
                else if (c == ',' && depth == 1) { args.Add(head.Substring(start, i - start)); start = i + 1; }
            }
            if (close < 0 || args.Count != 7) return head;
            var name = args[0].Trim();
            if (name.Length >= 2 && name[0] == '\'' && name[name.Length - 1] == '\'')
            {
                var inner = name.Substring(1, name.Length - 2);
                // In a STEP string a backslash is written twice.
                int cut = inner.LastIndexOfAny(new[] { '\\', '/' });
                args[0] = "'" + (cut < 0 ? inner : inner.Substring(cut + 1)) + "'";
            }
            args[2] = "('')"; args[3] = "('')"; args[6] = "''";
            return head.Substring(0, open + 1) + string.Join(",", args) + head.Substring(close);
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
                    using (var i = File.OpenRead(step)) Anonymous(i, o);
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
