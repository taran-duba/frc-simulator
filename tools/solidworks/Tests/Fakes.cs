using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Fieldlab.SolidWorks.Tests
{
    // Plain classes shaped like the SolidWorks API: the member names, argument lists and return types
    // that Core calls late bound, with objects handed over as object arrays the way COM does. A member
    // Core should not need is missing on purpose, so calling it fails the test.

    public sealed class FakeApp
    {
        public object ActiveDoc;
        public Dictionary<int, int> Integers = new Dictionary<int, int> { [75] = 203, [142] = 0 };
        public bool SeparateFiles, NoSeparateFiles;
        public List<int> StepApAtSave = new List<int>();
        public List<(int shapes, bool apart)> StepAtSave = new List<(int, bool)>();
        public string Revision = "32.1.0";
        public string RevisionNumber() => Revision;
        public int GetUserPreferenceIntegerValue(int which) => Integers[which];
        /// <summary>The process this SolidWorks is, and settings it will not take (returns false, changes nothing).</summary>
        public int ProcessId = 4242;
        public HashSet<int> Refuses = new HashSet<int>();
        public bool NoProcessId;
        public int GetProcessID() => NoProcessId ? throw new MissingMethodException() : ProcessId;
        public bool SetUserPreferenceIntegerValue(int which, int value) { if (Refuses.Contains(which)) return false; Integers[which] = value; return true; }
        public bool GetUserPreferenceToggle(int which) => which == 786 && !NoSeparateFiles ? SeparateFiles : throw new ArgumentException();
        public void SetUserPreferenceToggle(int which, bool on) { if (which != 786 || NoSeparateFiles) throw new ArgumentException(); SeparateFiles = on; }
    }

    public sealed class FakeTransform
    {
        readonly double[] data;
        /// <summary>Written out by hand from the documented layout, not with Core's own reader.</summary>
        public FakeTransform(Frame f) => data = new[] { f.X.X, f.X.Y, f.X.Z, f.Y.X, f.Y.Y, f.Y.Z, f.Z.X, f.Z.Y, f.Z.Z, f.T.X, f.T.Y, f.T.Z, 1, 0, 0, 0 };
        public object ArrayData => data;
    }

    /// <summary>A part or assembly document: IModelDoc2 with IPartDoc or IAssemblyDoc, and its extension.</summary>
    public sealed class FakeDoc
    {
        public string PathName, Material = "", ActiveConfiguration = "Default";
        public Dictionary<string, string> Info = new Dictionary<string, string>();
        public FakeMass Mass = new FakeMass();
        public List<Placed> Parts = new List<Placed>();
        public List<FakeFeature> Mates = new List<FakeFeature>();
        public List<FakeFeature> OtherFeatures = new List<FakeFeature>();
        public FakeApp App;
        public bool Dirty, SaveFails, DirtyAfterSave;
        public List<string> Saved = new List<string>();
        /// <summary>What the user has clicked. SolidWorks writes only this when a silent Save As finds any.</summary>
        public List<object> Selected = new List<object>();
        public List<int> SelectedAtSave = new List<int>();
        /// <summary>The STEP text SolidWorks writes, and something to do while it writes.</summary>
        public string StepText = "ISO-10303-21;\nEND-ISO-10303-21;\n";
        public Action WhileSaving;
        public bool NoSelectionApi;
        /// <summary>Only the clearing is refused; the selection can still be read.</summary>
        public bool NoClear;
        public void ClearSelection2(bool all) { if (NoSelectionApi || NoClear) throw new MissingMethodException(); Selected.Clear(); }
        public object SelectionManager => NoSelectionApi ? throw new MissingMemberException() : new FakeSelection(this);
        public string OutputCoordinates = "";
        public int Resolved, Unit = 0; // swLengthUnit_e: millimetres
        /// <summary>Which ICustomPropertyManager.Get this SolidWorks has: 6, 5 or 4. 0: no property manager at all.</summary>
        public int Properties;
        /// <summary>What a property evaluates to, where that is not the text typed.</summary>
        public Dictionary<string, string> Evaluated = new Dictionary<string, string>();
        /// <summary>The name typed for the bill of materials, by configuration.</summary>
        public Dictionary<string, string> BomNames = new Dictionary<string, string>();
        public int Toolbox; // swToolBoxPartType_e
        public bool ViewOnly, HasViewOnly;
        List<FakeComponent> components;

        public FakeDoc(string path) => PathName = path;
        bool IsAssembly => PathName.EndsWith("ASM", StringComparison.OrdinalIgnoreCase);

        public new int GetType() => IsAssembly ? 2 : 1;
        public string GetTitle() => PathName.Substring(PathName.LastIndexOfAny(new[] { '/', '\\' }) + 1);
        public string GetPathName() => PathName;
        public bool GetSaveFlag() => Dirty;
        public object GetActiveConfiguration() => new FakeConfiguration { Name = ActiveConfiguration };
        public object GetConfigurationByName(string name) => new FakeConfiguration { Name = name, UseAlternateNameInBOM = BomNames.ContainsKey(name), AlternateName = BomNames.TryGetValue(name, out var n) ? n : "" };
        public bool IsOpenedViewOnly() => HasViewOnly ? ViewOnly : throw new MissingMethodException();
        public string GetCustomInfoValue(string configuration, string field) => Info.TryGetValue(configuration + "|" + field, out var v) ? v : "";
        public string GetMaterialPropertyName2(string configuration, ref string database) { database = "SOLIDWORKS Materials"; return Material; }
        public FakeExtension Extension => new FakeExtension(this);

        public object FirstFeature()
        {
            var group = new FakeFeature("Mates", "MateGroup", null) { Children = Mates };
            Chain(Mates);
            var all = OtherFeatures.Concat(new[] { group }).ToList();
            for (int i = 0; i + 1 < all.Count; i++) all[i].Next = all[i + 1];
            return all[0];
        }
        static void Chain(List<FakeFeature> f) { for (int i = 0; i < f.Count; i++) { f[i].NextSub = i + 1 < f.Count ? f[i + 1] : null; if (f[i].Children != null) Chain(f[i].Children); } }

        /// <summary>The same component objects every time, as in SolidWorks within one session.</summary>
        public List<FakeComponent> Components()
        {
            if (components != null) return components;
            components = new List<FakeComponent>();
            void Walk(FakeDoc doc, string prefix, Frame at, Placed posed)
            {
                foreach (var p in doc.Parts)
                {
                    var own = posed != null && posed.Posed.TryGetValue(p.Name, out var moved) ? moved : p.At;
                    var c = new FakeComponent(p, prefix + p.Name, at.Then(own));
                    components.Add(c);
                    if (p.State != 0) Walk(p.Doc, c.Name2 + "/", at.Then(own), p);
                }
            }
            Walk(this, "", Frame.Identity, null);
            return components;
        }
        public object GetComponents(bool topOnly) => Components().Where(c => !topOnly || !c.Name2.Contains("/")).Cast<object>().ToArray();
        public int ResolveAllLightWeightComponents(bool warn) { Resolved++; foreach (var c in Components()) if (c.State == 1) c.State = 3; return 0; }

        public FakeDoc Add(string name, FakeDoc doc, Frame at, Action<Placed> more = null)
        {
            var p = new Placed { Name = name, Doc = doc, At = at };
            more?.Invoke(p); Parts.Add(p);
            return this;
        }
        public FakeDoc Mate(string name, int type, params FakeEntity[] on) { Mates.Add(FakeFeature.Of(this, name, type, on, null)); return this; }
        public FakeDoc Mate(string name, int type, object definition, params FakeEntity[] on) { Mates.Add(FakeFeature.Of(this, name, type, on, definition)); return this; }
    }

    public sealed class Placed
    {
        public string Name, Configuration = "Default";
        public FakeDoc Doc;
        public Frame At;
        public bool Fixed, Flexible, Hidden, Envelope;
        public int State = 3; // swComponentSuppressionState_e: resolved
        /// <summary>A flexible subassembly's parts where this assembly has moved them.</summary>
        public Dictionary<string, Frame> Posed = new Dictionary<string, Frame>();
    }

    public sealed class FakeConfiguration { public string Name { get; set; } public bool UseAlternateNameInBOM { get; set; } public string AlternateName { get; set; } }

    /// <summary>IModelDocExtension.CustomPropertyManager[configuration].</summary>
    public sealed class FakeManagers
    {
        readonly FakeDoc doc;
        public FakeManagers(FakeDoc d) => doc = d;
        public object this[string configuration] => doc.Properties >= 6 ? new FakeManager6(doc, configuration) : doc.Properties == 5 ? (object)new FakeManager5(doc, configuration) : new FakeManager4(doc, configuration);
    }
    /// <summary>ICustomPropertyManager as SolidWorks 2013 and earlier have it.</summary>
    public class FakeManager4
    {
        protected readonly FakeDoc Doc; protected readonly string Configuration;
        public static int Asked;
        public FakeManager4(FakeDoc d, string c) { Doc = d; Configuration = c; }
        protected bool Read(string name, out string typed, out string value)
        {
            Asked++;
            bool there = Doc.Info.TryGetValue(Configuration + "|" + name, out typed);
            typed = typed ?? "";
            value = there && Doc.Evaluated.TryGetValue(typed, out var v) ? v : typed;
            return there;
        }
        public bool Get4(string name, bool cached, out string typed, out string value) => !cached ? Read(name, out typed, out value) : throw new InvalidOperationException("cached values can be stale");
    }
    public class FakeManager5 : FakeManager4
    {
        public FakeManager5(FakeDoc d, string c) : base(d, c) { }
        public int Get5(string name, bool cached, out string typed, out string value, out bool was) { was = !cached ? Read(name, out typed, out value) : throw new InvalidOperationException("cached values can be stale"); return was ? 2 : 1; }
    }
    public sealed class FakeManager6 : FakeManager5
    {
        public FakeManager6(FakeDoc d, string c) : base(d, c) { }
        public int Get6(string name, bool cached, out string typed, out string value, out bool was, out bool link) { link = false; return Get5(name, cached, out typed, out value, out was); }
    }

    public sealed class FakeExtension
    {
        readonly FakeDoc doc;
        public FakeExtension(FakeDoc d) => doc = d;
        public object CustomPropertyManager => doc.Properties > 0 ? new FakeManagers(doc) : throw new MissingMemberException();
        public int ToolboxPartType => doc.Toolbox;
        public object CreateMassProperty() { if (doc.Mass == null) throw new InvalidOperationException("no solids"); return doc.Mass; }
        public object CreateMassProperty2() => new FakeMass2(doc);
        public string GetUserPreferenceString(int which, int option) => which == 16 ? doc.OutputCoordinates : throw new ArgumentException();
        public int GetUserPreferenceInteger(int which, int option) => which == 47 && option == 0 ? doc.Unit : throw new ArgumentException();
        public bool SaveAs(string name, int version, int options, object data, ref int errors, ref int warnings)
        {
            if ((options & 3) != 3) throw new InvalidOperationException("SaveAs without Silent and Copy would rename the user's document");
            doc.App.StepApAtSave.Add(doc.App.Integers[75]);
            doc.App.StepAtSave.Add((doc.App.Integers[142], doc.App.SeparateFiles));
            doc.Dirty |= doc.DirtyAfterSave;
            doc.SelectedAtSave.Add(doc.Selected.Count);
            doc.WhileSaving?.Invoke();
            if (doc.SaveFails) { errors = 1; return false; }
            doc.Saved.Add(name);
            File.WriteAllText(name, doc.StepText, System.Text.Encoding.GetEncoding(28591));
            return true;
        }
        public int MultiSelect2(object objects, bool append, object data)
        {
            if (doc.NoSelectionApi) throw new MissingMethodException();
            if (!append) doc.Selected.Clear();
            doc.Selected.AddRange((object[])objects);
            return doc.Selected.Count;
        }
    }

    /// <summary>ISelectionMgr: what is selected, counted from 1.</summary>
    public sealed class FakeSelection
    {
        readonly FakeDoc doc;
        public FakeSelection(FakeDoc d) => doc = d;
        public int GetSelectedObjectCount2(int mark) => doc.Selected.Count;
        public object GetSelectedObject6(int index, int mark) => doc.Selected[index - 1];
    }

    /// <summary>IMassProperty of a part in its own frame, with SolidWorks' positive products of inertia.</summary>
    public sealed class FakeMass
    {
        public double Kg = 1, Rho = 1000;
        public V Centre;
        /// <summary>The tensor's own six: xx, yy, zz, xy, xz, yz.</summary>
        public double[] Tensor = { 1e-3, 1e-3, 1e-3, 0, 0, 0 };
        public bool UseSystemUnits { get; set; }
        public bool OverrideMass { get; set; }
        public bool OverrideCenterOfMass { get; set; }
        public bool OverrideMomentsOfInertia { get; set; }
        double Units => UseSystemUnits ? 1 : throw new InvalidOperationException("read in the user's units");
        public double Mass => Kg * Units;
        public double Density => Rho;
        public object CenterOfMass => Centre.Array();
        public object GetMomentOfInertia(int about) => about != 0 ? throw new ArgumentException() :
            new[] { Tensor[0], -Tensor[3], -Tensor[4], -Tensor[3], Tensor[1], -Tensor[5], -Tensor[4], -Tensor[5], Tensor[2] };
    }

    /// <summary>IMassProperty2 of one selected component, in the assembly's frame.</summary>
    public sealed class FakeMass2
    {
        readonly FakeDoc doc;
        public FakeMass2(FakeDoc d) => doc = d;
        public static int Used;
        public bool UseSystemUnits { get; set; }
        public bool IncludeHiddenBodiesOrComponents { get; set; }
        public object SelectedItems { get; set; }
        FakeComponent One => (FakeComponent)((object[])SelectedItems).Single();
        public bool Recalculate() { Used++; return true; }
        public double Mass => One.P.Doc.Mass.Kg * 2; // the other configuration is twice as heavy
        public double Density => One.P.Doc.Mass.Rho;
        public object CenterOfMass => One.World.Move(One.P.Doc.Mass.Centre).Array();
        public object GetMomentOfInertia(int about) => new double[] { 1e-3, 0, 0, 0, 1e-3, 0, 0, 0, 1e-3 };
    }

    public sealed class FakeComponent
    {
        public readonly Placed P;
        public readonly Frame World;
        public int State;
        public FakeComponent(Placed p, string name, Frame world) { P = p; Name2 = name; World = world; State = p.State; }
        public string Name2 { get; }
        public string ReferencedConfiguration => P.Configuration;
        public int Solving => P.Flexible ? 1 : 0;
        public object Transform2 => new FakeTransform(World);
        public string GetPathName() => P.Doc.PathName;
        public object GetModelDoc2() => State == 3 || State == 2 ? P.Doc : null;
        public int GetSuppression() => State;
        public bool Stuck;
        /// <summary>swSuppressionError_e: 2 changed, 3 failed.</summary>
        public int SetSuppression2(int state) { if (Stuck) return 3; State = state; return 2; }
        public bool IsSuppressed() => State == 0;
        public bool IsFixed() => P.Fixed;
        public bool IsHidden(bool considerSuppressed) => P.Hidden;
        public bool IsEnvelope() => P.Envelope;
        public bool IsRoot() => false;
    }

    public sealed class FakeFeature
    {
        public string Name { get; set; }
        public string TypeName;
        public object Specific, Definition;
        public bool Suppressed;
        public List<FakeFeature> Children;
        public FakeFeature Next, NextSub;
        public FakeFeature(string name, string type, object specific) { Name = name; TypeName = type; Specific = specific; }
        static readonly string[] Types = { "MateCoincident", "MateConcentric", "MatePerpendicular", "MateParallel", "MateTangent", "MateDistanceDim", "MatePlanarAngleDim" };
        public static FakeFeature Of(FakeDoc doc, string name, int type, FakeEntity[] on, object definition)
        {
            foreach (var e in on) e.Doc = doc;
            return new FakeFeature(name, type < Types.Length ? Types[type] : "Mate" + type, new FakeMate { Type = type, Entities = on }) { Definition = definition };
        }
        public string GetTypeName2() => TypeName;
        public object GetSpecificFeature2() => Specific;
        public object GetDefinition() => Definition;
        public object GetNextFeature() => Next;
        public object GetFirstSubFeature() => Children?.FirstOrDefault();
        public object GetNextSubFeature() => NextSub;
        public object IsSuppressed2(int option, object configurations) => new[] { Suppressed };
    }

    public sealed class FakeMate
    {
        public FakeEntity[] Entities;
        public int Type { get; set; }
        public int Alignment { get; set; }
        public double MaximumVariation { get; set; }
        public double MinimumVariation { get; set; }
        public object DisplayDimension { get; set; }
        public int GetMateEntityCount() => Entities.Length;
        public object MateEntity(int i) => Entities[i];
    }
    public sealed class FakeDisplayDimension
    {
        readonly double value;
        public FakeDisplayDimension(double v) => value = v;
        public object GetDimension2(int i) => new FakeDimension { SystemValue = value };
    }
    public sealed class FakeDimension { public double SystemValue { get; set; } }

    /// <summary>IMateEntity2, given in the frame of the document that owns the mate.</summary>
    public sealed class FakeEntity
    {
        public FakeDoc Doc;
        public string On;
        public int ReferenceType { get; set; }
        public double[] Params;
        /// <summary>Hand the numbers over relative to the part instead, as some users report.</summary>
        public static bool PartFrame;
        public object EntityParams
        {
            get
            {
                if (!PartFrame || On == null) return Params;
                var f = Doc.Components().Single(c => c.Name2 == On).World;
                V p = f.MoveBack(new V(Params[0], Params[1], Params[2])), d = f.TurnBack(new V(Params[3], Params[4], Params[5]));
                return new[] { p.X, p.Y, p.Z, d.X, d.Y, d.Z, Params[6], Params[7] };
            }
        }
        public object ReferenceComponent => On == null ? null : Doc.Components().Single(c => c.Name2 == On);
        static FakeEntity Of(string on, int type, V p, V d, double r) => new FakeEntity { On = on, ReferenceType = type, Params = new[] { p.X, p.Y, p.Z, d.X, d.Y, d.Z, r, 0 } };
        public static FakeEntity Plane(string on, V p, V n) => Of(on, 3, p, n, 0);
        public static FakeEntity Cylinder(string on, V p, V d, double r = 0.01) => Of(on, 4, p, d, r);
        public static FakeEntity Line(string on, V p, V d) => Of(on, 1, p, d, 0);
        public static FakeEntity Point(string on, V p) => Of(on, 0, p, new V(0, 0, 0), 0);
        public static FakeEntity Sphere(string on, V p) => Of(on, 5, p, new V(0, 0, 0), 0.02);
        public static FakeEntity Circle(string on, V p, V d, double r) => Of(on, 2, p, d, r);
    }

    // Mate definitions (IFeature.GetDefinition), one per kind.
    public sealed class ConcentricData { public bool LockRotation { get; set; } }
    public sealed class DistanceData { public double Distance { get; set; } public double MaximumDistance { get; set; } public double MinimumDistance { get; set; } public bool IsAdvancedMate { get; set; } }
    public sealed class AngleData { public double Angle { get; set; } public double MaximumAngle { get; set; } public double MinimumAngle { get; set; } public bool IsAdvancedMate { get; set; } }
    public sealed class GearData { public double GearRatioNumerator { get; set; } public double GearRatioDenominator { get; set; } public bool Reverse { get; set; } }
    public sealed class RackData { public double DiameterVal { get; set; } public int DiameterType { get; set; } public bool Reverse { get; set; } }
    public sealed class ScrewData { public double RevolutionVal { get; set; } public int RevolutionType { get; set; } public bool Reverse { get; set; } }
    public sealed class CouplerData { public double CouplerRatioNumerator { get; set; } public double CouplerRatioDenominator { get; set; } public bool Reverse { get; set; } }
    public sealed class WidthData { public int ConstraintType { get; set; } }
    public sealed class SlotData { public int Constraint { get; set; } }
    public sealed class HingeData { public bool AngleSelection { get; set; } public double Angle { get; set; } public double MinVal { get; set; } public double MaxVal { get; set; } }

    public static class Make
    {
        public static readonly V X = new V(1, 0, 0), Y = new V(0, 1, 0), Z = new V(0, 0, 1), O = new V(0, 0, 0);
        public static V P(double x, double y, double z) => new V(x, y, z);
        public static Frame At(double x, double y, double z) => new Frame(X, Y, Z, P(x, y, z));
        /// <summary>Turned by `deg` about a coordinate axis, right-handed, then moved.</summary>
        public static Frame Turned(V about, double deg, V to)
        {
            double c = Math.Cos(deg * Math.PI / 180), s = Math.Sin(deg * Math.PI / 180);
            V R(V v) => v * c + about.Cross(v) * s + about * (about.Dot(v) * (1 - c));
            return new Frame(R(X), R(Y), R(Z), to);
        }
        public static Frame Then(this Frame a, Frame b) => new Frame(a.Turn(b.X), a.Turn(b.Y), a.Turn(b.Z), a.Move(b.T));
        public static FakeDoc Part(string name, string material = "6061 Alloy", double kg = 1, double rho = 2700) =>
            new FakeDoc("C:\\cad\\" + name + ".SLDPRT") { Material = material, Mass = new FakeMass { Kg = kg, Rho = rho } };
        public static FakeDoc Assembly(string name) => new FakeDoc("C:\\cad\\" + name + ".SLDASM");

        public static (Definition def, Notes notes) Read(FakeDoc top)
        {
            var notes = new Notes();
            var r = new Reader(top, notes, _ => { });
            var def = new Definition { Name = "Test", Exporter = "test" };
            r.Resolve(); r.ReadTree(); r.ReadParts(def);
            Joints.Solve(r.Tree, r.ReadMates(), def, notes);
            return (def, notes);
        }
        public static int Index(this Definition d, string id) => d.Components.FindIndex(c => string.Join("/", c.Path) == id);
        public static Mate Between(this Definition d, string a, string b) =>
            d.Mates.SingleOrDefault(m => m.A == d.Index(a) && m.B == (b == null ? (int?)null : d.Index(b)) || b != null && m.A == d.Index(b) && m.B == d.Index(a));
    }
}
