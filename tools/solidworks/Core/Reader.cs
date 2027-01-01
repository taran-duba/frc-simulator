using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Fieldlab.SolidWorks
{
    /// <summary>
    /// Every call into the SolidWorks API except saving the STEP file. Calls are late bound, so any
    /// SolidWorks version works; the comment beside each `dynamic` names the interface it is.
    ///
    /// Names, signatures and enum numbers are those of the SolidWorks 2026 type library. Behaviour
    /// was taken from the SolidWorks API help as quoted by search engines, the CodeStack examples
    /// (github.com/xarial/codestack), xCAD (github.com/xarial/xcad) and the ROS SolidWorks to URDF
    /// exporter (github.com/ros/solidworks_urdf_exporter). None of it has been run against
    /// SolidWorks by us: see docs/ROBOT_CAD_SOLIDWORKS.md.
    /// </summary>
    public sealed class Reader
    {
        const int DocAssembly = 2;                          // swDocumentTypes_e
        const int Lightweight = 1, FullyLightweight = 4;    // swComponentSuppressionState_e
        const int ThisConfiguration = 1, SpecifyConfiguration = 3; // swInConfigurationOpts_e
        const int AboutCentreOfMass = 0;                    // swMassPropertyMoment_e
        const int LinearUnit = 47;                          // swUserPreferenceIntegerValue_e.swUnitsLinear
        const int ChangeOk = 2;                             // swSuppressionError_e.swSuppressionChangeOk

        const int NotToolbox = 0;                           // swToolBoxPartType_e.swNotAToolboxPart
        /// <summary>Parts between two lines of progress. A robot of 2,500 parts says so about ten times.</summary>
        const int Tell = 250;

        readonly dynamic /*IModelDoc2*/ model;
        readonly Notes notes;
        readonly Action<string> say;
        readonly Options options;
        public readonly Tree Tree = new Tree();

        public Reader(object model, Notes notes, Action<string> say, Options options = null)
        {
            this.model = model; this.notes = notes; this.say = say; this.options = options ?? new Options();
            Journal = this.options.Log;
        }

        /// <summary>Where refused calls are written down. One export runs at a time.</summary>
        static Log Journal;
        /// <summary>
        /// A late-bound call that may not exist in an older SolidWorks, or that SolidWorks refuses.
        /// The export goes on with `otherwise`, and the log says which call it was.
        /// </summary>
        static T Try<T>(Func<T> f, T otherwise = default, [System.Runtime.CompilerServices.CallerMemberName] string where = "", [System.Runtime.CompilerServices.CallerLineNumber] int line = 0)
        {
            try { return f(); }
            catch (Exception e) when (!(e is OutOfMemoryException)) { Journal?.Refused(where + " line " + line, e); return otherwise; }
        }
        static IEnumerable<object> Each(object array) => array is Array a ? a.Cast<object>().Where(o => o != null) : Enumerable.Empty<object>();
        static double[] Doubles(object array) => array is Array a ? a.Cast<object>().Select(Convert.ToDouble).ToArray() : null;
        static V Vector(double[] d, int at) => new V(d[at], d[at + 1], d[at + 2]);

        public static bool IsAssembly(object model)
        {
            dynamic /*IModelDoc2*/ m = model;
            // GetType is also a method of every .NET object. Should the binder pick that one, the file name decides.
            object type = Try<object>(() => m.GetType());
            return type is int t ? t == DocAssembly : AssemblyFile(Try(() => (string)m.GetPathName(), ""));
        }
        static bool AssemblyFile(string path) => (path ?? "").EndsWith(".sldasm", StringComparison.OrdinalIgnoreCase);

        // ---- Lightweight parts ----
        /// <summary>
        /// Loads lightweight components, because their mass and material cannot be read otherwise.
        /// Returns those that were lightweight, so `Restore` can put them back.
        /// </summary>
        public List<object> Resolve()
        {
            dynamic /*IAssemblyDoc*/ assembly = model;
            var light = new List<object>();
            foreach (object o in Each(assembly.GetComponents(false)))
            {
                dynamic /*IComponent2*/ c = o;
                int state = Try(() => (int)c.GetSuppression(), 0);
                if (state == Lightweight || state == FullyLightweight) light.Add(o);
            }
            if (light.Count == 0) return light;
            say("Loading " + light.Count + " lightweight parts...");
            assembly.ResolveAllLightWeightComponents(false);
            return light;
        }
        public static bool Restore(List<object> light)
        {
            bool all = true;
            // Children first: a subassembly set to lightweight takes its parts with it.
            foreach (object o in Enumerable.Reverse(light))
            {
                dynamic /*IComponent2*/ c = o;
                all &= Try(() => (int)c.SetSuppression2(Lightweight) == ChangeOk);
            }
            return all;
        }

        // ---- Components ----
        public void ReadTree()
        {
            dynamic /*IAssemblyDoc*/ assembly = model;
            var found = new List<Node>();
            int suppressed = 0;
            // Large Design Review opens an assembly to look at, with no parts loaded behind the picture.
            if (Try(() => (bool)model.IsOpenedViewOnly()))
                notes.Add("The assembly is open view-only (Large Design Review). Parts that are not loaded come out without mass or mates: open it as Resolved and export again.");
            foreach (object o in Each(assembly.GetComponents(false)))
            {
                dynamic /*IComponent2*/ c = o;
                if ((bool)c.IsSuppressed()) { suppressed++; continue; }
                string file = c.GetPathName();
                var n = new Node
                {
                    Id = c.Name2,
                    File = file ?? "",
                    Configuration = Try(() => (string)c.ReferencedConfiguration, "") ?? "",
                    Assembly = AssemblyFile(file),
                    Fixed = Try(() => (bool)c.IsFixed()),
                    // IsHidden(false): a suppressed component does not count as hidden.
                    Hidden = Try(() => (bool)c.IsHidden(false)),
                    Envelope = Try(() => (bool)c.IsEnvelope()),
                    // swComponentSolvingOption_e: 0 rigid, 1 flexible.
                    Flexible = Try(() => (int)c.Solving, 0) == 1,
                    Placement = Placement(c),
                    Handle = o
                };
                found.Add(n);
            }
            // The list is flat and its order is SolidWorks' own; parents first, otherwise unchanged.
            foreach (var n in found.OrderBy(n => n.Id.Count(ch => ch == '/')))
            {
                n.Envelope |= Tree.Find(n.Parent)?.Envelope == true;
                Tree.Add(n);
            }
            if (suppressed > 0) notes.Add(suppressed + " suppressed components are not in the file.");
        }
        /// <summary>IComponent2.Transform2 is always against the open document, however deep the component is.</summary>
        static Frame Placement(dynamic /*IComponent2*/ c)
        {
            dynamic /*IMathTransform*/ t = c.Transform2;
            return Frame.FromArrayData(Doubles((object)t.ArrayData));
        }

        public void ReadParts(Definition def)
        {
            var parts = Tree.All.Where(n => !n.Assembly && !n.Envelope).ToList();
            // Parts of one subassembly stay together, in the order SolidWorks lists them.
            say("Reading " + parts.Count + " parts...");
            var cache = new Dictionary<string, Part>(StringComparer.OrdinalIgnoreCase);
            int read = 0, toolbox = 0;
            foreach (var n in parts)
            {
                if (++read % Tell == 0) say("  " + read + " of " + parts.Count + " parts read...");
                if (!n.Placement.Rigid) { notes.Add("Left out: their position is mirrored or scaled, which this format cannot carry. To keep one, make it a part of its own with Mirror Part (opposite hand) and place that:", n.Id); continue; }
                var key = n.File + "|" + n.Configuration;
                if (!cache.TryGetValue(key, out var p)) cache[key] = p = ReadPart(n);
                toolbox += p.Toolbox ? 1 : 0;
                var c = new Component
                {
                    Path = n.Id.Split('/'), Name = PartName(n), PartNumber = p.Number, Material = p.Material, Placement = n.Placement,
                    Fixed = n.Fixed && Ancestors(n).All(a => a.Fixed)
                };
                if (p.Mass is double m)
                {
                    c.Mass = m;
                    // Read in the assembly's frame when it had to be asked there; then it is this instance's alone.
                    if (p.InAssembly) { c.Com = p.Com; c.Inertia = p.Inertia; cache.Remove(key); }
                    else { c.Com = p.Com is V com ? n.Placement.Move(com) : (V?)null; c.Inertia = p.Inertia == null ? null : n.Placement.TurnTensor(p.Inertia); }
                }
                n.Index = def.Components.Count;
                def.Components.Add(c);
                if (n.Hidden) notes.Add("Hidden parts are written to the file with their mass. SolidWorks may leave their shape out of the STEP file:", n.Id);
            }
            foreach (var n in Tree.All.Where(n => n.Envelope && !n.Assembly)) notes.Add("Envelope components are for reference only and are left out:", n.Id);
            if (toolbox > 0) notes.Add(toolbox + " Toolbox parts (screws, nuts, bearings) are in the file as parts. If this file is opened on another PC, its Toolbox must make the same sizes.");
            int numbered = def.Components.Count(c => !string.IsNullOrEmpty(c.PartNumber));
            var counted = numbered + " of " + def.Components.Count + " parts have a part number, read from: " + string.Join(", ", options.NumberNames) + ", then the name set for the bill of materials.";
            options.Log.Add(counted);
            // An ordinary robot has parts without a number, and that is no warning. A property the
            // team named that no part has is one: the name is probably not what SolidWorks calls it.
            if (options.Numbers.Count > 0 && named == 0)
                notes.Add("No part has the property " + string.Join(" or ", options.Numbers) + " that you gave for part numbers. Write its name as SolidWorks shows it under File, Properties, Custom. " + counted);
        }
        /// <summary>Part files that have one of the team's own part-number properties.</summary>
        int named;
        IEnumerable<Node> Ancestors(Node n) { for (var p = Tree.Find(n.Parent); p != null && p.Id != ""; p = Tree.Find(p.Parent)) yield return p; }

        /// <summary>
        /// The part file's name, which SolidWorks also gives the part in the STEP file. A virtual
        /// part has only a temporary file; its instance name without the count is the same name.
        /// </summary>
        static string PartName(Node n)
        {
            var name = Path.GetFileNameWithoutExtension(n.File.Replace('\\', '/'));
            if (name != "") return name;
            int dash = n.Instance.LastIndexOf('-');
            return dash > 0 ? n.Instance.Substring(0, dash) : n.Instance;
        }

        sealed class Part { public string Number, Material; public double? Mass; public V? Com; public double[] Inertia; public bool InAssembly, Toolbox; }

        /// <summary>
        /// A custom property as SolidWorks evaluates it: "$PRP:"SW-File Name"" comes back as the file's
        /// name. ICustomPropertyManager.Get6 is in SolidWorks 2018 and later, Get5 from 2014, Get4
        /// before that (help.solidworks.com, ICustomPropertyManager~Get6 and ~Get5); the plain
        /// IModelDoc2.GetCustomInfoValue, which gives the text as typed, is in every version.
        /// </summary>
        static string Property(dynamic /*IModelDoc2*/ m, string configuration, string name)
        {
            object manager = Try<object>(() => { dynamic /*IModelDocExtension*/ x = m.Extension; return x.CustomPropertyManager[configuration]; });
            if (manager != null)
            {
                dynamic /*ICustomPropertyManager*/ p = manager;
                string typed = "", value = "";
                bool was = false, link = false;
                // Each older form is asked only when the newer one is not there.
                bool got = Try(() => { p.Get6(name, false, out typed, out value, out was, out link); return true; })
                    || Try(() => { p.Get5(name, false, out typed, out value, out was); return true; })
                    || Try(() => { p.Get4(name, false, out typed, out value); return true; });
                // What SolidWorks evaluates it to. For a plain property that is the typed text. A link
                // that comes out empty ($PRP:"Number" with no Number) is an empty property, not one
                // whose value is its own formula, so the next name gets asked.
                if (got) return !string.IsNullOrWhiteSpace(value) ? value : (typed ?? "").Contains("$PRP") || (typed ?? "").Contains("SW-") ? "" : typed;
            }
            return Try(() => (string)m.GetCustomInfoValue(configuration, name));
        }
        /// <summary>
        /// The name a configuration is given for the bill of materials, when the designer typed one
        /// (IConfiguration.UseAlternateNameInBOM and AlternateName). The document's or the
        /// configuration's own name is not a part number, so those are not taken.
        /// </summary>
        static string BomNumber(dynamic /*IModelDoc2*/ m, string configuration)
        {
            if (string.IsNullOrEmpty(configuration)) return null;
            object found = Try<object>(() => m.GetConfigurationByName(configuration));
            if (found == null) return null;
            dynamic /*IConfiguration*/ c = found;
            return Try(() => (bool)c.UseAlternateNameInBOM) ? Try(() => (string)c.AlternateName) : null;
        }
        Part ReadPart(Node n)
        {
            var p = new Part();
            dynamic /*IComponent2*/ c = n.Handle;
            object doc = Try<object>(() => c.GetModelDoc2());
            if (doc == null) { notes.Add("Not loaded in SolidWorks, so their material and mass are missing:", n.Id); return p; }
            dynamic /*IPartDoc*/ part = doc;
            string library = "";
            p.Material = Try(() => (string)part.GetMaterialPropertyName2(n.Configuration, ref library));
            dynamic /*IModelDoc2*/ m = doc;
            // The configuration's own property first: one file is often several parts.
            p.Number = options.NumberNames
                .SelectMany(name => new[] { n.Configuration, "" }.Distinct().Select(cfg => (string)Property(m, cfg, name)))
                .Concat(new[] { (string)BomNumber(m, n.Configuration) })
                .FirstOrDefault(v => !string.IsNullOrWhiteSpace(v))?.Trim();
            // Whether a property the team named itself is on this part at all.
            if (options.Numbers.Any(name => new[] { n.Configuration, "" }.Distinct().Any(cfg => !string.IsNullOrWhiteSpace((string)Property(m, cfg, name))))) named++;
            p.Toolbox = Try(() => { dynamic /*IModelDocExtension*/ x = m.Extension; return (int)x.ToolboxPartType; }, NotToolbox) != NotToolbox;
            string active = Try(() => { dynamic /*IConfiguration*/ cfg = m.GetActiveConfiguration(); return (string)cfg.Name; }, "");
            if (n.Configuration == "" || string.Equals(active, n.Configuration, StringComparison.OrdinalIgnoreCase)) Weigh(p, m, n);
            else WeighInAssembly(p, n);
            return p;
        }

        /// <summary>
        /// The part's own mass properties: its material, or the values the designer typed in.
        /// UseSystemUnits gives kilograms, metres and kg m² (xCAD's recorded results for a
        /// 0.0006 m³ part at 1000 kg/m³ say 0.601).
        /// </summary>
        void Weigh(Part p, dynamic /*IModelDoc2*/ m, Node n)
        {
            try
            {
                dynamic /*IModelDocExtension*/ x = m.Extension;
                dynamic /*IMassProperty*/ mass = x.CreateMassProperty();
                if ((object)mass == null) return;
                mass.UseSystemUnits = true;
                // xCAD: until an override is asked about, some values come back stale. So ask first.
                bool typedCentre = mass.OverrideCenterOfMass, typedMass = mass.OverrideMass, typedInertia = mass.OverrideMomentsOfInertia;
                double kg = mass.Mass, density = mass.Density;
                if (!Plausible(kg, density, n)) return;
                // With no material SolidWorks assumes water. That is not a mass, so none is written.
                if (string.IsNullOrEmpty(p.Material) && !typedMass && Math.Abs(density - 1000) < 1e-3)
                {
                    notes.Add("No material in SolidWorks, so no mass was written. Fieldlab will use its parts catalog or a guess:", Path.GetFileName(n.File.Replace('\\', '/')));
                    return;
                }
                p.Mass = kg;
                p.Com = Vector(Doubles((object)mass.CenterOfMass), 0);
                // A typed mass or centre without typed moments leaves moments that belong to neither.
                if ((!typedMass && !typedCentre) || typedInertia) p.Inertia = Inertia(Doubles((object)mass.GetMomentOfInertia(AboutCentreOfMass)), kg);
            }
            catch (Exception e) when (!(e is OutOfMemoryException)) { notes.Add("SolidWorks could not give the mass of:", n.Id); }
        }

        /// <summary>
        /// A part shown in another configuration than the one its file has active. Changing that would
        /// touch the user's model, so the open assembly is asked about this one component instead
        /// (IMassProperty2, SolidWorks 2020 and later; used as xCAD's SwMassProperty.cs does).
        /// </summary>
        void WeighInAssembly(Part p, Node n)
        {
            try
            {
                dynamic /*IModelDocExtension*/ x = model.Extension;
                dynamic /*IMassProperty2*/ mass = x.CreateMassProperty2();
                bool hidden = mass.IncludeHiddenBodiesOrComponents;
                try
                {
                    mass.UseSystemUnits = true;
                    mass.IncludeHiddenBodiesOrComponents = true;
                    mass.SelectedItems = Dispatch(n.Handle);
                    if (!(bool)mass.Recalculate()) throw new InvalidOperationException();
                    double kg = mass.Mass, density = mass.Density;
                    if (!Plausible(kg, density, n)) return;
                    if (string.IsNullOrEmpty(p.Material) && Math.Abs(density - 1000) < 1e-3)
                    {
                        notes.Add("No material in SolidWorks, so no mass was written. Fieldlab will use its parts catalog or a guess:", Path.GetFileName(n.File.Replace('\\', '/')));
                        return;
                    }
                    p.InAssembly = true;
                    p.Mass = kg;
                    p.Com = Vector(Doubles((object)mass.CenterOfMass), 0);
                    p.Inertia = Inertia(Doubles((object)mass.GetMomentOfInertia(AboutCentreOfMass)), kg);
                }
                finally { mass.IncludeHiddenBodiesOrComponents = hidden; }
            }
            catch (Exception e) when (!(e is OutOfMemoryException))
            {
                p.InAssembly = false; p.Mass = null;
                notes.Add("SolidWorks could not give the mass of a part in a configuration that is not its active one:", n.Id);
            }
        }
        /// <summary>COM needs each object of an array marked as one; plain .NET arrays of them are refused.</summary>
        public static Func<object, object> Dispatch = o => new[] { o };

        bool Plausible(double kg, double density, Node n)
        {
            // Osmium is 22 600 kg/m³. Anything denser means the units are not the ones asked for.
            if (kg > 0 && density < 30000) return true;
            if (kg > 0) notes.Add("SolidWorks gave a mass that no material could have, so it was not used:", n.Id);
            return false;
        }

        /// <summary>
        /// Nine numbers Lxx, Lxy, Lxz, Lyx ... Lzz about the centre of mass to the tensor's own six.
        /// SolidWorks gives products of inertia as plain positive integrals (Lxy = sum of m x y), so the tensor
        /// has their opposite. Checked against real output recorded in xCAD's EvaluationTest.cs, whose
        /// principal moments and axes only fit that way round (see MassTests), and the URDF exporter
        /// negates them too.
        /// </summary>
        public static double[] Inertia(double[] l, double kg)
        {
            if (l == null || l.Length < 9) return null;
            var t = new[] { l[0], l[4], l[8], -l[1], -l[2], -l[5] };
            var (p, _) = Symmetric.Eigen(new[,] { { t[0], t[3], t[4] }, { t[3], t[1], t[5] }, { t[4], t[5], t[2] } });
            // A real solid's smallest principal moment is not negative and no moment exceeds the other two together.
            return p[0] >= -1e-6 * p[2] && p[0] + p[1] >= p[2] * (1 - 1e-4) ? t : null;
        }

        // ---- Mates ----
        sealed class Read { public double? Unit; public List<RawMate> Mates = new List<RawMate>(); public Dictionary<string, Frame> Parts = new Dictionary<string, Frame>(StringComparer.OrdinalIgnoreCase); }

        /// <summary>One of the document's length units (swLengthUnit_e) in metres. Null: not one of them.</summary>
        static double? Metres(int unit)
        {
            switch (unit)
            {
                case 0: return 1e-3; case 1: return 1e-2; case 2: return 1; case 3: return 0.0254; case 4: case 5: return 0.3048;
                case 6: return 1e-10; case 7: return 1e-9; case 8: return 1e-6; case 9: return 2.54e-5; case 10: return 2.54e-8;
                default: return null;
            }
        }
        /// <summary>
        /// The help for IScrewMateFeatureData.RevolutionVal says its length is in the document's unit,
        /// not in metres. For the rack's DiameterVal it names no unit, so the pinion's own circle decides
        /// between the two: a pitch circle is never a hundred times the circle that was picked.
        /// </summary>
        static void Lengths(RawMate m, double? unit)
        {
            if (!(m.Numerator is double v) || v <= 0) return;
            if (m.Type == SwMate.Screw) m.Numerator = unit is double u ? (m.Option == 1 ? v * u : v / u) : (double?)null;
            else if (m.Type == SwMate.RackPinion && unit is double w && m.Entities.LastOrDefault(e => e.Radius > 0 && (e.Type == SwEntity.Circle || e.Type == SwEntity.Cylinder)) is Entity pinion)
            {
                double across = 2 * pinion.Radius * (m.Option == 1 ? Math.PI : 1);
                double Off(double size) => Math.Abs(Math.Log(size / across));
                if (Off(v * w) < Off(v)) m.Numerator = v * w;
            }
        }

        /// <summary>The mates of every assembly in the tree, placed in the top assembly's frame.</summary>
        public Dictionary<string, List<RawMate>> ReadMates()
        {
            var all = new Dictionary<string, List<RawMate>>(StringComparer.OrdinalIgnoreCase);
            var cache = new Dictionary<string, Read>(StringComparer.OrdinalIgnoreCase);
            foreach (var n in new[] { Tree.Root }.Concat(Tree.Assemblies.Where(a => !a.Envelope && a.Children.Count > 0)))
            {
                var key = n.File + "|" + n.Configuration;
                if (n.Id == "" || !cache.TryGetValue(key, out var read))
                {
                    if (n.Id != "") say("Reading the mates of " + n.Id + "...");
                    dynamic /*IComponent2*/ c = n.Handle;
                    object doc = n.Id == "" ? (object)model : Try<object>(() => c.GetModelDoc2());
                    if (doc == null) { notes.Add("Not loaded in SolidWorks, so their mates are missing:", n.Id); continue; }
                    read = ReadDocument(doc, n);
                    if (n.Id != "") cache[key] = read;
                }
                all[n.Id] = Place(read, n);
            }
            return all;
        }

        Read ReadDocument(object doc, Node owner)
        {
            var r = new Read();
            dynamic /*IAssemblyDoc*/ assembly = doc;
            foreach (object o in Each(assembly.GetComponents(false)))
            {
                dynamic /*IComponent2*/ c = o;
                if (!Try(() => (bool)c.IsSuppressed(), true)) r.Parts[(string)c.Name2] = Placement(c);
            }
            dynamic /*IModelDoc2*/ m = doc;
            if (owner.Id != "" && Try(() => { dynamic /*IModelDocExtension*/ x = m.Extension; dynamic /*IMassProperty*/ mass = x.CreateMassProperty(); return (bool)mass.OverrideMass; }))
                notes.Add("These subassemblies have a mass typed in for the whole. Their parts are written with their own masses instead:", owner.Id);
            // Suppression of a mate belongs to a configuration. The top assembly is in the one on screen.
            string configuration = owner.Id == "" ? null : owner.Configuration;
            r.Unit = Try(() => { dynamic /*IModelDocExtension*/ x = m.Extension; return Metres((int)x.GetUserPreferenceInteger(LinearUnit, 0)); });
            var seen = new HashSet<string>();
            for (object f = m.FirstFeature(); f != null;)
            {
                dynamic /*IFeature*/ feature = f;
                string type = feature.GetTypeName2();
                if (type == "MateGroup") Group(f, configuration, r, seen);
                else if (type.IndexOf("Belt", StringComparison.OrdinalIgnoreCase) >= 0)
                    notes.Add("Belt and chain features are not read. Set the ratio in Fieldlab:", (owner.Id == "" ? "" : owner.Id + ": ") + (string)feature.Name);
                f = feature.GetNextFeature();
            }
            return r;
        }
        /// <summary>Mates are the subfeatures of the MateGroup feature, in folders or not (CodeStack, GetAllMates).</summary>
        void Group(object group, string configuration, Read r, HashSet<string> seen)
        {
            dynamic /*IFeature*/ g = group;
            for (object f = g.GetFirstSubFeature(); f != null;)
            {
                dynamic /*IFeature*/ feature = f;
                string type = feature.GetTypeName2(), name = feature.Name;
                if (type == "FtrFolder") Group(f, configuration, r, seen);
                else if (type.StartsWith("Mate", StringComparison.Ordinal) && type != "MateGroup" && seen.Add(name) && !Suppressed(f, configuration))
                {
                    var mate = Try(() => type == "MateInPlace" ? InPlace(f, name) : Mate(f, name));
                    if (mate != null) { Lengths(mate, r.Unit); r.Mates.Add(mate); } else notes.Add("SolidWorks would not describe these mates:", name);
                }
                f = feature.GetNextSubFeature();
            }
        }
        static bool Suppressed(object f, string configuration)
        {
            dynamic /*IFeature*/ feature = f;
            object flags = Try<object>(() => string.IsNullOrEmpty(configuration)
                ? feature.IsSuppressed2(ThisConfiguration, null)
                : feature.IsSuppressed2(SpecifyConfiguration, new[] { configuration }));
            return Each(flags).Select(Convert.ToBoolean).DefaultIfEmpty(Try(() => (bool)feature.IsSuppressed())).First();
        }
        static RawMate InPlace(object f, string name)
        {
            dynamic /*IFeature*/ feature = f;
            dynamic /*IMateInPlace*/ mate = feature.GetSpecificFeature2();
            dynamic /*IComponent2*/ c = mate.Component;
            var r = new RawMate { Name = name, Type = SwMate.InPlace };
            r.Entities.Add(new Entity { Component = (string)c.Name2, Type = SwEntity.Other });
            // The face it was drawn on may belong to a part, but the part is held against the assembly either way.
            r.Entities.Add(new Entity { Type = SwEntity.Other });
            return r;
        }
        static RawMate Mate(object f, string name)
        {
            dynamic /*IFeature*/ feature = f;
            dynamic /*IMate2*/ mate = feature.GetSpecificFeature2();
            var r = new RawMate { Name = name, Type = (SwMate)(int)mate.Type, AntiAligned = Try(() => (int)mate.Alignment, 0) == 1 };
            int count = mate.GetMateEntityCount();
            for (int i = 0; i < count; i++)
            {
                dynamic /*IMateEntity2*/ e = mate.MateEntity(i);
                if ((object)e == null) continue;
                dynamic /*IComponent2*/ c = e.ReferenceComponent;
                var entity = new Entity
                {
                    // No component, or the root one: the assembly's own planes, axes and origin.
                    Component = (object)c == null || Try(() => (bool)c.IsRoot()) ? null : (string)c.Name2,
                    Type = (SwEntity)(int)e.ReferenceType
                };
                // Point x y z, direction i j k, radius 1, radius 2; metres (help: IMateEntity2.EntityParams).
                var d = Try(() => Doubles((object)e.EntityParams));
                if (d != null && d.Length >= 6)
                {
                    entity.Point = Vector(d, 0); entity.Direction = Vector(d, 3).Unit();
                    if (d.Length >= 7) entity.Radius = d[6];
                }
                else entity.Type = SwEntity.Other;
                r.Entities.Add(entity);
            }
            Details(f, mate, r);
            return r;
        }

        /// <summary>
        /// What only the mate's definition says (IFeature.GetDefinition, SolidWorks 2018 and later).
        /// Reading it does not roll the model back; only AccessSelections would, and it is not called.
        /// </summary>
        static void Details(object f, dynamic /*IMate2*/ mate, RawMate r)
        {
            dynamic /*IFeature*/ feature = f;
            object data = Try<object>(() => feature.GetDefinition());
            switch (r.Type)
            {
                case SwMate.Concentric:
                {
                    dynamic /*IConcentricMateFeatureData*/ d = data;
                    r.LockRotation = data != null && Try(() => (bool)d.LockRotation);
                    break;
                }
                case SwMate.ProfileCenter:
                {
                    dynamic /*IProfileCenterMateFeatureData*/ d = data;
                    r.LockRotation = data != null && Try(() => (bool)d.LockRotation);
                    break;
                }
                case SwMate.Slot:
                {
                    dynamic /*ISlotMateFeatureData*/ d = data;
                    r.Option = data == null ? null : Try(() => (int?)(int)d.Constraint);
                    break;
                }
                case SwMate.Width:
                {
                    dynamic /*IWidthMateFeatureData*/ d = data;
                    r.Option = data == null ? null : Try(() => (int?)(int)d.ConstraintType);
                    break;
                }
                case SwMate.Hinge:
                {
                    dynamic /*IHingeMateFeatureData*/ d = data;
                    if (data != null && Try(() => (bool)d.AngleSelection))
                    { r.Limited = true; r.Value = Try(() => (double?)(double)d.Angle); r.Min = Try(() => (double?)(double)d.MinVal); r.Max = Try(() => (double?)(double)d.MaxVal); }
                    break;
                }
                case SwMate.Gear:
                {
                    dynamic /*IGearMateFeatureData*/ d = data;
                    if (data == null) break;
                    r.Numerator = Try(() => (double?)(double)d.GearRatioNumerator); r.Denominator = Try(() => (double?)(double)d.GearRatioDenominator);
                    r.Reverse = Try(() => (bool)d.Reverse);
                    break;
                }
                case SwMate.LinearCoupler:
                {
                    dynamic /*ILinearCouplerMateFeatureData*/ d = data;
                    if (data == null) break;
                    r.Numerator = Try(() => (double?)(double)d.CouplerRatioNumerator); r.Denominator = Try(() => (double?)(double)d.CouplerRatioDenominator);
                    r.Reverse = Try(() => (bool)d.Reverse);
                    break;
                }
                case SwMate.RackPinion:
                {
                    dynamic /*IRackPinionMateFeatureData*/ d = data;
                    if (data == null) break;
                    r.Numerator = Try(() => (double?)(double)d.DiameterVal); r.Option = Try(() => (int?)(int)d.DiameterType);
                    r.Reverse = Try(() => (bool)d.Reverse);
                    break;
                }
                case SwMate.Screw:
                {
                    dynamic /*IScrewMateFeatureData*/ d = data;
                    if (data == null) break;
                    r.Numerator = Try(() => (double?)(double)d.RevolutionVal); r.Option = Try(() => (int?)(int)d.RevolutionType);
                    r.Reverse = Try(() => (bool)d.Reverse);
                    break;
                }
                case SwMate.Distance:
                case SwMate.Angle:
                {
                    r.Value = Try(() => { dynamic /*IDisplayDimension*/ shown = mate.DisplayDimension; dynamic /*IDimension*/ dim = shown.GetDimension2(0); return (double?)(double)dim.SystemValue; });
                    if (data != null)
                    {
                        double? value, max, min;
                        if (r.Type == SwMate.Distance)
                        {
                            dynamic /*IDistanceMateFeatureData*/ d = data;
                            value = Try(() => (double?)(double)d.Distance); max = Try(() => (double?)(double)d.MaximumDistance); min = Try(() => (double?)(double)d.MinimumDistance);
                            r.Limited = Try(() => (bool)d.IsAdvancedMate);
                        }
                        else
                        {
                            dynamic /*IAngleMateFeatureData*/ d = data;
                            value = Try(() => (double?)(double)d.Angle); max = Try(() => (double?)(double)d.MaximumAngle); min = Try(() => (double?)(double)d.MinimumAngle);
                            r.Limited = Try(() => (bool)d.IsAdvancedMate);
                        }
                        r.Value = r.Value ?? value;
                        if (r.Limited && max > min) { r.Min = min; r.Max = max; break; }
                    }
                    // Without a definition: MaximumVariation is the greatest value less the value now
                    // (help: IMate2.MaximumVariation), and the least one is the same with its sign.
                    double up = Try(() => (double)mate.MaximumVariation), down = Try(() => (double)mate.MinimumVariation);
                    if (down > 0) down = -down;
                    if (up - down > 1e-9 && (r.Limited || data == null))
                    {
                        r.Limited = true;
                        if (r.Value is double now) { r.Min = now + down; r.Max = now + up; }
                    }
                    break;
                }
            }
        }

        /// <summary>
        /// Moves a document's mates to where its parts are in the top assembly. Points go through the
        /// part they are on, because a flexible subassembly may be posed differently there.
        /// </summary>
        List<RawMate> Place(Read read, Node owner)
        {
            List<RawMate> With(bool local) => read.Mates.Select(m =>
            {
                var r = m.Copy();
                r.Entities = m.Entities.Select(e =>
                {
                    if (e.Component == null) return e.Placed(owner.Placement);
                    var id = owner.Id == "" ? e.Component : owner.Id + "/" + e.Component;
                    var node = Tree.Find(id);
                    var placed = node == null || !local && !read.Parts.ContainsKey(e.Component) ? e : e.Placed(node.Placement.After(local ? Frame.Identity : read.Parts[e.Component]));
                    placed = placed.As(placed.Type);
                    placed.Component = id;
                    return placed;
                }).ToList();
                return r;
            }).ToList();

            // The help says entity parameters are in the assembly's frame. Users have reported points
            // that only fit after a component's own transform, so look which reading makes the mates true.
            var assembly = With(false);
            int right = Fitting(assembly), total = assembly.Count(m => m.Entities.Count == 2);
            if (right == total) return assembly;
            var part = With(true);
            if (Fitting(part) <= right) return assembly;
            notes.Add("This SolidWorks gives mate positions relative to each part. They were converted.");
            return part;
        }
        static int Fitting(List<RawMate> mates) => mates.Count(m => m.Entities.Count == 2 && m.Entities.All(e => e.Known) &&
            new Constraint(m, m.Entities[0], m.Entities[1], m.Entities[0].Point) is Constraint c && c.Unsure == null && c.Holds);
    }
}
